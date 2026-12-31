//! The Transmission RPC.

use serde::Deserialize;
use serde_json::{Value, json};
use ureq::{
    Agent, Body,
    http::{Response, StatusCode},
};

use super::{MAX_TRANSFERS, hash_of, parse_answer};
use crate::{
    Bytes, BytesPerSecond, Error, Login, LoopbackUrl, Order, PlainText, Result, Transfer,
    TransferId, TransferState, base64, http,
};

/// Transmission answers 409 with a new value whenever the one it gets is missing or old.
const SESSION_HEADER: &str = "X-Transmission-Session-Id";
const SUCCESS: &str = "success";
// Values of the `status` field.
const STATUS_STOPPED: i64 = 0;
const STATUS_DOWNLOADING: i64 = 4;

const FIELDS: [&str; 7] = [
    "hashString",
    "name",
    "sizeWhenDone",
    "leftUntilDone",
    "rateDownload",
    "status",
    "error",
];

pub struct Transmission {
    agent: Agent,
    service: LoopbackUrl,
    login: Option<Login>,
    session_id: Option<String>,
}

#[derive(Deserialize)]
struct Answer {
    result: String,
    #[serde(default)]
    arguments: Arguments,
}

#[derive(Default, Deserialize)]
struct Arguments {
    #[serde(default)]
    torrents: Vec<Torrent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Torrent {
    hash_string: String,
    name: PlainText,
    #[serde(default)]
    size_when_done: i64,
    #[serde(default)]
    left_until_done: i64,
    #[serde(default)]
    rate_download: i64,
    #[serde(default)]
    status: i64,
    /// Zero when there is none.
    #[serde(default)]
    error: i64,
}

impl Transmission {
    #[must_use]
    pub fn new(service: LoopbackUrl, login: Option<Login>) -> Self {
        Self {
            agent: http::loopback_agent(),
            service,
            login,
            session_id: None,
        }
    }

    /// Every torrent, finished ones included.
    ///
    /// # Errors
    /// When the request or the sign-in fails, or the answer is malformed.
    pub fn transfers(&mut self) -> Result<Vec<Transfer>> {
        let query = json!({ "method": "torrent-get", "arguments": { "fields": FIELDS } });
        let torrents = self.call(&query)?.arguments.torrents.into_iter();
        Ok(torrents
            .take(MAX_TRANSFERS)
            .map(Torrent::into_transfer)
            .collect())
    }

    /// Cancelling removes the torrent and keeps its files.
    ///
    /// # Errors
    /// When the request or the sign-in fails, or Transmission refuses.
    pub fn order(&mut self, id: &TransferId, order: Order) -> Result<()> {
        let ids = [hash_of(id)?];
        let query = match order {
            Order::Pause => json!({ "method": "torrent-stop", "arguments": { "ids": ids } }),
            Order::Resume => json!({ "method": "torrent-start", "arguments": { "ids": ids } }),
            Order::Cancel => json!({
                "method": "torrent-remove",
                "arguments": { "ids": ids, "delete-local-data": false },
            }),
        };
        self.call(&query)?;
        Ok(())
    }

    fn call(&mut self, query: &Value) -> Result<Answer> {
        let mut response = self.request(query)?;
        if response.status() == StatusCode::CONFLICT {
            self.session_id = http::header(&response, SESSION_HEADER).map(str::to_owned);
            response = self.request(query)?;
        }
        if response.status() == StatusCode::UNAUTHORIZED {
            let reason = "Transmission refused the user name or password";
            return Err(Error::LoginRefused(PlainText::line(reason)));
        }
        let answer: Answer = parse_answer(response)?;
        if answer.result == SUCCESS {
            Ok(answer)
        } else {
            Err(Error::Refused(PlainText::line(&answer.result)))
        }
    }

    fn request(&self, query: &Value) -> Result<Response<Body>> {
        let mut request = self.agent.post(self.service.join("/transmission/rpc"));
        if let Some(session_id) = &self.session_id {
            request = request.header(SESSION_HEADER, session_id);
        }
        if let Some(login) = &self.login {
            request = request.header("Authorization", basic_authorization(login));
        }
        Ok(request
            .content_type("application/json")
            .send(query.to_string())?)
    }
}

impl Torrent {
    fn into_transfer(self) -> Transfer {
        let size = Bytes::from_signed(self.size_when_done);
        Transfer {
            id: TransferId::new(&self.hash_string),
            received: size.saturating_sub(Bytes::from_signed(self.left_until_done)),
            total: size.known(),
            speed: BytesPerSecond::from_signed(self.rate_download),
            state: self.state(),
            name: self.name,
        }
    }

    fn state(&self) -> TransferState {
        if self.error != 0 {
            return TransferState::Failed;
        }
        if self.size_when_done > 0 && self.left_until_done <= 0 {
            return TransferState::Completed;
        }
        match self.status {
            STATUS_STOPPED => TransferState::Paused,
            STATUS_DOWNLOADING => TransferState::Downloading,
            _ => TransferState::Queued,
        }
    }
}

fn basic_authorization(login: &Login) -> String {
    let pair = format!("{}:{}", login.user.as_str(), login.password.expose());
    format!("Basic {}", base64::encode(pair.as_bytes()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::Transmission;
    use crate::{
        Bytes, BytesPerSecond, Error, Login, LoopbackUrl, Order, Secret, TransferId, TransferState,
        UserName,
        test_http::{FakeHttp, TestResult, answer},
    };

    const LIST: &str = r#"{"result":"success","arguments":{"torrents":[
        {"hashString":"ab","name":"A","sizeWhenDone":10,"leftUntilDone":4,"rateDownload":3,"status":4,"error":0},
        {"hashString":"cd","name":"B","sizeWhenDone":10,"leftUntilDone":0,"rateDownload":0,"status":6,"error":0}]}}"#;

    fn client(server: &FakeHttp) -> TestResult<Transmission> {
        let login = Login {
            user: UserName::new("me"),
            password: Secret::new("p&w"),
        };
        let service = LoopbackUrl::parse(&server.base_url)?;
        Ok(Transmission::new(service, Some(login)))
    }

    #[test]
    fn transfers_repeats_the_request_with_the_session_id() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("409 Conflict", "X-Transmission-Session-Id: s1\r\n", ""),
            answer("200 OK", "", LIST),
        ])?;
        let transfers = client(&server)?.transfers()?;
        assert_eq!(transfers.len(), 2);
        assert_eq!(transfers[0].received, Bytes(6));
        assert_eq!(transfers[0].speed, BytesPerSecond(3));
        assert_eq!(transfers[0].state, TransferState::Downloading);
        assert_eq!(transfers[1].state, TransferState::Completed);
        let requests = server.requests()?;
        let repeated = requests[1].to_lowercase();
        assert!(repeated.contains("x-transmission-session-id: s1\r\n"));
        assert!(requests[1].contains("Basic bWU6cCZ3\r\n"));
        Ok(())
    }

    #[test]
    fn order_names_one_torrent_and_keeps_its_files() -> TestResult {
        let orders = [
            (Order::Pause, "torrent-stop"),
            (Order::Resume, "torrent-start"),
            (Order::Cancel, "torrent-remove"),
        ];
        for (order, method) in orders {
            let done = answer("200 OK", "", r#"{"result":"success","arguments":{}}"#);
            let server = FakeHttp::start(vec![done])?;
            client(&server)?.order(&TransferId::new("ab"), order)?;
            let requests = server.requests()?;
            let (_, body) = requests[0].split_once("\r\n\r\n").ok_or("no body")?;
            let query: Value = serde_json::from_str(body)?;
            assert_eq!(query["method"], method);
            assert_eq!(query["arguments"]["ids"], json!(["ab"]));
            let expected = (order == Order::Cancel).then_some(Value::Bool(false));
            assert_eq!(
                query["arguments"].get("delete-local-data"),
                expected.as_ref()
            );
        }
        Ok(())
    }

    #[test]
    fn order_refuses_what_is_not_a_hash_and_reports_a_refusal() -> TestResult {
        let refusal = answer("200 OK", "", r#"{"result":"broken"}"#);
        let server = FakeHttp::start(vec![refusal])?;
        let mut client = client(&server)?;
        let word = client.order(&TransferId::new("recently-active"), Order::Cancel);
        assert!(matches!(word, Err(Error::InvalidInput(_))));
        let refused = client.order(&TransferId::new("ab"), Order::Pause);
        assert!(matches!(refused, Err(Error::Refused(_))));
        Ok(())
    }

    #[test]
    fn transfers_reports_refusals() -> TestResult {
        let server = FakeHttp::start(vec![
            answer("401 Unauthorized", "", ""),
            answer("200 OK", "", r#"{"result":"broken"}"#),
        ])?;
        let mut client = client(&server)?;
        assert!(matches!(client.transfers(), Err(Error::LoginRefused(_))));
        assert!(matches!(client.transfers(), Err(Error::Refused(_))));
        Ok(())
    }
}
