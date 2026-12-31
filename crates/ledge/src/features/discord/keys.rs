//! The secret of the application and its tokens, in the Credential Manager.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ledge_net::{
    Secret,
    discord::{ClientId, Tokens},
};
use ledge_win::credentials::{self, Credential, CredentialName};
use serde::{Deserialize, Serialize};

/// A token about to expire is replaced before it is used.
const MARGIN: Duration = Duration::from_hours(1);

#[derive(Serialize, Deserialize)]
struct StoredTokens {
    access: String,
    refresh: String,
    /// Seconds since 1970.
    expires_at: u64,
}

/// Tokens as they were kept.
pub struct KnownTokens {
    pub access: Secret,
    pub refresh: Secret,
    pub is_expired: bool,
}

pub fn save_secret(client: &ClientId, secret: &Secret) -> ledge_win::Result<()> {
    credentials::write(&name("application"), &credential(client, secret.expose()))
}

/// `None` when the secret belongs to another application.
pub fn secret(client: &ClientId) -> Option<Secret> {
    read("application", client).map(Secret::new)
}

pub fn save_tokens(client: &ClientId, tokens: &Tokens) {
    let stored = StoredTokens {
        access: tokens.access.expose().to_owned(),
        refresh: tokens.refresh.expose().to_owned(),
        expires_at: now().saturating_add(tokens.expires_in).as_secs(),
    };
    let written = serde_json::to_string(&stored)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            credentials::write(&name("tokens"), &credential(client, &text))
                .map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        eprintln!("ledge: Discord will ask for the permission again: {error}");
    }
}

pub fn tokens(client: &ClientId) -> Option<KnownTokens> {
    let stored: StoredTokens = serde_json::from_str(&read("tokens", client)?).ok()?;
    Some(KnownTokens {
        access: Secret::new(stored.access),
        refresh: Secret::new(stored.refresh),
        is_expired: is_expired(stored.expires_at, now()),
    })
}

pub fn forget_tokens() -> ledge_win::Result<()> {
    credentials::delete(&name("tokens"))
}

fn is_expired(expires_at: u64, now: Duration) -> bool {
    now + MARGIN >= Duration::from_secs(expires_at)
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn read(purpose: &str, client: &ClientId) -> Option<String> {
    let stored = credentials::read(&name(purpose)).ok()??;
    (stored.user == client.as_str()).then_some(stored.secret)
}

fn name(purpose: &str) -> CredentialName {
    CredentialName(format!("discord/{purpose}"))
}

fn credential(client: &ClientId, secret: &str) -> Credential {
    Credential {
        user: client.as_str().to_owned(),
        secret: secret.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_expires_a_little_early() {
        let now = Duration::from_secs(10_000);
        assert!(is_expired(10_000, now));
        assert!(is_expired(10_000 + MARGIN.as_secs(), now));
        assert!(!is_expired(10_001 + MARGIN.as_secs(), now));
    }
}
