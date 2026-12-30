use std::{sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use url::Url;
use yamu::{
    Client, Error, SearchOptions, SearchType,
    auth::DeviceAuth,
    models::{AudioCodec, DownloadOptions, DownloadQuality, Id, OAuthToken, StationId, TrackShort},
};

pub type Result<T> = std::result::Result<T, String>;
pub type Queue = Arc<[Track]>;

#[derive(Clone)]
pub struct LoginCode {
    pub value: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: String,
    pub credits: Vec<(String, String)>,
    pub duration: f64,
    pub available: bool,
    pub cover: Option<String>,
}

impl From<yamu::models::Track> for Track {
    fn from(track: yamu::models::Track) -> Self {
        let cover = track.cover_url("100x100").filter(|url| yandex_https(url));
        let mut title = track.title.unwrap_or_else(|| "Без названия".into());
        if let Some(version) = track.version.filter(|v| !v.is_empty()) {
            title = format!("{title} ({version})");
        }
        let credits = track
            .artists
            .iter()
            .filter_map(|a| Some((a.id.as_ref()?.to_string(), a.name.clone()?)))
            .collect();
        let names = track
            .artists
            .into_iter()
            .filter_map(|artist| artist.name)
            .collect::<Vec<_>>();
        Self {
            id: track.id.to_string(),
            title,
            credits,
            artists: if names.is_empty() {
                "Неизвестный исполнитель".into()
            } else {
                names.join(", ")
            },
            duration: track.duration_ms.unwrap_or_default() as f64 / 1000.0,
            available: track.available != Some(false),
            cover,
        }
    }
}

#[derive(Clone)]
pub struct Playlist {
    pub key: String,
    pub title: String,
    pub count: Option<u64>,
    pub cover: Option<String>,
    address: PlaylistAddress,
}

#[derive(Clone)]
enum PlaylistAddress {
    Uuid(String),
    Owned { owner: Id, kind: Id },
}

#[derive(Clone)]
pub struct Session {
    client: Client,
    uid: Id,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
pub struct Credential {
    access: String,
    refresh: Option<String>,
}

impl Credential {
    fn entry() -> keyring::Result<keyring::Entry> {
        keyring::Entry::new("Rustik.YandexMusic", "Session")
    }

    pub fn load() -> Result<Option<Self>> {
        match Self::entry().and_then(|entry| entry.get_password()) {
            Ok(value) => serde_json::from_str(&value)
                .map(Some)
                .map_err(|_| "Сохранённый вход повреждён. Войдите снова.".into()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("Не удалось прочитать данные входа из хранилища Windows.".into()),
        }
    }

    pub fn save(&self) -> Result<()> {
        let text = serde_json::to_string(self).map_err(|_| "Не удалось сохранить вход.")?;
        Self::entry()
            .and_then(|entry| entry.set_password(&text))
            .map_err(|_| "Не удалось сохранить вход в хранилище Windows.".into())
    }

    pub fn clear() -> Result<()> {
        match Self::entry().and_then(|entry| entry.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Не удалось удалить данные входа из хранилища Windows.".into()),
        }
    }

    fn from_oauth(token: &OAuthToken, previous: Option<String>) -> Self {
        Self {
            access: token.access_token().into(),
            refresh: token.refresh_token().map(str::to_owned).or(previous),
        }
    }
}

pub async fn authorize(on_code: impl FnOnce(LoginCode)) -> Result<(Session, Credential)> {
    let token = DeviceAuth::builder()
        .device_name("RUSTEX MUSIC")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(problem)?
        .authorize(|code| {
            on_code(LoginCode {
                value: code.user_code.clone(),
                url: login_url(&code.verification_url)
                    .unwrap_or_else(|| "https://oauth.yandex.ru/device".into()),
            });
        })
        .await
        .map_err(problem)?;
    connect(Credential::from_oauth(&token, None)).await
}

pub async fn connect(mut credential: Credential) -> Result<(Session, Credential)> {
    let session = match Session::validated(&credential.access).await {
        Err(error) if status(&error) == Some(401) && credential.refresh.is_some() => {
            let refresh = credential.refresh.take().unwrap();
            let token = DeviceAuth::new()
                .map_err(problem)?
                .refresh_token(&refresh)
                .await
                .map_err(problem)?;
            credential = Credential::from_oauth(&token, Some(refresh));
            Session::validated(&credential.access).await
        }
        result => result,
    };
    Ok((session.map_err(problem)?, credential))
}

impl Session {
    pub async fn lyrics(&self, id: &str) -> Result<String> {
        let lyrics = self
            .client
            .track_lyrics(id, yamu::models::LyricsFormat::Text)
            .await
            .map_err(problem)?;
        if !yandex_https(lyrics.download_url.as_str()) {
            return Err("Не удалось получить текст песни.".into());
        }
        let text = self.client.fetch_lyrics(&lyrics).await.map_err(problem)?;
        if text.trim().is_empty() {
            return Err("Текст песни не найден.".into());
        }
        Ok(text)
    }
    async fn validated(token: &str) -> yamu::Result<Self> {
        let client = Client::builder()
            .token(token)
            .language("ru")
            .timeout(Duration::from_secs(12))
            .build()?;
        let account = client.account_status().await?.account;
        if let Some(account) = account
            && let Some(uid) = account.uid
        {
            return Ok(Self {
                client,
                uid,
                name: account
                    .display_name
                    .or(account.login)
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "Яндекс ID".into()),
            });
        }
        Err(Error::Api {
            status: reqwest::StatusCode::UNAUTHORIZED,
            message: "No account ID".into(),
            body: None,
        })
    }

    pub async fn search(&self, query: &str, page: u32) -> Result<(Queue, bool)> {
        let options = SearchOptions {
            kind: SearchType::Track,
            page,
            playlist_in_best: false,
            ..Default::default()
        };
        let result = self
            .client
            .search_with_options(query, &options)
            .await
            .map_err(problem)?;
        let Some(section) = result.tracks else {
            return Ok((Arc::from([]), false));
        };
        let count = section.results.len() as u64;
        let page_size = section.per_page.unwrap_or(count);
        let total = section.total.unwrap_or(count);
        let more = count > 0 && (u64::from(page) + 1).saturating_mul(page_size) < total;
        Ok((to_queue(section.results), more))
    }

    pub async fn artist(&self, id: String) -> Result<Queue> {
        let page = self
            .client
            .artist_tracks(id, Default::default())
            .await
            .map_err(problem)?;
        Ok(to_queue(page.tracks))
    }

    pub async fn liked_start(&self, mut seeds: Vec<String>) -> Queue {
        if seeds.is_empty()
            && let Ok(Some(list)) = self.client.liked_tracks(self.uid.clone(), 0).await
        {
            seeds = list.tracks.into_iter().map(|t| t.id.to_string()).collect();
        }
        let mut result = Vec::new();
        let mut ids = std::collections::HashSet::new();
        let mut titles = std::collections::HashSet::new();
        seeds.truncate(3);
        ids.extend(seeds.iter().cloned());
        for tag in seeds {
            let station = StationId {
                kind: "track".into(),
                tag,
            };
            let Ok(page) = self.client.station_tracks(&station, None).await else {
                continue;
            };
            result.extend(
                page.sequence
                    .into_iter()
                    .filter_map(|row| row.track)
                    .map(Track::from)
                    .filter(|t| {
                        t.available
                            && ids.insert(t.id.clone())
                            && titles.insert((t.artists.to_lowercase(), t.title.to_lowercase()))
                    })
                    .take(2),
            );
        }
        #[cfg(test)]
        println!("liked_start={}", result.len());
        result.into()
    }

    pub async fn fresh_wave(
        &self,
        mut cursor: Option<String>,
        recent: Vec<Track>,
        rotation: usize,
    ) -> Result<Queue> {
        let mut ids: std::collections::HashSet<_> = recent.iter().map(|t| t.id.clone()).collect();
        let mut titles: std::collections::HashSet<_> = recent
            .iter()
            .map(|t| (t.artists.to_lowercase(), t.title.to_lowercase()))
            .collect();
        for attempt in 0..7 {
            let batch = if attempt < 3 {
                self.wave(if attempt == 2 { None } else { cursor.take() })
                    .await?
            } else {
                let offset = (rotation + (attempt - 3) * 3) % recent.len().max(1);
                let Some(seed) = recent.iter().rev().nth(offset) else {
                    break;
                };
                let station = StationId {
                    kind: "track".into(),
                    tag: seed.id.clone(),
                };
                let response = self
                    .client
                    .station_tracks(&station, None)
                    .await
                    .map_err(problem)?;
                to_queue(response.sequence.into_iter().filter_map(|e| e.track))
            };
            cursor = batch.last().map(|t| t.id.clone());
            let fresh: Queue = batch
                .iter()
                .filter(|t| {
                    t.available
                        && ids.insert(t.id.clone())
                        && titles.insert((t.artists.to_lowercase(), t.title.to_lowercase()))
                })
                .cloned()
                .collect();
            if !fresh.is_empty() {
                return Ok(fresh);
            }
        }
        // A station can keep returning the same small batch. Use a recent artist as a bridge.
        let mut artists = recent
            .iter()
            .rev()
            .flat_map(|t| t.credits.iter().map(|c| c.0.clone()))
            .collect::<Vec<_>>();
        let mut seen = std::collections::HashSet::new();
        artists.retain(|a| seen.insert(a.clone()));
        if !artists.is_empty() {
            let offset = rotation % artists.len();
            artists.rotate_left(offset);
            for artist in artists.into_iter().take(3) {
                let tracks = self.artist(artist).await?;
                let fresh: Queue = tracks
                    .iter()
                    .filter(|t| {
                        t.available
                            && ids.insert(t.id.clone())
                            && titles.insert((t.artists.to_lowercase(), t.title.to_lowercase()))
                    })
                    .take(2)
                    .cloned()
                    .collect();
                if !fresh.is_empty() {
                    return Ok(fresh);
                }
            }
        }
        Ok(Arc::from([]))
    }
    pub async fn wave(&self, after: Option<String>) -> Result<Queue> {
        let station = StationId {
            kind: "user".into(),
            tag: "onyourwave".into(),
        };
        let result = self
            .client
            .station_tracks(&station, after.map(Id::from))
            .await
            .map_err(problem)?;
        Ok(to_queue(
            result.sequence.into_iter().filter_map(|entry| entry.track),
        ))
    }

    pub async fn liked(&self) -> Result<(Queue, Vec<String>)> {
        let list = self
            .client
            .liked_tracks(self.uid.clone(), 0)
            .await
            .map_err(problem)?;
        let Some(list) = list else {
            return Ok((Arc::from([]), Vec::new()));
        };
        let ids = list
            .tracks
            .iter()
            .map(|short| short.id.to_string())
            .collect();
        Ok((self.expand(list.tracks).await?, ids))
    }

    pub async fn set_like(&self, track: &str, liked: bool) -> Result<()> {
        if liked {
            self.client.like_tracks(self.uid.clone(), [track]).await
        } else {
            self.client.unlike_tracks(self.uid.clone(), [track]).await
        }
        .map(|_| ())
        .map_err(problem)
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>> {
        let playlists = self
            .client
            .user_playlists(self.uid.clone())
            .await
            .map_err(problem)?;
        Ok(playlists
            .into_iter()
            .filter_map(|playlist| {
                let cover = playlist
                    .cover
                    .as_ref()
                    .and_then(|cover| cover.url("200x200", 0))
                    .or_else(|| {
                        playlist
                            .og_image
                            .as_deref()
                            .map(|uri| format!("https://{}", uri.replace("%%", "200x200")))
                    })
                    .filter(|url| yandex_https(url));
                let (key, address) = if let Some(uuid) = playlist.playlist_uuid.clone() {
                    (uuid.clone(), PlaylistAddress::Uuid(uuid))
                } else {
                    let kind = playlist.kind?;
                    (
                        kind.to_string(),
                        PlaylistAddress::Owned {
                            owner: self.uid.clone(),
                            kind,
                        },
                    )
                };
                Some(Playlist {
                    key,
                    address,
                    title: playlist.title.unwrap_or_else(|| "Без названия".into()),
                    count: playlist.track_count,
                    cover,
                })
            })
            .collect())
    }

    pub async fn playlist(&self, playlist: Playlist) -> Result<Queue> {
        let playlist = match playlist.address {
            PlaylistAddress::Uuid(uuid) => self.client.playlist_by_uuid(uuid).await,
            PlaylistAddress::Owned { owner, kind } => self.client.playlist(owner, kind).await,
        }
        .map_err(problem)?;
        self.expand(playlist.tracks).await
    }

    async fn expand(&self, entries: Vec<TrackShort>) -> Result<Queue> {
        let missing: Vec<_> = entries
            .iter()
            .filter(|entry| entry.track.is_none())
            .map(TrackShort::track_id)
            .collect();
        let mut found = std::collections::HashMap::new();
        for batch in missing.chunks(100) {
            let tracks = self
                .client
                .tracks(batch.iter().map(String::as_str))
                .await
                .map_err(problem)?;
            found.extend(
                tracks
                    .into_iter()
                    .map(|track| (track.id.to_string(), track)),
            );
        }
        Ok(to_queue(entries.into_iter().filter_map(|entry| {
            entry
                .track
                .or_else(|| found.get(&entry.id.to_string()).cloned())
        })))
    }

    pub async fn audio(&self, track: &str) -> Result<Vec<Url>> {
        let options = DownloadOptions {
            quality: DownloadQuality::Normal,
            codecs: vec![AudioCodec::Mp3],
        };
        let response = self
            .client
            .download_info(self.uid.clone(), track, &options)
            .await
            .map_err(problem)?;
        if response.decryption_key.is_some() || response.codec != AudioCodec::Mp3 {
            return Err("Для этого трека сервис не предоставил совместимый аудиопоток.".into());
        }
        let urls: Vec<_> = response
            .urls
            .into_iter()
            .filter(|url| yandex_https(url.as_str()))
            .collect();
        if urls.is_empty() {
            return Err("Сервис не предоставил ссылку на аудио.".into());
        }
        Ok(urls)
    }
}

pub fn yandex_https(value: &str) -> bool {
    const DOMAINS: [&str; 4] = ["yandex.net", "yandex.ru", "yandex.com", "yandexcloud.net"];
    Url::parse(value).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.host_str().is_some_and(|host| {
                DOMAINS.iter().any(|domain| {
                    host == *domain
                        || host
                            .strip_suffix(domain)
                            .is_some_and(|part| part.ends_with('.'))
                })
            })
    })
}

fn login_url(value: &str) -> Option<String> {
    let url = Url::parse(value)
        .or_else(|_| Url::parse(&format!("https://{value}")))
        .ok()?;
    let known_host = matches!(
        url.host_str(),
        Some("ya.ru" | "yandex.ru" | "oauth.yandex.ru" | "oauth.yandex.com")
    );
    if known_host
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(url.path(), "/device" | "/device/")
        && url.query().is_none()
        && url.fragment().is_none()
    {
        Some(url.into())
    } else {
        None
    }
}

fn to_queue(tracks: impl IntoIterator<Item = yamu::models::Track>) -> Queue {
    tracks.into_iter().map(Track::from).collect()
}

fn status(error: &Error) -> Option<u16> {
    match error {
        Error::Api { status, .. } | Error::OAuth { status, .. } => Some(status.as_u16()),
        Error::Http(error) => error.status().map(|status| status.as_u16()),
        _ => None,
    }
}

fn problem(error: Error) -> String {
    match status(&error) {
        Some(401) => "Срок входа истёк. Войдите снова.".into(),
        Some(403) => "Яндекс ограничил доступ. Проверьте аккаунт и подписку Плюс.".into(),
        Some(404) => "Яндекс не нашёл запрошенный трек или плейлист.".into(),
        Some(429) => "Слишком много запросов. Попробуйте через минуту.".into(),
        Some(code) => format!("Яндекс вернул ошибку HTTP {code}. Попробуйте снова."),
        None => match error {
            Error::DeviceAuthorizationTimedOut { .. } => "Срок кода истёк. Запросите новый.".into(),
            Error::DownloadUnavailable { .. } => "Аудиопоток для этого трека недоступен.".into(),
            Error::Http(error) if error.is_timeout() => {
                "Яндекс не ответил вовремя. Попробуйте снова.".into()
            }
            Error::Http(error) if error.is_connect() => {
                "Не удалось подключиться к Яндексу. Проверьте соединение.".into()
            }
            _ => "Не удалось обработать ответ Яндекса.".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_media_hosts_under_yandex() {
        assert!(yandex_https("https://avatars.yandex.net/get-music/icon"));
        assert!(yandex_https("https://storage.mds.yandex.net/get-mp3/track"));
        for value in [
            "http://avatars.yandex.net/get-music/icon",
            "https://avatars.yandex.net.bad.test/track",
            "https://not-yandex.net/track",
            "https://user@avatars.yandex.net/track",
            "https://avatars.yandex.net:444/track",
        ] {
            assert!(!yandex_https(value), "accepted {value}");
        }
    }

    #[test]
    #[ignore = "requests a device code from the live Yandex OAuth endpoint"]
    fn yandex_issues_a_device_code() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let auth = DeviceAuth::builder()
                .device_name("RUSTEX MUSIC")
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap();
            let response = auth.request_device_code().await.unwrap_or_else(|error| {
                panic!("{}", problem(error));
            });
            assert!(!response.user_code.is_empty());
            assert!(response.expires_in > 0);
            let url = login_url(&response.verification_url);
            assert!(
                url.is_some(),
                "unrecognized verification URL shape: {}",
                response
                    .verification_url
                    .split(['?', '#'])
                    .next()
                    .unwrap_or_default()
            );
        });
    }
}

#[test]
#[ignore]
fn live_wave_diagnostic() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let credential = Credential::load().expect("credential").expect("no login");
        let (session, _) = connect(credential).await.expect("connect");
        let station = StationId {
            kind: "user".into(),
            tag: "onyourwave".into(),
        };
        let result = session
            .client
            .station_tracks(&station, None)
            .await
            .expect("station");
        println!(
            "entries={} tracks={} available={} batch={}",
            result.sequence.len(),
            result.sequence.iter().filter(|x| x.track.is_some()).count(),
            result
                .sequence
                .iter()
                .filter_map(|x| x.track.as_ref())
                .filter(|t| t.available != Some(false))
                .count(),
            result.batch_id.is_some()
        );
        let ids: Vec<_> = result
            .sequence
            .iter()
            .filter_map(|x| x.track.as_ref())
            .map(|t| t.id.to_string())
            .collect();
        let second = session.wave(ids.last().cloned()).await.expect("second");
        println!(
            "next_total={} next_new={}",
            second.len(),
            second.iter().filter(|t| !ids.contains(&t.id)).count()
        );
        let fresh = session.wave(None).await.expect("fresh");
        println!(
            "fresh_total={} fresh_new={}",
            fresh.len(),
            fresh.iter().filter(|t| !ids.contains(&t.id)).count()
        );
        for row in result.sequence.iter().take(2) {
            println!(
                "entry_kind={:?} track_present={} extra_keys={:?}",
                row.kind,
                row.track.is_some(),
                row.extra.keys().collect::<Vec<_>>()
            );
        }
    });
}
