use super::{ServerCheck, StartResult, StatusAction, check_server};
use crate::trigger_app::TriggerApp;

async fn check_with_mock_trigger_app(
    status_response: &'static str,
    action: StatusAction,
    start_response_status: &'static str,
) -> (ServerCheck, Vec<String>) {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let trigger_app = TriggerApp::new(format!("http://{address}"), "test".into());
    let start_lock = tokio::sync::Mutex::new(());
    let mock_server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let Some(request_line) = lines.next() else {
                break;
            };
            let request_line = request_line.unwrap();
            for header in lines {
                if header.unwrap().is_empty() {
                    break;
                }
            }

            let (response_status, response_body) = if request_line.starts_with("GET ") {
                ("200 OK", status_response)
            } else {
                (start_response_status, "{}")
            };
            requests.push(request_line);
            write!(
                stream,
                "HTTP/1.1 {response_status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_body}",
                response_body.len()
            )
            .unwrap();
        }
        requests
    });

    let result = check_server(&trigger_app, &start_lock, action).await;
    // An empty connection tells the mock server that the test is finished.
    drop(std::net::TcpStream::connect(address).unwrap());

    (result, mock_server.join().unwrap())
}

const OFFLINE_STATUS: &str = r#"{"online":false,"players":[]}"#;

#[tokio::test]
async fn checking_offline_server_does_not_send_a_start_request() {
    let (result, requests) =
        check_with_mock_trigger_app(OFFLINE_STATUS, StatusAction::Check, "202 Accepted").await;

    assert!(matches!(result, ServerCheck::Status(Some(status)) if !status.online));
    assert_eq!(requests, ["GET /api/status HTTP/1.1"]);
}

#[tokio::test]
async fn start_action_never_starts_an_online_or_unknown_server() {
    for status_response in [r#"{"online":true,"players":["Alex"]}"#, "{}"] {
        let (result, requests) =
            check_with_mock_trigger_app(status_response, StatusAction::Start, "202 Accepted").await;

        assert!(matches!(result, ServerCheck::Status(_)));
        assert_eq!(requests, ["GET /api/status HTTP/1.1"]);
    }
}

#[tokio::test]
async fn start_action_checks_status_before_sending_one_start_request() {
    for (response_status, expected_result) in [
        ("202 Accepted", StartResult::Queued),
        ("409 Conflict", StartResult::AlreadyRunning),
        ("401 Unauthorized", StartResult::Rejected),
    ] {
        let (result, requests) =
            check_with_mock_trigger_app(OFFLINE_STATUS, StatusAction::Start, response_status).await;

        assert!(matches!(
            (result, expected_result),
            (ServerCheck::Start(StartResult::Queued), StartResult::Queued)
                | (
                    ServerCheck::Start(StartResult::AlreadyRunning),
                    StartResult::AlreadyRunning
                )
                | (
                    ServerCheck::Start(StartResult::Rejected),
                    StartResult::Rejected
                )
        ));
        assert_eq!(
            requests,
            ["GET /api/status HTTP/1.1", "POST /api/redeploy HTTP/1.1"]
        );
    }
}

#[tokio::test]
async fn start_action_is_skipped_when_another_start_holds_the_lock() {
    let trigger_app = TriggerApp::new("not-used".to_string(), "test".to_string());
    let start_lock = tokio::sync::Mutex::new(());
    let _existing_start = start_lock.lock().await;

    let result = check_server(&trigger_app, &start_lock, StatusAction::Start).await;

    assert!(matches!(
        result,
        ServerCheck::Start(StartResult::AlreadyInProgress)
    ));
}
