//! A loopback HTTP server for tests: gives prepared answers and records the requests.

use std::{
    error::Error,
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
};

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn Error>>;

pub(crate) struct FakeHttp {
    pub(crate) base_url: String,
    thread: JoinHandle<io::Result<Vec<String>>>,
}

impl FakeHttp {
    pub(crate) fn start(answers: Vec<String>) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base_url = format!("http://{}", listener.local_addr()?);
        let thread = thread::spawn(move || {
            answers
                .iter()
                .map(|answer| serve_one(&listener, answer))
                .collect()
        });
        Ok(Self { base_url, thread })
    }

    /// The requests received, once every prepared answer was used.
    pub(crate) fn requests(self) -> TestResult<Vec<String>> {
        let requests = self
            .thread
            .join()
            .map_err(|_| "the fake server panicked")??;
        Ok(requests)
    }
}

/// An HTTP answer. Each line of `headers` ends with CRLF.
pub(crate) fn answer(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn serve_one(listener: &TcpListener, answer: &str) -> io::Result<String> {
    let (mut stream, _) = listener.accept()?;
    let request = read_request(&mut BufReader::new(&stream))?;
    if let Err(error) = stream.write_all(answer.as_bytes()) {
        // Expected from a client that reached its size cap.
        eprintln!("the client stopped reading: {error}");
    }
    Ok(request)
}

fn read_request(reader: &mut impl BufRead) -> io::Result<String> {
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") && reader.read_line(&mut request)? > 0 {}
    let body_length = request
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or(0);
    reader.take(body_length).read_to_string(&mut request)?;
    Ok(request)
}
