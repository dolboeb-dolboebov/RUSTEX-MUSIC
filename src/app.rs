use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use eframe::egui;
use futures_util::future::AbortHandle;
use url::Url;

use crate::{
    audio::{Audio, Outcome, Progress},
    cover_cache::{CoverCache, fetch_cover},
    service::{self, Credential, LoginCode, Playlist, Queue, Result, Session, Track},
    timeline::Timeline,
    worker::Worker,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Artist,
    Wave,
    Search,
    Liked,
    Playlists,
}

pub enum Load<T> {
    Empty,
    Loading,
    Ready(T),
    Error(String),
}

impl<T> From<Result<T>> for Load<T> {
    fn from(result: Result<T>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(error) => Self::Error(error),
        }
    }
}

enum Event {
    Artist(u64, Result<Queue>),
    Code(LoginCode),
    Session(Result<Option<(Session, Credential)>>),
    Search(u64, u32, Result<(Queue, bool)>),
    Liked(Result<(Queue, Vec<String>)>),
    Like(Track, bool, Result<()>),
    Playlists(Result<Vec<Playlist>>),
    Playlist(u64, Result<Queue>),
    Wave(u64, Result<(Option<String>, Queue)>),
    Stream(u64, Result<Vec<Url>>),
    Cover(String, Option<egui::ColorImage>),
    Lyrics(String, Result<String>),
}

pub struct App {
    pub artist_info: (String, String),
    pub artist_tracks: Load<Queue>,
    pub artist_back: View,
    artist_epoch: u64,
    worker: Worker,
    ctx: egui::Context,
    tx: mpsc::Sender<(u64, Event)>,
    rx: mpsc::Receiver<(u64, Event)>,
    session_epoch: u64,
    auth_task: Option<AbortHandle>,
    search_task: Option<AbortHandle>,
    stream_task: Option<AbortHandle>,
    playlist_task: Option<AbortHandle>,
    wave_task: Option<AbortHandle>,
    search_epoch: u64,
    stream_epoch: u64,
    playlist_epoch: u64,
    wave_epoch: u64,
    wave_cursor: Option<String>,
    history: VecDeque<String>,
    started: bool,
    listened: f64,
    last_clock: Option<Instant>,
    wave_waiting: bool,
    pub wave_active: bool,
    cover_client: reqwest::Client,
    cover_cache: Option<CoverCache>,
    cover_limits: Arc<tokio::sync::Semaphore>,
    covers: HashMap<String, Option<egui::TextureHandle>>,
    cover_order: VecDeque<String>,
    pub session: Option<Session>,
    pub code: Option<LoginCode>,
    pub notice: Option<String>,
    pub view: View,
    pub search: String,
    pub searched: String,
    pub results: Load<Queue>,
    pub more: bool,
    pub next_page: u32,
    pub liked: Load<Queue>,
    liked_ids: HashSet<String>,
    pending_likes: HashSet<String>,
    pub playlists: Load<Vec<Playlist>>,
    pub playlist: Option<Playlist>,
    pub playlist_tracks: Load<Queue>,
    pub queue: Vec<Track>,
    pub index: Option<usize>,
    pub show_queue: bool,
    pub volume: f64,
    pub previous_volume: f64,
    pub fade: bool,
    pub show_lyrics: bool,
    pub lyrics: Load<String>,
    pub lyrics_track: Option<String>,
    pub playing: bool,
    pub resolving: bool,
    pub player_notice: Option<String>,
    pub timeline: Timeline,
    urls: VecDeque<Url>,
    audio: Option<Audio>,
}

impl App {
    pub fn new(ctx: egui::Context, worker: Worker, cover_client: reqwest::Client) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            artist_info: Default::default(),
            artist_tracks: Load::Empty,
            artist_back: View::Search,
            artist_epoch: 0,
            worker,
            ctx,
            tx,
            rx,
            session_epoch: 0,
            auth_task: None,
            search_task: None,
            stream_task: None,
            playlist_task: None,
            wave_task: None,
            search_epoch: 0,
            stream_epoch: 0,
            playlist_epoch: 0,
            wave_epoch: 0,
            wave_cursor: None,
            history: VecDeque::new(),
            started: false,
            listened: 0.,
            last_clock: None,
            wave_waiting: false,
            wave_active: false,
            cover_client,
            cover_cache: CoverCache::from_settings(),
            cover_limits: Arc::new(tokio::sync::Semaphore::new(4)),
            covers: HashMap::new(),
            cover_order: VecDeque::new(),
            session: None,
            code: None,
            notice: None,
            view: View::Wave,
            search: String::new(),
            searched: String::new(),
            results: Load::Empty,
            more: false,
            next_page: 0,
            liked: Load::Empty,
            liked_ids: HashSet::new(),
            pending_likes: HashSet::new(),
            playlists: Load::Empty,
            playlist: None,
            playlist_tracks: Load::Empty,
            queue: Vec::new(),
            index: None,
            show_queue: false,
            volume: 0.65,
            previous_volume: 0.65,
            fade: false,
            show_lyrics: false,
            lyrics: Load::Empty,
            lyrics_track: None,
            playing: false,
            resolving: false,
            player_notice: None,
            timeline: Timeline::default(),
            urls: VecDeque::new(),
            audio: None,
        };
        app.auth_task = Some(app.spawn(|| async {
            let result = match Credential::load() {
                Ok(Some(credential)) => service::connect(credential).await.map(Some),
                Ok(None) => Ok(None),
                Err(error) => Err(error),
            };
            Event::Session(result)
        }));
        app
    }

    fn spawn<F>(&self, job: impl FnOnce() -> F + Send + 'static) -> AbortHandle
    where
        F: Future<Output = Event> + 'static,
    {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let epoch = self.session_epoch;
        self.worker.spawn(move || async move {
            let event = job().await;
            if tx.send((epoch, event)).is_ok() {
                ctx.request_repaint();
            }
        })
    }

    pub fn tick(&mut self) {
        while let Ok((epoch, event)) = self.rx.try_recv() {
            if epoch == self.session_epoch {
                self.handle(event);
            }
        }
        if self.wave_active && self.playing && self.progress().advancing {
            if !self.started {
                self.started = true;
                self.report_wave("trackStarted");
            }
            if let Some(last) = self.last_clock.replace(Instant::now()) {
                self.listened += last.elapsed().as_secs_f64();
            }
        } else {
            self.last_clock = None;
        }
        let outcome = self.audio.as_ref().and_then(Audio::take_outcome);
        self.handle_outcome(outcome);
        if self.playing {
            self.ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    fn handle_outcome(&mut self, outcome: Option<Outcome>) {
        match outcome {
            Some(Outcome::Ended) => {
                self.report_wave("trackFinished");
                self.started = false;
                if self.can_next() {
                    self.next();
                } else {
                    self.audio = None;
                    self.timeline.reset();
                    self.playing = false;
                    self.player_notice = Some("Очередь закончилась".into());
                }
            }
            Some(Outcome::Failed) => self.try_source(),
            None => {}
        }
    }
    fn handle(&mut self, event: Event) {
        match event {
            Event::Artist(epoch, result) if epoch == self.artist_epoch => {
                self.artist_tracks = result.into()
            }
            Event::Code(code) => self.code = Some(code),
            Event::Session(result) => {
                self.auth_task = None;
                self.code = None;
                match result {
                    Ok(Some((session, credential))) => {
                        self.history = windows_registry::CURRENT_USER
                            .open(r"Software\Rustik")
                            .and_then(|k| k.get_string(session.history_key()))
                            .ok()
                            .and_then(|v| serde_json::from_str(&v).ok())
                            .unwrap_or_default();
                        self.session = Some(session);
                        self.notice = credential.save().err();
                        self.load_liked();
                        self.load_playlists();
                    }
                    Ok(None) => {}
                    Err(error) => self.notice = Some(error),
                }
            }
            Event::Search(sequence, page, result) if sequence == self.search_epoch => {
                self.search_task = None;
                match result {
                    Ok((tracks, more)) => {
                        self.more = more;
                        self.next_page = page.saturating_add(1);
                        if page > 0
                            && let Load::Ready(previous) = &self.results
                        {
                            self.results = Load::Ready(
                                previous.iter().chain(tracks.iter()).cloned().collect(),
                            );
                        } else {
                            self.results = Load::Ready(tracks);
                        }
                    }
                    Err(error) if page > 0 => self.notice = Some(error),
                    Err(error) => self.results = Load::Error(error),
                }
            }
            Event::Liked(result) => {
                self.liked = result
                    .map(|(tracks, ids)| {
                        self.liked_ids = ids.into_iter().collect();
                        tracks
                    })
                    .into();
            }
            Event::Like(track, liked, result) => {
                self.pending_likes.remove(&track.id);
                match result {
                    Ok(()) => self.update_liked(track, liked),
                    Err(error) => self.notice = Some(error),
                }
            }
            Event::Playlists(result) => self.playlists = result.into(),
            Event::Playlist(sequence, result) if sequence == self.playlist_epoch => {
                self.playlist_task = None;
                self.playlist_tracks = result.into();
            }
            Event::Wave(sequence, result) if sequence == self.wave_epoch => {
                self.wave_task = None;
                match result {
                    Ok((cursor, tracks)) => {
                        self.wave_cursor = cursor;
                        self.queue.extend(tracks.iter().cloned());
                        if !self.wave_waiting {
                            return;
                        }
                        self.wave_waiting = false;
                        if let Some(next) = self.next_index() {
                            self.play_index(next);
                        }
                    }
                    Err(error) => {
                        self.wave_waiting = false;
                        self.player_notice = Some(error);
                        if self.index.is_none() {
                            self.notice = self.player_notice.clone();
                            self.stop_wave();
                        }
                    }
                }
            }
            Event::Stream(sequence, result) if sequence == self.stream_epoch => {
                self.stream_task = None;
                self.resolving = false;
                match result {
                    Ok(urls) => {
                        self.urls = urls.into();
                        self.try_source();
                    }
                    Err(error) => {
                        self.player_notice = Some(error);
                        self.playing = false;
                    }
                }
            }
            Event::Cover(url, image) => {
                self.cover_order.push_back(url.clone());
                let texture = image.map(|pixels| {
                    self.ctx
                        .load_texture(&url, pixels, egui::TextureOptions::LINEAR)
                });
                self.covers.insert(url, texture);
                while self.cover_order.len() > 200 {
                    if let Some(old) = self.cover_order.pop_front() {
                        self.covers.remove(&old);
                    }
                }
            }
            Event::Lyrics(id, result) if self.lyrics_track.as_deref() == Some(&id) => {
                self.lyrics = result.into();
            }
            _ => {}
        }
    }

    pub fn connecting(&self) -> bool {
        self.auth_task.is_some()
    }

    pub fn start_login(&mut self) {
        if self.connecting() {
            return;
        }
        self.notice = None;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let epoch = self.session_epoch;
        self.auth_task = Some(self.spawn(move || async move {
            let result = service::authorize(move |code| {
                let _ = tx.send((epoch, Event::Code(code)));
                ctx.request_repaint();
            })
            .await;
            Event::Session(result.map(Some))
        }));
    }

    pub fn cancel_login(&mut self) {
        if let Some(job) = self.auth_task.take() {
            job.abort();
            self.session_epoch += 1;
            self.code = None;
        }
    }

    pub fn sign_out(&mut self) {
        if let Err(error) = Credential::clear() {
            self.notice = Some(error);
            return;
        }
        self.session_epoch += 1;
        self.stop_audio();
        self.stop_wave();
        if let Some(job) = self.search_task.take() {
            job.abort();
        }
        self.session = None;
        self.notice = None;
        self.search.clear();
        self.searched.clear();
        self.view = View::Wave;
        self.results = Load::Empty;
        self.liked = Load::Empty;
        self.liked_ids.clear();
        self.pending_likes.clear();
        self.playlists = Load::Empty;
        self.close_playlist();
        self.covers.clear();
        self.cover_order.clear();
        self.queue.clear();
        self.index = None;
        self.show_queue = false;
    }

    pub fn open_artist(&mut self, info: (String, String)) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.view != View::Artist {
            self.artist_back = self.view;
        }
        self.view = View::Artist;
        self.show_queue = false;
        self.artist_info = info.clone();
        self.artist_tracks = Load::Loading;
        self.artist_epoch += 1;
        let epoch = self.artist_epoch;
        self.spawn(move || async move { Event::Artist(epoch, session.artist(info.0).await) });
    }
    pub fn submit_search(&mut self) {
        self.searched = self.search.trim().to_owned();
        self.notice = None;
        self.more = false;
        self.next_page = 0;
        if self.searched.is_empty() {
            if let Some(job) = self.search_task.take() {
                job.abort();
            }
            self.search_epoch += 1;
            self.results = Load::Empty;
        } else {
            self.results = Load::Loading;
            self.find_page(0);
        }
    }

    pub fn search_busy(&self) -> bool {
        self.search_task.is_some()
    }

    pub fn find_page(&mut self, page: u32) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if let Some(job) = self.search_task.take() {
            job.abort();
        }
        self.search_epoch += 1;
        let sequence = self.search_epoch;
        let query = self.searched.clone();
        self.search_task = Some(self.spawn(move || async move {
            Event::Search(sequence, page, session.search(&query, page).await)
        }));
    }

    pub fn load_liked(&mut self) {
        if let Some(session) = self.session.clone() {
            self.liked = Load::Loading;
            self.spawn(move || async move { Event::Liked(session.liked().await) });
        }
    }

    pub fn like_status(&self, track: &Track) -> (bool, bool) {
        (
            self.liked_ids.contains(&track.id),
            matches!(self.liked, Load::Ready(_)) && !self.pending_likes.contains(&track.id),
        )
    }

    pub fn toggle_like(&mut self, track: Track) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let (liked, enabled) = self.like_status(&track);
        if enabled {
            self.pending_likes.insert(track.id.clone());
            self.spawn(move || async move {
                let result = session.set_like(&track.id, !liked).await;
                Event::Like(track, !liked, result)
            });
        }
    }

    fn update_liked(&mut self, track: Track, liked: bool) {
        if let Load::Ready(tracks) = &mut self.liked {
            if liked {
                self.liked_ids.insert(track.id.clone());
                *tracks = std::iter::once(track)
                    .chain(tracks.iter().cloned())
                    .collect();
            } else {
                self.liked_ids.remove(&track.id);
                *tracks = tracks
                    .iter()
                    .filter(|item| item.id != track.id)
                    .cloned()
                    .collect();
            }
        }
    }

    pub fn load_playlists(&mut self) {
        if let Some(session) = self.session.clone() {
            self.playlists = Load::Loading;
            self.spawn(move || async move { Event::Playlists(session.playlists().await) });
        }
    }

    pub fn open_playlist(&mut self, playlist: Playlist) {
        if let Some(session) = self.session.clone() {
            self.close_playlist();
            self.playlist = Some(playlist.clone());
            self.playlist_tracks = Load::Loading;
            let sequence = self.playlist_epoch;
            self.playlist_task = Some(self.spawn(move || async move {
                Event::Playlist(sequence, session.playlist(playlist).await)
            }));
        }
    }

    pub fn close_playlist(&mut self) {
        if let Some(job) = self.playlist_task.take() {
            job.abort();
        }
        self.playlist_epoch += 1;
        self.playlist = None;
        self.playlist_tracks = Load::Empty;
    }

    pub fn cover(&mut self, url: &str) -> Option<egui::TextureId> {
        if let Some(value) = self.covers.get(url) {
            return value.as_ref().map(egui::TextureHandle::id);
        }
        // A fast scroll should not let hundreds of queued requests delay the visible rows.
        let Ok(permit) = self.cover_limits.clone().try_acquire_owned() else {
            return None;
        };
        let key = url.to_owned();
        self.covers.insert(key.clone(), None);
        let client = self.cover_client.clone();
        let cache = self.cover_cache.clone();
        self.spawn(move || async move {
            let image = fetch_cover(&client, cache, &key).await;
            drop(permit);
            Event::Cover(key, image)
        });
        None
    }

    pub fn play_from(&mut self, tracks: &Queue, index: usize) {
        self.stop_wave();
        self.queue = tracks.to_vec();
        self.play_index(index);
    }

    pub fn start_wave(&mut self) {
        if self.wave_active {
            return;
        }
        self.notice = None;
        self.stop_audio();
        self.queue.clear();
        self.index = None;
        self.wave_cursor = None;
        self.wave_active = true;
        self.request_wave();
    }

    pub fn wave_busy(&self) -> bool {
        self.wave_waiting
    }

    fn request_wave(&mut self) {
        self.stop_audio();
        self.wave_waiting = true;
        self.fetch_wave();
    }

    fn fetch_wave(&mut self) {
        if self.wave_task.is_some() {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        self.wave_epoch += 1;
        let sequence = self.wave_epoch;
        let mut cursor = self.wave_cursor.clone();
        let recent = self.queue[self.queue.len().saturating_sub(100)..].to_vec();
        let history = self.history.clone();
        let seeds: Vec<_> = self.liked_ids.iter().cloned().collect();
        self.wave_task = Some(self.spawn(move || async move {
            let mut queue: Vec<_> = recent
                .iter()
                .rev()
                .take(5)
                .rev()
                .map(|t| t.id.clone())
                .collect();
            if queue.is_empty() {
                queue = history.iter().rev().take(10).rev().cloned().collect();
            }
            let mut rotation = 0;
            loop {
                for _ in 0..4 {
                    match session.rotor_batch(cursor.as_deref(), &queue).await {
                        Ok((sid, batch)) => {
                            cursor = Some(sid);
                            queue = batch.iter().map(|t| t.id.clone()).collect();
                            let candidates: Vec<_> = batch
                                .iter()
                                .filter(|t| !history.contains(&t.id))
                                .cloned()
                                .collect();
                            let fresh = service::diverse(&recent, &candidates);
                            if !fresh.is_empty() {
                                return Event::Wave(sequence, Ok((cursor, fresh)));
                            }
                        }
                        Err(e) if e.contains("через минуту") => {
                            tokio::time::sleep(Duration::from_secs(60)).await;
                            continue;
                        }
                        Err(_) => {
                            cursor = None;
                            break;
                        }
                    }
                }
                let result = session
                    .fresh_wave(
                        recent.last().map(|t| t.id.clone()),
                        recent.clone(),
                        rotation,
                        &seeds,
                    )
                    .await
                    .map(|batch| {
                        batch
                            .iter()
                            .filter(|t| !history.contains(&t.id))
                            .cloned()
                            .collect::<Queue>()
                    });
                match result {
                    Ok(tracks) if !tracks.is_empty() => {
                        return Event::Wave(sequence, Ok((cursor, tracks)));
                    }
                    Err(e)
                        if e.contains("401") || e.contains("Войдите") || e.contains("подписку") =>
                    {
                        return Event::Wave(sequence, Err(e));
                    }
                    Err(e) if e.contains("через минуту") => {
                        tokio::time::sleep(Duration::from_secs(60)).await
                    }
                    _ => {
                        tokio::time::sleep(Duration::from_secs((1u64 << rotation.min(5)).min(30)))
                            .await
                    }
                }
                rotation = rotation.wrapping_add(1);
            }
        }));
    }
    fn stop_wave(&mut self) {
        if let Some(job) = self.wave_task.take() {
            job.abort();
        }
        self.wave_epoch += 1;
        self.wave_active = false;
        self.wave_waiting = false;
        self.wave_cursor = None;
    }

    pub fn enqueue(&mut self, track: Track) {
        if track.available {
            self.queue.push(track);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.queue.get(self.index?)
    }

    pub fn toggle_lyrics(&mut self) {
        self.show_lyrics = !self.show_lyrics;
        if self.show_lyrics {
            self.load_lyrics();
        }
    }

    fn load_lyrics(&mut self) {
        let Some(track) = self.current().cloned() else {
            return;
        };
        let Some(session) = self.session.clone() else {
            return;
        };
        self.lyrics_track = Some(track.id.clone());
        self.lyrics = Load::Loading;
        let client = self.cover_client.clone();
        self.spawn(move || async move {
            let result = match session.lyrics(&track.id).await {
                Ok(text) => Ok(text),
                Err(_) => crate::genius::lyrics(&client, &track.title, &track.artists).await,
            };
            Event::Lyrics(track.id.clone(), result)
        });
    }

    pub fn progress(&self) -> Progress {
        self.audio
            .as_ref()
            .map(Audio::progress)
            .unwrap_or(Progress {
                position: 0.0,
                duration: 0.0,
                can_seek: false,
                busy: self.resolving,
                advancing: false,
            })
    }

    pub fn play_index(&mut self, index: usize) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let Some(track) = self.queue.get(index).filter(|track| track.available) else {
            return;
        };
        let id = track.id.clone();
        self.wave_waiting = false;
        self.stop_audio();
        self.index = Some(index);
        if self.wave_active {
            self.history.retain(|prev| prev != &id);
            self.history.push_back(id.clone());
            while self.history.len() > 100 {
                self.history.pop_front();
            }
            if !cfg!(test)
                && let Ok(key) = windows_registry::CURRENT_USER.create(r"Software\Rustik")
                && let Ok(value) = serde_json::to_string(&self.history)
            {
                let _ = key.set_string(session.history_key(), value);
            }
        }
        if self.wave_active && self.queue.len() <= index + 3 {
            self.fetch_wave();
        }
        if self.show_lyrics {
            self.load_lyrics();
        } else {
            self.lyrics_track = None;
        }
        self.resolving = true;
        self.playing = true;
        let sequence = self.stream_epoch;
        self.stream_task = Some(
            self.spawn(move || async move { Event::Stream(sequence, session.audio(&id).await) }),
        );
    }

    fn report_wave(&self, kind: &'static str) {
        if cfg!(test) || !self.started || !self.wave_active {
            return;
        }
        let Some(track) = self.index.and_then(|i| self.queue.get(i)) else {
            return;
        };
        if let (Some(info), Some(session)) = (track.rotor.clone(), self.session.clone()) {
            let length = track.duration;
            let elapsed = self.listened.min(length);
            self.worker.spawn(move || async move {
                session.feedback(info, kind, elapsed, length).await;
            });
        }
    }

    fn stop_audio(&mut self) {
        self.report_wave("skip");
        self.started = false;
        self.listened = 0.;
        self.last_clock = None;
        if let Some(job) = self.stream_task.take() {
            job.abort();
        }
        self.stream_epoch += 1;
        self.audio = None;
        self.timeline.reset();
        self.urls.clear();
        self.resolving = false;
        self.playing = false;
        self.player_notice = None;
    }

    fn try_source(&mut self) {
        self.audio = None;
        self.timeline.reset();
        while let Some(url) = self.urls.pop_front() {
            if let Ok(audio) = Audio::open(&url, self.volume, self.fade, &self.ctx) {
                if !self.playing {
                    let _ = audio.set_playing(false);
                }
                self.audio = Some(audio);
                return;
            }
        }
        self.playing = false;
        self.player_notice = Some("Windows не смогла воспроизвести этот поток.".into());
    }

    pub fn next_index(&self) -> Option<usize> {
        let first = self.index.map_or(0, |index| index + 1);
        self.queue
            .get(first..)?
            .iter()
            .position(|track| track.available)
            .map(|offset| first + offset)
    }

    pub fn next(&mut self) {
        if let Some(index) = self.next_index() {
            self.play_index(index);
        } else if self.wave_active {
            self.request_wave();
        }
    }

    pub fn can_next(&self) -> bool {
        self.next_index().is_some() || (self.wave_active && !self.wave_busy())
    }

    pub fn previous(&mut self) {
        if let Some(current) = self.index {
            let progress = self.progress();
            if progress.can_seek && progress.position > 3.0 {
                self.seek(0.0);
            } else if let Some(prev) = self.queue[..current]
                .iter()
                .rposition(|track| track.available)
            {
                self.play_index(prev);
            } else if progress.can_seek {
                self.seek(0.0);
            }
        }
    }

    pub fn toggle_play(&mut self) {
        if self.wave_busy() {
            return;
        }
        if let Some(audio) = &self.audio {
            match audio.set_playing(!self.playing) {
                Ok(()) => self.playing = !self.playing,
                Err(_) => self.player_notice = Some("Не удалось изменить воспроизведение.".into()),
            }
        } else if self.resolving {
            self.playing = !self.playing;
        } else if let Some(index) = self.index.or_else(|| self.next_index()) {
            self.play_index(index);
        }
    }

    pub fn seek(&mut self, position: f64) {
        if let Some(audio) = &self.audio {
            match audio.seek(position) {
                Ok(()) => self.timeline.seeking(position, Instant::now()),
                Err(_) => {
                    self.player_notice = Some("Перемотка недоступна.".into());
                    self.ctx.request_repaint();
                }
            }
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        if volume > 0.0 {
            self.previous_volume = volume;
        }
        self.volume = volume;
        if let Some(audio) = &self.audio
            && audio.set_volume(volume, self.fade).is_err()
        {
            self.player_notice = Some("Не удалось изменить громкость.".into());
        }
    }
}

#[test]
#[ignore = "Uses the signed-in Yandex account and requests wave recommendations"]
fn wave_progresses_through_multiple_batches() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let ctx = egui::Context::default();
    let mut app = App::new(ctx, Worker::new().unwrap(), reqwest::Client::new());
    let deadline = Instant::now() + Duration::from_secs(180);
    while app.session.is_none() && Instant::now() < deadline {
        app.tick();
        if let Some(error) = &app.notice {
            panic!("Login: {error}");
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(app.session.is_some(), "No logged-in session");
    app.volume = 0.0;
    app.start_wave();
    let mut unique = HashSet::new();
    let mut played = 0;
    let mut batches = 0;
    let mut queued = 0;
    while played < 60 && Instant::now() < deadline {
        while app.wave_busy() && Instant::now() < deadline {
            app.tick();
            thread::sleep(Duration::from_millis(25));
        }
        assert!(app.wave_active, "Wave stopped: {:?}", app.player_notice);
        assert!(app.index.is_some(), "No track: {:?}", app.player_notice);
        let old_index = app.index.unwrap();
        assert!(
            !app.queue[..old_index]
                .iter()
                .rev()
                .take(5)
                .any(|other| service::same_artist(other, &app.queue[old_index])),
            "artist repeated at {played}"
        );
        if played % 10 == 0 {
            println!("checkpoint {played}");
        }
        assert!(
            unique.insert(app.queue[old_index].id.clone()),
            "repeat after {played}"
        );
        if played == 0 {
            let artist = app.queue[old_index].credits[0].clone();
            app.open_artist(artist);
        }
        if app.queue.len() > queued {
            if queued > 0 {
                batches += 1;
            }
            queued = app.queue.len();
        }
        app.handle_outcome(Some(Outcome::Ended));
        played += 1;

        if !app.wave_busy() {
            assert!(app.index.unwrap() > old_index);
        }
    }
    assert!(
        matches!(&app.artist_tracks,Load::Ready(t) if !t.is_empty()),
        "artist missing"
    );
    println!("unique={}", unique.len());
    assert_eq!(played, 60, "Wave timed out");
    assert!(batches >= 2, "Not enough batches: {batches}");
    println!(
        "simulated completed tracks={played}, additional batches received={batches}, queued={}",
        app.queue.len()
    );
    app.stop_wave();
    app.stop_audio();
}

#[test]
#[ignore = "Uses real recommendations, with simulated track completion and local history"]
fn wave_restarts() {
    let mut app = App::new(
        egui::Context::default(),
        Worker::new().unwrap(),
        reqwest::Client::new(),
    );
    let deadline = Instant::now() + Duration::from_secs(150);
    let mut seen = HashSet::new();
    let wait = |app: &mut App| {
        while (app.session.is_none() || app.wave_busy()) && Instant::now() < deadline {
            app.tick();
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(Instant::now() < deadline);
    };
    wait(&mut app);
    app.volume = 0.;
    for round in 1..=4 {
        app.start_wave();
        for index in 0..10 {
            wait(&mut app);
            assert_eq!(app.index, Some(index));
            assert!(seen.insert(app.queue[index].id.clone()));
            if index < 9 {
                app.handle_outcome(Some(Outcome::Ended));
            }
        }
        println!("restart {round} cumulative unique {}", seen.len());
        app.stop_wave();
        app.stop_audio();
        app.history = serde_json::from_str(&serde_json::to_string(&app.history).unwrap()).unwrap();
    }
}
