use scraper::{Html, Selector, node::Node};
use serde_json::Value;

use crate::service::Result;

const UNAVAILABLE: &str = "Текст песни не найден в Яндекс Музыке и Genius.";

fn normalized(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn matching_song<'a>(data: &'a Value, title: &str, artists: &str) -> Option<&'a str> {
    let title = normalized(title);
    let artists: Vec<_> = artists
        .split(',')
        .map(normalized)
        .filter(|s| !s.is_empty())
        .collect();
    let sections = data.pointer("/response/sections")?.as_array()?;
    for section in sections {
        for hit in section.get("hits")?.as_array()? {
            let song = &hit["result"];
            let candidate_title = normalized(song["title"].as_str().unwrap_or_default());
            let candidate_artist =
                normalized(song["primary_artist"]["name"].as_str().unwrap_or_default());
            if candidate_title == title && artists.iter().any(|name| *name == candidate_artist) {
                let url = song["url"].as_str()?;
                let parsed = url::Url::parse(url).ok()?;
                if parsed.scheme() == "https"
                    && parsed.host_str() == Some("genius.com")
                    && parsed.username().is_empty()
                    && parsed.password().is_none()
                    && parsed.port().is_none()
                {
                    return Some(url);
                }
            }
        }
    }
    None
}

fn extract_lyrics(html: &str) -> Option<String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse(r#"[data-lyrics-container="true"]"#).ok()?;
    let mut result = String::new();
    for container in document.select(&selector) {
        for node in container.descendants() {
            match node.value() {
                Node::Text(text) => result.push_str(text),
                Node::Element(element) if element.name() == "br" => result.push('\n'),
                _ => {}
            }
        }
        result.push('\n');
    }
    let result = result.trim();
    (!result.is_empty()).then(|| result.to_owned())
}

pub async fn lyrics(client: &reqwest::Client, title: &str, artists: &str) -> Result<String> {
    let mut search =
        url::Url::parse("https://genius.com/api/search/multi").map_err(|_| UNAVAILABLE)?;
    search
        .query_pairs_mut()
        .append_pair("q", &format!("{artists} {title}"))
        .append_pair("per_page", "10");
    let response = client
        .get(search)
        .header("User-Agent", "Mozilla/5.0")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| UNAVAILABLE)?;
    let bytes = response.bytes().await.map_err(|_| UNAVAILABLE)?;
    if bytes.len() > 2_000_000 {
        return Err(UNAVAILABLE.into());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE)?;
    let url = matching_song(&data, title, artists).ok_or(UNAVAILABLE)?;
    let response = client
        .get(url)
        .header("User-Agent", "Mozilla/5.0")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| UNAVAILABLE)?;
    let bytes = response.bytes().await.map_err(|_| UNAVAILABLE)?;
    if bytes.len() > 4_000_000 {
        return Err(UNAVAILABLE.into());
    }
    extract_lyrics(&String::from_utf8_lossy(&bytes)).ok_or_else(|| UNAVAILABLE.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_artist_and_title_and_extracts_multiline_text() {
        let data = serde_json::json!({"response":{"sections":[{"hits":[
            {"result":{"title":"Song","primary_artist":{"name":"Wrong"},"url":"https://genius.com/wrong"}},
            {"result":{"title":"Song","primary_artist":{"name":"Artist"},"url":"https://genius.com/artist-song-lyrics"}}
        ]}]}});
        assert_eq!(
            matching_song(&data, "Song", "Artist"),
            Some("https://genius.com/artist-song-lyrics")
        );
        assert_eq!(matching_song(&data, "Song", "Other"), None);
        assert_eq!(
            extract_lyrics(
                r#"<div data-lyrics-container="true">First<br/>Second &amp; third</div>"#
            )
            .as_deref(),
            Some("First\nSecond & third")
        );
    }
}
