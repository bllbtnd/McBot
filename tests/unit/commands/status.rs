use super::status_reply_message;
use crate::trigger_app::{ApiReply, ServerStatus};
use poise::serenity_prelude::StatusCode;

fn status_reply(
    status: StatusCode,
    data: Option<ServerStatus>,
    message: &str,
) -> ApiReply<ServerStatus> {
    ApiReply {
        status,
        data,
        message: message.to_string(),
    }
}

fn online_status() -> ServerStatus {
    serde_json::from_value(serde_json::json!({
        "online": true,
        "latencyMs": 12,
        "players": ["Alex"]
    }))
    .unwrap()
}

#[test]
fn formats_a_successful_status_response() {
    assert_eq!(
        status_reply_message(status_reply(StatusCode::OK, Some(online_status()), "")),
        "Server is **online** (12ms) - Players (1): Alex"
    );
}

#[test]
fn reports_unauthorized_and_other_api_responses() {
    assert_eq!(
        status_reply_message(status_reply(StatusCode::UNAUTHORIZED, None, "ignored")),
        "Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD."
    );
    assert_eq!(
        status_reply_message(status_reply(
            StatusCode::BAD_GATEWAY,
            None,
            "upstream failed"
        )),
        "Trigger app returned 502 Bad Gateway: upstream failed"
    );
}
