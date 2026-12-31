//! The lrclib.net lookup.

use serde::Deserialize;
use ureq::{Agent, http::StatusCode};

use super::{Lyrics, Track, parse_lrc};
use crate::{Bytes, Error, PlainText, Result, SecureUrl, http};

pub const LRCLIB_URL: &str = "https://lrclib.net";

const MAX_ANSWER: Bytes = Bytes(256 * 1024);

pub struct LyricsClient {
    agent: Agent,
    service: SecureUrl,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl LyricsClient {
    /// `service` is normally [`LRCLIB_URL`].
    #[must_use]
    pub fn new(service: SecureUrl) -> Self {
        Self {
            agent: http::internet_agent(),
            service,
        }
    }

    /// `None` when the service has no lyrics for the track.
    ///
    /// # Errors
    /// When the request fails or the answer is too large or malformed.
    pub fn find(&self, track: &Track) -> Result<Option<Lyrics>> {
        let mut request = self
            .agent
            .get(self.service.join("/api/get"))
            .query("artist_name", &track.artist)
            .query("track_name", &track.title);
        if let Some(album) = &track.album {
            request = request.query("album_name", album);
        }
        if let Some(duration) = track.duration {
            request = request.query("duration", duration.as_secs().to_string());
        }
        let response = request.call()?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let content = http::read_success(response, MAX_ANSWER)?;
        let answer: Answer = serde_json::from_slice(&content)
            .map_err(|_| Error::Protocol("the lyrics are not valid JSON"))?;
        Ok(answer.into_lyrics())
    }
}

impl Answer {
    fn into_lyrics(self) -> Option<Lyrics> {
        if self.instrumental {
            return Some(Lyrics::Instrumental);
        }
        let synced = self.synced_lyrics.as_deref().map(parse_lrc);
        if let Some(synced) = synced.filter(|synced| !synced.lines().is_empty()) {
            return Some(Lyrics::Synced(synced));
        }
        self.plain_lyrics
            .map(|plain| Lyrics::Plain(PlainText::body(&plain)))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ureq::http::StatusCode;

    use super::{LyricsClient, MAX_ANSWER};
    use crate::{
        Error, PlainText, SecureUrl,
        lyrics::{Lyrics, Track},
        test_http::{FakeHttp, TestResult, answer},
    };

    fn track() -> Track {
        Track {
            artist: "A & B".into(),
            title: "Song".into(),
            album: None,
            duration: Some(Duration::from_millis(61_900)),
        }
    }

    fn client(server: &FakeHttp) -> TestResult<LyricsClient> {
        Ok(LyricsClient::new(SecureUrl::parse(&server.base_url)?))
    }

    fn find_in(body: &str) -> TestResult<Option<Lyrics>> {
        let server = FakeHttp::start(vec![answer("200 OK", "", body)])?;
        Ok(client(&server)?.find(&track())?)
    }

    #[test]
    fn find_sends_the_track() -> TestResult {
        let server = FakeHttp::start(vec![answer("404 Not Found", "", "{}")])?;
        assert_eq!(client(&server)?.find(&track())?, None);
        let requests = server.requests()?;
        let expected = "GET /api/get?artist_name=A%20%26%20B&track_name=Song&duration=61 ";
        assert!(requests[0].starts_with(expected), "{}", requests[0]);
        Ok(())
    }

    #[test]
    fn find_prefers_synced_lyrics() -> TestResult {
        let found = find_in(r#"{"plainLyrics":"one","syncedLyrics":"[00:01.50] one"}"#)?;
        assert!(matches!(found, Some(Lyrics::Synced(synced)) if synced.lines().len() == 1));
        Ok(())
    }

    #[test]
    fn find_falls_back_to_plain_lyrics() -> TestResult {
        let found = find_in(r#"{"plainLyrics":"one\ntwo","syncedLyrics":""}"#)?;
        assert_eq!(found, Some(Lyrics::Plain(PlainText::body("one\ntwo"))));
        let instrumental = find_in(r#"{"instrumental":true}"#)?;
        assert_eq!(instrumental, Some(Lyrics::Instrumental));
        Ok(())
    }

    #[test]
    fn find_refuses_large_broken_and_redirected_answers() -> TestResult {
        let too_large = " ".repeat(usize::try_from(MAX_ANSWER.0)? + 1);
        let server = FakeHttp::start(vec![
            answer("200 OK", "", &too_large),
            answer("200 OK", "", "not json"),
            answer("302 Found", "Location: http://example.com/\r\n", ""),
        ])?;
        let client = client(&server)?;
        assert!(matches!(client.find(&track()), Err(Error::TooLarge(_))));
        assert!(matches!(client.find(&track()), Err(Error::Protocol(_))));
        assert!(matches!(
            client.find(&track()),
            Err(Error::Status(StatusCode::FOUND))
        ));
        Ok(())
    }
}
