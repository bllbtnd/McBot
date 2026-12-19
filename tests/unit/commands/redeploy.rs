use super::redeploy_reply_message;
use crate::trigger_app::{ApiReply, ServerStatus};
use poise::serenity_prelude::StatusCode;

fn redeploy_reply(status: StatusCode, message: &str) -> ApiReply<()> {
    ApiReply {
        status,
        data: None,
        message: message.to_string(),
    }
}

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
fn accepted_redeploy_includes_the_follow_up_server_status() {
    let reply = redeploy_reply(StatusCode::ACCEPTED, "restart queued");
    let status = Ok(status_reply(StatusCode::OK, Some(online_status()), ""));

    assert_eq!(
        redeploy_reply_message(reply, Some(status)),
        "Redeploy queued: restart queued\n\nServer is **online** (12ms) - Players (1): Alex"
    );
}

#[test]
fn accepted_redeploy_reports_follow_up_failures_and_unexpected_statuses() {
    let failed = redeploy_reply(StatusCode::ACCEPTED, "queued");
    assert_eq!(
        redeploy_reply_message(failed, Some(Err("connection refused".to_string()))),
        "Redeploy queued: queued\n\nStatus check failed: connection refused"
    );

    let unexpected = redeploy_reply(StatusCode::ACCEPTED, "queued");
    assert_eq!(
        redeploy_reply_message(
            unexpected,
            Some(Ok(status_reply(
                StatusCode::SERVICE_UNAVAILABLE,
                None,
                "server starting"
            )))
        ),
        "Redeploy queued: queued\n\nStatus check returned 503 Service Unavailable: server starting"
    );
}

#[test]
fn explains_non_accepted_redeploy_responses() {
    assert_eq!(
        redeploy_reply_message(
            redeploy_reply(StatusCode::CONFLICT, "already running"),
            None
        ),
        "Skipped: already running"
    );
    assert_eq!(
        redeploy_reply_message(redeploy_reply(StatusCode::UNAUTHORIZED, "ignored"), None),
        "Unauthorized: check TRIGGER_API_KEY / RESTART_PASSWORD."
    );
    assert_eq!(
        redeploy_reply_message(
            redeploy_reply(StatusCode::BAD_GATEWAY, "upstream failed"),
            None
        ),
        "Trigger app returned 502 Bad Gateway: upstream failed"
    );
}
