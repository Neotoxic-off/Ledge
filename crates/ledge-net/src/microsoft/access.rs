//! The tokens of one mailbox, renewed before they expire.

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use super::{OAuth, Tokens};
use crate::{Result, Secret};

/// A token about to expire is replaced before it is used.
const MARGIN: Duration = Duration::from_mins(5);

/// Receives the refresh token that was kept, then the one that replaces it.
pub type Keep = Box<dyn Fn(&Secret, &Secret) + Send + Sync>;

/// Gives access tokens, which stay in memory.
pub struct Access {
    oauth: OAuth,
    keep: Keep,
    state: Mutex<State>,
}

struct State {
    refresh: Secret,
    /// `None` until the first request, and after the mail server refused it.
    current: Option<Current>,
}

struct Current {
    token: Secret,
    renew_at: Instant,
}

impl Access {
    #[must_use]
    pub fn new(oauth: OAuth, refresh: Secret, keep: Keep) -> Self {
        let current = None;
        Self {
            oauth,
            keep,
            state: Mutex::new(State { refresh, current }),
        }
    }

    /// Other connections wait here while one renews the token, and then use it too.
    pub(crate) fn token(&self) -> Result<Secret> {
        let mut state = self.lock();
        if let Some(current) = &state.current
            && Instant::now() < current.renew_at
        {
            return Ok(current.token.clone());
        }
        let Tokens {
            access,
            refresh,
            expires_in,
        } = self.oauth.refresh(&state.refresh)?;
        if let Some(refresh) = refresh {
            (self.keep)(&state.refresh, &refresh);
            state.refresh = refresh;
        }
        state.current = Some(Current {
            token: access.clone(),
            renew_at: Instant::now() + expires_in.saturating_sub(MARGIN),
        });
        Ok(access)
    }

    pub(crate) fn forget_token(&self) {
        self.lock().current = None;
    }

    pub(crate) fn refresh_token(&self) -> Secret {
        self.lock().refresh.clone()
    }

    /// A thread that panicked cannot leave half of a token.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
