//! Checks and downloads against fake GitHub hosts.

use std::{fs, ops::ControlFlow, path::PathBuf, time::Duration};

use serde_json::{Value, json};
use ureq::http::StatusCode;

use super::{Progress, Release, Repository, UpdateClient, UpdateStatus, Version};
use crate::{
    Bytes, Error, Retry, Secret, SecureUrl, UnixTime,
    test_folder::TestFolder,
    test_http::{FakeHttp, TestResult, answer},
};

const PROGRAM: &str = "abc";
const DIGEST: &str = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
use super::download::DOWNLOADED_NAME;

const PROGRAM_NAME: &str = "ledge-x86_64-pc-windows-msvc.exe";
const TOKEN: &str = "github_pat_secret";

fn asset() -> Value {
    json!({ "id": 9, "name": PROGRAM_NAME, "size": PROGRAM.len(), "digest": DIGEST })
}

fn release(tag: &str, assets: &Value) -> Value {
    json!({
        "tag_name": tag,
        "name": "New\u{202E} things",
        "body": "One\r\nTwo\u{7}",
        "assets": assets,
    })
}

fn ok(content: &Value) -> String {
    answer("200 OK", "", &content.to_string())
}

fn client(server: &FakeHttp) -> TestResult<UpdateClient> {
    Ok(UpdateClient::new(
        SecureUrl::parse(&server.base_url)?,
        Repository::new("owner", "name")?,
        Version::parse("1.2.3")?,
    ))
}

fn check(response: String) -> TestResult<crate::Result<UpdateStatus>> {
    let server = FakeHttp::start(vec![response])?;
    Ok(client(&server)?.check())
}

fn available(client: &mut UpdateClient) -> TestResult<Release> {
    match client.check()? {
        UpdateStatus::Available(release) => Ok(release),
        UpdateStatus::UpToDate => Err("no update was found".into()),
    }
}

/// Finds a release with `asset`, then downloads it from an API that gives `file`.
fn download(name: &str, asset: &Value, file: Vec<String>) -> TestResult<crate::Result<PathBuf>> {
    let mut answers = vec![ok(&release("v2.0.0", &json!([asset])))];
    answers.extend(file);
    let server = FakeHttp::start(answers)?;
    let mut client = client(&server)?;
    let release = available(&mut client)?;
    let folder = TestFolder::new(name)?;
    let result = client.download(&release, folder.path(), |_| ControlFlow::Continue(()));
    if result.is_err() {
        assert_eq!(folder.file_names()?, Vec::<String>::new());
    }
    Ok(result)
}

#[test]
fn check_offers_only_a_newer_version() -> TestResult {
    for (tag, is_newer) in [
        ("v1.2.4", true),
        ("1.10.0", true),
        ("v1.2.3", false),
        ("v1.2.2", false),
        ("v2.0.0-beta.1", false),
    ] {
        let status = check(ok(&release(tag, &json!([]))))??;
        assert_eq!(status != UpdateStatus::UpToDate, is_newer, "{tag}");
    }
    Ok(())
}

#[test]
fn check_ignores_drafts_and_pre_releases() -> TestResult {
    for mark in ["draft", "prerelease"] {
        let mut content = release("v2.0.0", &json!([]));
        content[mark] = json!(true);
        assert_eq!(check(ok(&content))??, UpdateStatus::UpToDate);
    }
    Ok(())
}

#[test]
fn check_gives_clean_release_notes_and_sends_no_personal_data() -> TestResult {
    let server = FakeHttp::start(vec![ok(&release("v2.0.0", &json!([])))])?;
    let release = available(&mut client(&server)?)?;
    assert_eq!(release.title.as_str(), "New things");
    assert_eq!(release.notes.as_str(), "One\nTwo");
    let request = server.requests()?[0].to_lowercase();
    assert!(request.starts_with("get /repos/owner/name/releases/latest "));
    assert!(request.contains("user-agent: ledge-updater\r\n"));
    assert!(!request.contains("authorization"));
    Ok(())
}

#[test]
fn an_unchanged_answer_gives_the_previous_status() -> TestResult {
    let content = release("v2.0.0", &json!([])).to_string();
    let server = FakeHttp::start(vec![
        answer("200 OK", "ETag: \"tag-1\"\r\n", &content),
        answer("304 Not Modified", "", ""),
    ])?;
    let mut client = client(&server)?;
    let first = client.check()?;
    assert_eq!(client.check()?, first);
    let requests = server.requests()?;
    assert!(
        requests[1]
            .to_lowercase()
            .contains("if-none-match: \"tag-1\"\r\n")
    );
    Ok(())
}

#[test]
fn rate_limits_say_when_to_try_again() -> TestResult {
    let no_quota = "X-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: 1800000000\r\n";
    for (status, headers, expected) in [
        (
            "403 Forbidden",
            no_quota,
            Retry::At(UnixTime(1_800_000_000)),
        ),
        (
            "403 Forbidden",
            "Retry-After: 60\r\n",
            Retry::After(Duration::from_mins(1)),
        ),
        ("429 Too Many Requests", "", Retry::Unknown),
    ] {
        let result = check(answer(status, headers, "{}"))?;
        assert!(matches!(result, Err(Error::RateLimited(retry)) if retry == expected));
    }
    let forbidden = check(answer("403 Forbidden", "", "{}"))?;
    assert!(matches!(
        forbidden,
        Err(Error::Status(StatusCode::FORBIDDEN))
    ));
    Ok(())
}

#[test]
fn refused_access_has_its_own_errors_without_the_token() -> TestResult {
    let server = FakeHttp::start(vec![
        answer("401 Unauthorized", "", "{}"),
        answer("404 Not Found", "", "{}"),
    ])?;
    let mut client = client(&server)?.with_token(Secret::new(TOKEN));
    let refused = client.check();
    let missing = client.check();
    assert!(matches!(refused, Err(Error::LoginRefused(_))));
    assert!(matches!(missing, Err(Error::RepositoryAccessNeeded)));
    let server_gone = client.check();
    assert!(server_gone.is_err());
    for result in [refused, missing, server_gone] {
        let error = result.err().ok_or("no error")?;
        let shown = format!("{error:?} {error}");
        assert!(!shown.contains(TOKEN), "{shown}");
    }
    Ok(())
}

#[test]
fn check_refuses_large_and_malformed_answers() -> TestResult {
    let too_large = answer("200 OK", "", &" ".repeat(1024 * 1024 + 1));
    assert!(matches!(check(too_large)?, Err(Error::TooLarge(_))));
    for malformed in [json!([]), release("nightly", &json!([]))] {
        assert!(matches!(check(ok(&malformed))?, Err(Error::Protocol(_))));
    }
    Ok(())
}

#[test]
fn download_saves_the_verified_program_and_reports_progress() -> TestResult {
    let server = FakeHttp::start(vec![
        ok(&release("v2.0.0", &json!([asset()]))),
        answer("200 OK", "", PROGRAM),
    ])?;
    let mut client = client(&server)?;
    let release = available(&mut client)?;
    let folder = TestFolder::new("update-saved")?;
    let mut last = None;
    let program = client.download(&release, folder.path(), |progress| {
        last = Some(progress);
        ControlFlow::Continue(())
    })?;
    assert_eq!(program, folder.path().join(DOWNLOADED_NAME));
    assert_eq!(fs::read_to_string(program)?, PROGRAM);
    assert_eq!(folder.file_names()?, [DOWNLOADED_NAME]);
    let size = Bytes(PROGRAM.len() as u64);
    let (received, total) = (size, size);
    assert_eq!(last, Some(Progress { received, total }));
    Ok(())
}

#[test]
fn the_token_reaches_the_api_and_never_the_file_host() -> TestResult {
    let files = FakeHttp::start(vec![answer("200 OK", "", PROGRAM)])?;
    let location = format!("Location: {}/file\r\n", files.base_url);
    let api = FakeHttp::start(vec![
        ok(&release("v2.0.0", &json!([asset()]))),
        answer("302 Found", &location, ""),
    ])?;
    let mut client = client(&api)?.with_token(Secret::new(TOKEN));
    client.is_trusted_redirect = |_| true;
    let release = available(&mut client)?;
    let folder = TestFolder::new("update-token")?;
    client.download(&release, folder.path(), |_| ControlFlow::Continue(()))?;
    let api_requests = api.requests()?;
    let bearer = format!("bearer {TOKEN}\r\n");
    for request in &api_requests {
        assert!(request.to_lowercase().contains(&bearer), "{request}");
    }
    assert!(api_requests[1].starts_with("GET /repos/owner/name/releases/assets/9 "));
    assert!(api_requests[1].contains("application/octet-stream\r\n"));
    let file_request = files.requests()?[0].to_lowercase();
    assert!(!file_request.contains(TOKEN));
    assert!(!file_request.contains("authorization"));
    Ok(())
}

#[test]
fn download_refuses_a_redirect_to_a_foreign_host() -> TestResult {
    for location in [
        "https://example.com/file",
        "http://github.com/file",
        "/file",
    ] {
        let redirect = answer("302 Found", &format!("Location: {location}\r\n"), "");
        let result = download("update-foreign", &asset(), vec![redirect])?;
        assert!(matches!(result, Err(Error::Protocol(_))), "{location}");
    }
    Ok(())
}

#[test]
fn download_refuses_an_asset_that_cannot_be_verified() -> TestResult {
    let mut other_name = asset();
    other_name["name"] = json!("ledge.zip");
    let mut no_digest = asset();
    no_digest["digest"] = Value::Null;
    for asset in [other_name, no_digest] {
        let result = download("update-unverifiable", &asset, Vec::new())?;
        assert!(matches!(result, Err(Error::NotInstallable(_))));
    }
    let mut huge = asset();
    huge["size"] = json!(u64::MAX);
    let result = download("update-huge", &huge, Vec::new())?;
    assert!(matches!(result, Err(Error::TooLarge(_))));
    Ok(())
}

#[test]
fn download_refuses_damaged_files() -> TestResult {
    for content in ["abd", "abcd", "ab"] {
        let file = answer("200 OK", "", content);
        let result = download("update-damaged", &asset(), vec![file])?;
        assert!(matches!(result, Err(Error::Corrupted(_))), "{content}");
    }
    let truncated = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab".to_owned();
    let result = download("update-truncated", &asset(), vec![truncated])?;
    assert!(matches!(result, Err(Error::Io(_))));
    Ok(())
}

#[test]
fn a_cancelled_download_leaves_no_file() -> TestResult {
    let server = FakeHttp::start(vec![
        ok(&release("v2.0.0", &json!([asset()]))),
        answer("200 OK", "", PROGRAM),
    ])?;
    let mut client = client(&server)?;
    let release = available(&mut client)?;
    let folder = TestFolder::new("update-cancelled")?;
    let result = client.download(&release, folder.path(), |_| ControlFlow::Break(()));
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(folder.file_names()?, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_file_of_the_repository_is_read_as_it_is() -> TestResult {
    let server = FakeHttp::start(vec![answer("200 OK", "", "[1]")])?;
    assert_eq!(client(&server)?.read_file("gallery/styles.json")?, b"[1]");
    let closed = FakeHttp::start(vec![answer("404 Not Found", "", "{}")])?;
    let refused = client(&closed)?.read_file("gallery/styles.json");
    assert!(matches!(refused, Err(Error::RepositoryAccessNeeded)));
    Ok(())
}
