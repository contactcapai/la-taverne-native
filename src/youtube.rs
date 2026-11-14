//! Strict YouTube identifiers for local audio playback; no embedded video player.
pub fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub fn source_id(source: &str) -> Option<&str> {
    source
        .strip_prefix("youtube-audio:")
        .or_else(|| source.strip_prefix("youtube:"))
        .filter(|id| valid_id(id))
}
pub fn url_id(text: &str) -> Option<String> {
    let url = reqwest::Url::parse(text.trim()).ok()?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let id = match url.host_str()? {
        "youtu.be" => url.path().trim_matches('/').to_string(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            if url.path() == "/watch" {
                url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned()
            } else {
                let mut parts = url.path().trim_matches('/').split('/');
                if !matches!(parts.next()?, "shorts" | "embed" | "live") {
                    return None;
                }
                let id = parts.next()?.to_string();
                if parts.next().is_some() {
                    return None;
                }
                id
            }
        }
        _ => return None,
    };
    valid_id(&id).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn youtube_links_and_audio_sources_are_strict() {
        assert_eq!(
            url_id("https://youtu.be/v1tW5sBiiQQ?t=10").as_deref(),
            Some("v1tW5sBiiQQ")
        );
        assert_eq!(
            url_id("https://www.youtube.com/watch?v=v1tW5sBiiQQ").as_deref(),
            Some("v1tW5sBiiQQ")
        );
        assert!(url_id("https://youtube.com.evil.invalid/watch?v=v1tW5sBiiQQ").is_none());
        assert!(url_id("https://user:secret@youtube.com/watch?v=v1tW5sBiiQQ").is_none());
        assert!(url_id("https://youtube.com/shorts/v1tW5sBiiQQ/extra").is_none());
        assert_eq!(source_id("youtube-audio:v1tW5sBiiQQ"), Some("v1tW5sBiiQQ"));
        assert_eq!(source_id("youtube:v1tW5sBiiQQ"), Some("v1tW5sBiiQQ"));
        assert!(source_id("youtube-audio:--exec=cmd").is_none());
    }
}
