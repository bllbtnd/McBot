use super::{player_list, status_embed};
use serde_json::{Value, json};

fn card(data: Value) -> Value {
    let status = serde_json::from_value(data).unwrap();
    serde_json::to_value(status_embed(Some(&status))).unwrap()
}

#[test]
fn displays_online_players_and_latency() {
    let embed = card(json!({
        "online": true,
        "latencyMs": 12,
        "players": ["Alex", "Sam_1"],
    }));
    assert_eq!(embed["title"], "🟢 Minecraft · Online");
    let fields = &embed["fields"];
    assert_eq!(fields[0]["value"], "2");
    assert_eq!(fields[1]["value"], "12 ms");
    assert_eq!(fields[2]["value"], "`Alex`, `Sam_1`");
    assert!(embed["timestamp"].is_string());
}

#[test]
fn missing_latency_is_distinct_from_zero() {
    let embed = card(json!({"online": true, "players": []}));
    let fields = &embed["fields"];
    assert_eq!(fields[0]["value"], "0");
    assert_eq!(fields[1]["value"], "—");
    assert!(fields[2]["value"].as_str().unwrap().contains("Nobody"));
    let embed = card(json!({"online": true, "players": [], "latencyMs": 0}));
    assert_eq!(embed["fields"][1]["value"], "0 ms");
}

#[test]
fn distinguishes_offline_from_failed_checks_and_hides_stale_data() {
    let offline = card(json!({"online": false, "players": ["Alex"]}));
    let failed = serde_json::to_value(status_embed(None)).unwrap();
    assert_eq!(offline["title"], "🔴 Minecraft · Offline");
    assert_eq!(failed["title"], "🟠 Minecraft · Status unavailable");
    assert!(!offline.to_string().contains("Alex"));
}

#[test]
fn large_rosters_fit_in_one_field() {
    let roster = player_list(&vec!["Steve".into(); 200]);
    assert!(roster.len() <= 1024);
    assert!(roster.ends_with("more"));
    assert_eq!(roster.matches("Steve").count(), 110);
    assert!(roster.contains("90 more"));
}

#[test]
fn refresh_button_is_disabled_while_checking() {
    for busy in [false, true] {
        let row = serde_json::to_value(super::buttons(false, busy)).unwrap();
        let button = &row[0]["components"][0];
        assert_eq!(button["custom_id"], "status:refresh");
        assert_eq!(button["disabled"], busy);
    }
}

#[test]
fn start_is_only_on_offline_cards_and_disabled_during_requests() {
    assert_eq!(super::start().name, "start");
    let row = serde_json::to_value(super::buttons(false, false)).unwrap();
    assert_eq!(row[0]["components"].as_array().unwrap().len(), 1);
    for busy in [true, false] {
        let row = serde_json::to_value(super::buttons(true, busy)).unwrap();
        let start = &row[0]["components"][1];
        assert_eq!(start["label"], "Start server");
        assert_eq!(start["custom_id"], "status:start");
        assert_eq!(start["disabled"], busy);
    }
}

// Capture every request, including an unexpected POST after a failed check.
async fn exercise(
    online_body: &'static str,
    request_start: bool,
    post_status: &'static str,
) -> (super::Card, Vec<String>) {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let app = super::TriggerApp::new(format!("http://{addr}"), "test".into());
    let server = std::thread::spawn(move || {
        let mut requests = vec![];
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let Some(line) = lines.next() else { break };
            let line = line.unwrap();
            for header in lines {
                if header.unwrap().is_empty() {
                    break;
                }
            }
            let (code, body) = if line.starts_with("GET ") {
                ("200 OK", online_body)
            } else {
                (post_status, "{}")
            };
            requests.push(line);
            write!(stream,"HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
        requests
    });
    let card = super::load_card(&app, request_start).await;
    // An empty connection ends the recorder.
    drop(std::net::TcpStream::connect(addr).unwrap());
    (card, server.join().unwrap())
}

const OFFLINE: &str = r#"{"online":false,"players":[]}"#;

#[tokio::test]
async fn offline_refresh_offers_start_without_posting() {
    let (card, requests) = exercise(OFFLINE, false, "202 Accepted").await;
    assert!(card.can_start);
    assert_eq!(requests, ["GET /api/status HTTP/1.1"]);
}

#[tokio::test]
async fn stale_card_and_invalid_status_never_start() {
    for body in [r#"{"online":true,"players":["Alex"]}"#, "{}"] {
        let (card, requests) = exercise(body, true, "202 Accepted").await;
        assert!(!card.can_start);
        assert_eq!(requests, ["GET /api/status HTTP/1.1"]);
    }
}

#[tokio::test]
async fn start_checks_offline_then_posts_once_and_handles_each_outcome() {
    for (code, title) in [
        ("202 Accepted", "Start queued"),
        ("409 Conflict", "Start skipped"),
        ("401 Unauthorized", "Start request rejected"),
    ] {
        let (card, requests) = exercise(OFFLINE, true, code).await;
        assert_eq!(
            requests,
            ["GET /api/status HTTP/1.1", "POST /api/redeploy HTTP/1.1"]
        );
        assert!(!card.can_start);
        assert!(
            serde_json::to_value(card.embed).unwrap()["title"]
                .as_str()
                .unwrap()
                .contains(title)
        );
    }
}
