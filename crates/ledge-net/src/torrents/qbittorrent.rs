//! The qBittorrent Web API, version 2.

use serde::Deserialize;
use ureq::{
    Agent, Body, RequestBuilder,
    http::{Response, StatusCode},
};

use super::{MAX_ANSWER, MAX_TRANSFERS, hash_of, parse_answer};
use crate::{
    Bytes, BytesPerSecond, Error, Login, LoopbackUrl, Order, PlainText, Result, Transfer,
    TransferId, TransferState, http,
};

pub struct QBittorrent {
    agent: Agent,
    service: LoopbackUrl,
    login: Option<Login>,
    cookie: Option<String>,
}

#[derive(Deserialize)]
struct Torrent {
    hash: String,
    name: PlainText,
    #[serde(default)]
    size: i64,
    #[serde(default)]
    completed: i64,
    #[serde(default)]
    dlspeed: i64,
    #[serde(default)]
    state: String,
}

impl QBittorrent {
    /// `login` is not needed when qBittorrent trusts this computer.
    #[must_use]
    pub fn new(service: LoopbackUrl, login: Option<Login>) -> Self {
        Self {
            agent: http::loopback_agent(),
            service,
            login,
            cookie: None,
        }
    }

    /// Every torrent, finished ones included. Signs in when qBittorrent asks for it.
    ///
    /// # Errors
    /// When the request or the sign-in fails, or the answer is malformed.
    pub fn transfers(&mut self) -> Result<Vec<Transfer>> {
        let torrents: Vec<Torrent> = parse_answer(self.signed_in(Self::request_list)?)?;
        Ok(torrents
            .into_iter()
            .take(MAX_TRANSFERS)
            .map(Torrent::into_transfer)
            .collect())
    }

    /// Cancelling removes the torrent and keeps its files.
    ///
    /// # Errors
    /// When the request or the sign-in fails, or qBittorrent refuses.
    pub fn order(&mut self, id: &TransferId, order: Order) -> Result<()> {
        let hash = hash_of(id)?;
        // Version 5 renamed two of them, and answers 404 to the old names.
        let (action, old_action) = match order {
            Order::Pause => ("stop", "pause"),
            Order::Resume => ("start", "resume"),
            Order::Cancel => ("delete", "delete"),
        };
        let mut response = self.signed_in(|client| client.request_action(action, hash))?;
        if response.status() == StatusCode::NOT_FOUND && action != old_action {
            response = self.request_action(old_action, hash)?;
        }
        http::read_success(response, MAX_ANSWER)?;
        Ok(())
    }

    /// Sends a request, and sends it again after a sign-in when qBittorrent asks for one.
    fn signed_in(
        &mut self,
        request: impl Fn(&Self) -> Result<Response<Body>>,
    ) -> Result<Response<Body>> {
        let response = request(self)?;
        if response.status() != StatusCode::FORBIDDEN {
            return Ok(response);
        }
        self.sign_in()?;
        request(self)
    }

    fn request_list(&self) -> Result<Response<Body>> {
        let address = self.service.join("/api/v2/torrents/info");
        Ok(self.with_session(self.agent.get(address)).call()?)
    }

    fn request_action(&self, action: &str, hash: &str) -> Result<Response<Body>> {
        let address = self.service.join(&format!("/api/v2/torrents/{action}"));
        let mut form = vec![("hashes", hash)];
        if action == "delete" {
            form.push(("deleteFiles", "false"));
        }
        Ok(self
            .with_session(self.agent.post(address))
            .send_form(form)?)
    }

    fn with_session<Kind>(&self, request: RequestBuilder<Kind>) -> RequestBuilder<Kind> {
        let request = request.header("Referer", self.service.as_str());
        match &self.cookie {
            Some(cookie) => request.header("Cookie", cookie),
            None => request,
        }
    }

    fn sign_in(&mut self) -> Result<()> {
        let Some(login) = &self.login else {
            return Err(refused("qBittorrent needs a user name and password"));
        };
        let response = self
            .agent
            .post(self.service.join("/api/v2/auth/login"))
            .header("Referer", self.service.as_str())
            .send_form([
                ("username", login.user.as_str()),
                ("password", login.password.expose()),
            ])?;
        self.cookie = session_cookie(&response);
        // A wrong password still answers 200, but without a cookie.
        if response.status().is_success() && self.cookie.is_some() {
            Ok(())
        } else {
            Err(refused("qBittorrent refused the user name or password"))
        }
    }
}

impl Torrent {
    fn into_transfer(self) -> Transfer {
        Transfer {
            id: TransferId::new(&self.hash),
            name: self.name,
            received: Bytes::from_signed(self.completed),
            total: Bytes::from_signed(self.size).known(),
            speed: BytesPerSecond::from_signed(self.dlspeed),
            state: parse_state(&self.state),
        }
    }
}

fn refused(reason: &str) -> Error {
    Error::LoginRefused(PlainText::line(reason))
}

/// The `name=value` part of the cookie.
fn session_cookie(response: &Response<Body>) -> Option<String> {
    let cookie = http::header(response, "Set-Cookie")?;
    cookie.split(';').next().map(str::to_owned)
}

fn parse_state(state: &str) -> TransferState {
    match state {
        "downloading" | "forcedDL" | "stalledDL" | "metaDL" | "forcedMetaDL" | "allocating"
        | "checkingDL" => TransferState::Downloading,
        "pausedDL" | "stoppedDL" => TransferState::Paused,
        "error" | "missingFiles" => TransferState::Failed,
        "uploading" | "forcedUP" | "stalledUP" | "queuedUP" | "checkingUP" | "pausedUP"
        | "stoppedUP" => TransferState::Completed,
        _ => TransferState::Queued,
    }
}

#[cfg(test)]
mod tests {
    use super::QBittorrent;
    use crate::{
        Bytes, BytesPerSecond, Error, Login, LoopbackUrl, Order, Secret, TransferId, TransferState,
        UserName,
        test_http::{FakeHttp, TestResult, answer},
    };

    const LIST: &str = r#"[
        {"hash":"ab","name":"Linux\u0007","size":100,"completed":40,"dlspeed":9,"state":"downloading"},
        {"hash":"cd","name":"New","size":-1,"completed":0,"dlspeed":0,"state":"stoppedDL"}]"#;

    fn client(server: &FakeHttp) -> TestResult<QBittorrent> {
        let login = Login {
            user: UserName::new("me"),
            password: Secret::new("p&w"),
        };
        let service = LoopbackUrl::parse(&server.base_url)?;
        Ok(QBittorrent::new(service, Some(login)))
    }

    #[test]
    fn transfers_reads_the_list() -> TestResult {
        let server = FakeHttp::start(vec![answer("200 OK", "", LIST)])?;
        let transfers = client(&server)?.transfers()?;
        assert_eq!(transfers.len(), 2);
        assert_eq!(transfers[0].name.as_str(), "Linux");
        assert_eq!(transfers[0].received, Bytes(40));
        assert_eq!(transfers[0].total, Some(Bytes(100)));
        assert_eq!(transfers[0].speed, BytesPerSecond(9));
        assert_eq!(transfers[1].total, None);
        assert_eq!(transfers[1].state, TransferState::Paused);
        Ok(())
    }

    #[test]
    fn transfers_signs_in_when_asked_and_sends_the_cookie() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("403 Forbidden", "", "Forbidden"),
            answer("200 OK", "Set-Cookie: SID=xyz; HttpOnly\r\n", "Ok."),
            answer("200 OK", "", LIST),
        ])?;
        assert_eq!(client(&server)?.transfers()?.len(), 2);
        let requests = server.requests()?;
        assert!(requests[1].ends_with("username=me&password=p%26w"));
        assert!(requests[2].to_lowercase().contains("cookie: sid=xyz\r\n"));
        Ok(())
    }

    #[test]
    fn order_names_one_torrent_and_keeps_its_files() -> TestResult {
        let orders = [
            (Order::Pause, "stop", "hashes=ab"),
            (Order::Resume, "start", "hashes=ab"),
            (Order::Cancel, "delete", "hashes=ab&deleteFiles=false"),
        ];
        for (order, action, form) in orders {
            let server = FakeHttp::start(vec![answer("200 OK", "", "")])?;
            client(&server)?.order(&TransferId::new("ab"), order)?;
            let requests = server.requests()?;
            let start = format!("POST /api/v2/torrents/{action} ");
            assert!(requests[0].starts_with(&start), "{order:?}");
            assert!(
                requests[0].ends_with(&format!("\r\n\r\n{form}")),
                "{order:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn order_uses_the_old_name_with_an_old_version() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("404 Not Found", "", ""),
            answer("200 OK", "", ""),
        ])?;
        client(&server)?.order(&TransferId::new("ab"), Order::Pause)?;
        assert!(server.requests()?[1].starts_with("POST /api/v2/torrents/pause "));
        Ok(())
    }

    #[test]
    fn order_refuses_what_is_not_a_hash_and_reports_a_refusal() -> TestResult {
        let server = FakeHttp::start(vec![answer("409 Conflict", "", "")])?;
        let mut client = client(&server)?;
        for word in ["all", "", "ab|cd"] {
            let result = client.order(&TransferId::new(word), Order::Cancel);
            assert!(matches!(result, Err(Error::InvalidInput(_))), "{word}");
        }
        let result = client.order(&TransferId::new("ab"), Order::Cancel);
        assert!(matches!(result, Err(Error::Status(_))));
        Ok(())
    }

    #[test]
    fn transfers_reports_a_refused_login() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("403 Forbidden", "", ""),
            answer("200 OK", "", "Fails."),
        ])?;
        let result = client(&server)?.transfers();
        assert!(matches!(result, Err(Error::LoginRefused(_))));
        Ok(())
    }
}
