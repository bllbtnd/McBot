use super::{
    AnnouncementRequest, ServerStatus, TriggerApp, format_status_message, response_message,
};
use poise::serenity_prelude::StatusCode;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
};

#[test]
fn announcement_request_omits_color_when_none_is_selected() {
    let request = AnnouncementRequest {
        username: "Alex",
        message: "Hello",
        color: None,
    };
    let value = serde_json::to_value(request).unwrap();

    assert_eq!(value["username"], "Alex");
    assert_eq!(value["message"], "Hello");
    assert!(value.get("color").is_none());
}

#[test]
fn formats_online_and_offline_server_status() {
    let online: ServerStatus = serde_json::from_value(serde_json::json!({
        "online": true,
        "latencyMs": 42,
        "players": ["Alex", "Sam"]
    }))
    .unwrap();
    assert_eq!(
        format_status_message(&online),
        "Server is **online** (42ms) - Players (2): Alex, Sam"
    );

    let online_without_details: ServerStatus = serde_json::from_value(serde_json::json!({
        "online": true,
        "latencyMs": null,
        "players": []
    }))
    .unwrap();
    assert_eq!(
        format_status_message(&online_without_details),
        "Server is **online** (n/a) - Players (0): none"
    );

    let offline: ServerStatus = serde_json::from_value(serde_json::json!({
        "online": false,
        "players": []
    }))
    .unwrap();
    assert_eq!(format_status_message(&offline), "Server is **offline**.");
}

#[test]
fn response_message_uses_a_fallback_when_the_api_has_no_message() {
    assert_eq!(
        response_message(&serde_json::json!({})),
        "No message returned by trigger app."
    );
    assert_eq!(
        response_message(&serde_json::json!({"message": "queued"})),
        "queued"
    );
}

#[tokio::test]
async fn status_request_uses_the_status_endpoint_and_bearer_auth() {
    let (base_url, server) = mock_server(
        "200 OK",
        r#"{"online":true,"latencyMs":25,"players":["Alex"]}"#,
    );
    let app = TriggerApp::new(base_url, "test-key".to_string());

    let reply = app.status().await.unwrap();
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        format_status_message(reply.data.as_ref().unwrap()),
        "Server is **online** (25ms) - Players (1): Alex"
    );

    let request = server.join().unwrap();
    assert!(request.starts_with("GET /api/status HTTP/1.1"));
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer test-key")
    );
}

#[tokio::test]
async fn redeploy_request_uses_the_post_endpoint_and_returns_the_api_message() {
    let (base_url, server) = mock_server("202 Accepted", r#"{"message":"queued"}"#);
    let app = TriggerApp::new(base_url, "test-key".to_string());

    let reply = app.redeploy().await.unwrap();
    assert_eq!(reply.status, StatusCode::ACCEPTED);
    assert_eq!(reply.message, "queued");

    let request = server.join().unwrap();
    assert!(request.starts_with("POST /api/redeploy HTTP/1.1"));
}

#[tokio::test]
async fn announcement_request_sends_the_payload_and_parses_the_response() {
    let (base_url, server) = mock_server("200 OK", r#"{"message":"sent","ok":true}"#);
    let app = TriggerApp::new(base_url, "test-key".to_string());

    let reply = app
        .announce("Alex", "Hello players", Some("aqua"))
        .await
        .unwrap();
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.message, "sent");
    assert_eq!(reply.data.unwrap()["ok"], true);

    let request = server.join().unwrap();
    assert!(request.starts_with("POST /api/announce HTTP/1.1"));
    let body = request.split("\r\n\r\n").nth(1).unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["username"], "Alex");
    assert_eq!(body["message"], "Hello players");
    assert_eq!(body["color"], "aqua");
}

fn mock_server(status: &str, body: &'static str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let status = status.to_string();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];

        loop {
            let count = stream.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..count]);

            let Some(headers_end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n")
            else {
                continue;
            };
            let headers = String::from_utf8_lossy(&request[..headers_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            if request.len() >= headers_end + 4 + content_length {
                break;
            }
        }

        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
        String::from_utf8(request).unwrap()
    });

    (format!("http://{address}"), server)
}
