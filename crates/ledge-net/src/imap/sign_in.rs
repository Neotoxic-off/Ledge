//! How a mailbox proves who asks: a password, or an access token from Microsoft.

use std::sync::Arc;

use super::{
    client::Client,
    session::{Session, Transport, Until},
};
use crate::{
    Error, Login, Result, Secret, UserName, base64,
    microsoft::{Access, Failure},
};

const MAX_CREDENTIAL_BYTES: usize = 1_024;
const MAX_TOKEN_BYTES: usize = 16 * 1024;
const PRINTABLE_ASCII: std::ops::RangeInclusive<u8> = b' '..=b'~';

#[derive(Clone)]
pub enum SignIn {
    /// Holds an app password, not the password of the account.
    Password(Login),
    /// Connections of one mailbox share the access, so that they use the same tokens.
    Microsoft(UserName, Arc<Access>),
}

impl SignIn {
    /// What to keep to sign in later: the password, or the latest refresh token.
    #[must_use]
    pub fn secret(&self) -> Secret {
        match self {
            Self::Password(login) => login.password.clone(),
            Self::Microsoft(_, access) => access.refresh_token(),
        }
    }

    /// `connect` gives a stream whose server was verified.
    pub(super) fn open<S: Transport>(
        &self,
        connect: impl FnOnce() -> Result<S>,
    ) -> Result<Client<S>> {
        match self {
            Self::Password(login) => Client::open(connect()?, |session| log_in(session, login)),
            Self::Microsoft(user, access) => {
                let token = access.token()?;
                let opened =
                    Client::open(connect()?, |session| authenticate(session, user, &token));
                if matches!(opened, Err(Error::Microsoft(Failure::MailboxRefused))) {
                    // The next attempt asks for a new one, which tells whether the access has ended.
                    access.forget_token();
                }
                opened
            }
        }
    }
}

fn log_in<S: Transport>(session: &mut Session<S>, login: &Login) -> Result<()> {
    let user = quote(login.user.as_str())?;
    let password = quote(login.password.expose())?;
    session
        .command(&format!("LOGIN {user} {password}"))
        .map_err(|error| match error {
            Error::Refused(reason) => Error::LoginRefused(reason),
            error => error,
        })
}

fn authenticate<S: Transport>(
    session: &mut Session<S>,
    user: &UserName,
    token: &Secret,
) -> Result<()> {
    let proof = xoauth2(user, token)?;
    exchange(session, &proof).map_err(|error| match error {
        Error::Refused(_) => Failure::MailboxRefused.into(),
        error => error,
    })
}

fn exchange<S: Transport>(session: &mut Session<S>, proof: &str) -> Result<()> {
    let tag = session.send(&format!("AUTHENTICATE XOAUTH2 {proof}"))?;
    if session.finish(&tag, Until::Ready, |_| {})? == Until::Ready {
        // The server explained its refusal, and says NO only after an empty answer.
        session.write_line("")?;
        session.finish(&tag, Until::Completed, |_| {})?;
    }
    Ok(())
}

/// The only answer of the XOAUTH2 mechanism, whose fields end with the byte 1.
fn xoauth2(user: &UserName, token: &Secret) -> Result<String> {
    check(user.as_str(), MAX_CREDENTIAL_BYTES)?;
    check(token.expose(), MAX_TOKEN_BYTES)?;
    let fields = format!(
        "user={}\x01auth=Bearer {}\x01\x01",
        user.as_str(),
        token.expose()
    );
    Ok(base64::encode(fields.as_bytes()))
}

fn quote(credential: &str) -> Result<String> {
    check(credential, MAX_CREDENTIAL_BYTES)?;
    let escaped = credential.replace('\\', "\\\\").replace('"', "\\\"");
    Ok(format!("\"{escaped}\""))
}

/// Refuses line breaks, which would let a password hold another command.
fn check(credential: &str, max_bytes: usize) -> Result<()> {
    if credential.is_empty() || credential.len() > max_bytes {
        return Err(Error::InvalidInput(
            "the user name or password is empty or too long",
        ));
    }
    if !credential
        .bytes()
        .all(|byte| PRINTABLE_ASCII.contains(&byte))
    {
        return Err(Error::InvalidInput(
            "the user name or password has characters that IMAP does not accept",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::xoauth2;
    use crate::{Secret, UserName, test_http::TestResult};

    /// The example of the Microsoft documentation.
    #[test]
    fn xoauth2_matches_the_documented_example() -> TestResult {
        let user = UserName::new("test@contoso.onmicrosoft.com");
        let token = Secret::new("EwBAAl3BAAUFFpUAo7J3Ve0bjLBWZWCclRC3EoAA");
        let expected = "dXNlcj10ZXN0QGNvbnRvc28ub25taWNyb3NvZnQuY29tAWF1dGg9QmVhcmVy\
                        IEV3QkFBbDNCQUFVRkZwVUFvN0ozVmUwYmpMQldaV0NjbFJDM0VvQUEBAQ==";
        assert_eq!(xoauth2(&user, &token)?, expected);
        Ok(())
    }

    #[test]
    fn xoauth2_refuses_what_could_add_a_field() {
        let token = Secret::new("token");
        for user in ["", "a\u{1}auth=x", "a\r\nb"] {
            assert!(xoauth2(&UserName::new(user), &token).is_err(), "{user:?}");
        }
        let user = UserName::new("a@outlook.com");
        assert!(xoauth2(&user, &Secret::new("a\u{1}b")).is_err());
    }
}
