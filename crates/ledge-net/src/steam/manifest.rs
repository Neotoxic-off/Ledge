//! The `appmanifest_*.acf` files, in Valve's key-value text format.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    str::Chars,
};

use crate::{Bytes, PlainText, TransferState};

const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
/// The app itself. Deeper levels hold depots and user settings.
const APP_DEPTH: u32 = 1;

// Bits of `StateFlags`, as SteamDB documents them.
const UPDATE_RUNNING: u32 = 1 << 8;
const UPDATE_PAUSED: u32 = 1 << 9;
const UPDATE_STARTED: u32 = 1 << 10;
const DOWNLOADING: u32 = 1 << 20;
const ACTIVE: u32 = UPDATE_RUNNING | UPDATE_STARTED | DOWNLOADING;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Manifest {
    pub(super) name: PlainText,
    state_flags: u32,
    to_download: Bytes,
    to_stage: Bytes,
}

impl Manifest {
    /// `None` when Steam removed the file meanwhile or it names no app.
    pub(super) fn read(path: &Path) -> io::Result<Option<Self>> {
        let file = match File::open(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            file => file?,
        };
        let mut content = Vec::new();
        file.take(MAX_MANIFEST_BYTES).read_to_end(&mut content)?;
        Ok(Self::parse(&String::from_utf8_lossy(&content)))
    }

    fn parse(input: &str) -> Option<Self> {
        let mut manifest = Self::default();
        let mut depth = 0_u32;
        let mut pending_key = None;
        let mut characters = input.chars();
        while let Some(token) = next_token(&mut characters) {
            match token {
                Token::Open => {
                    depth = depth.saturating_add(1);
                    pending_key = None;
                }
                Token::Close => depth = depth.saturating_sub(1),
                Token::Text(text) => match pending_key.take() {
                    None => pending_key = Some(text),
                    Some(key) if depth == APP_DEPTH => manifest.set(&key, &text),
                    Some(_) => {}
                },
            }
        }
        (!manifest.name.is_empty()).then_some(manifest)
    }

    fn set(&mut self, key: &str, value: &str) {
        match key.to_ascii_lowercase().as_str() {
            "name" => self.name = PlainText::line(value),
            "stateflags" => self.state_flags = value.parse().unwrap_or(0),
            "bytestodownload" => self.to_download = Bytes(value.parse().unwrap_or(0)),
            "bytestostage" => self.to_stage = Bytes(value.parse().unwrap_or(0)),
            _ => {}
        }
    }

    /// `None` when no update is in progress.
    pub(super) fn state(&self) -> Option<TransferState> {
        if self.state_flags & UPDATE_PAUSED != 0 {
            Some(TransferState::Paused)
        } else if self.state_flags & ACTIVE != 0 {
            Some(TransferState::Downloading)
        } else {
            None
        }
    }

    /// The download folder holds unpacked files, so the staged size is the one to compare it with.
    pub(super) fn total(&self) -> Option<Bytes> {
        self.to_stage.known().or(self.to_download.known())
    }
}

pub(super) enum Token {
    Open,
    Close,
    Text(String),
}

pub(super) fn next_token(characters: &mut Chars<'_>) -> Option<Token> {
    loop {
        match characters.next()? {
            '{' => return Some(Token::Open),
            '}' => return Some(Token::Close),
            '"' => return quoted_text(characters).map(Token::Text),
            _ => {}
        }
    }
}

/// The text up to the closing quote, `None` when it is missing.
fn quoted_text(characters: &mut Chars<'_>) -> Option<String> {
    let mut text = String::new();
    loop {
        match characters.next()? {
            '"' => return Some(text),
            '\\' => text.push(characters.next()?),
            character => text.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Manifest;

    #[test]
    fn parse_refuses_a_file_without_a_name() {
        assert_eq!(Manifest::parse(""), None);
        let nameless = r#""AppState" { "appid" "1" }"#;
        assert_eq!(Manifest::parse(nameless), None);
    }

    proptest! {
        #[test]
        fn parse_never_panics(input in "[\"{}\\\\a-z0-9\n ]{0,80}") {
            let _manifest = Manifest::parse(&input);
        }
    }
}
