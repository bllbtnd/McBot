//! Checks Minecraft status and safely requests server starts.

use crate::trigger_app::{ApiReply, ServerStatus, TriggerApp};
use reqwest::StatusCode;
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusAction {
    Check,
    Start,
}

pub enum ServerCheck {
    Status(Option<ServerStatus>),
    Start(StartResult),
}

pub enum StartResult {
    Queued,
    AlreadyRunning,
    Rejected,
    Unconfirmed,
    AlreadyInProgress,
}

pub async fn check_server(
    trigger_app: &TriggerApp,
    start_lock: &Mutex<()>,
    action: StatusAction,
) -> ServerCheck {
    // Keep only one start request active, even if several status cards are open.
    let _start_lock = if action == StatusAction::Start {
        let Ok(lock) = start_lock.try_lock() else {
            return ServerCheck::Start(StartResult::AlreadyInProgress);
        };
        Some(lock)
    } else {
        None
    };

    let status_request = tokio::time::timeout(Duration::from_secs(10), trigger_app.status()).await;
    let server_status = match status_request {
        Ok(Ok(ApiReply {
            status: StatusCode::OK,
            data,
            ..
        })) => data,
        Ok(Ok(reply)) => {
            eprintln!("Status check returned {}", reply.status);
            None
        }
        Ok(Err(error)) => {
            eprintln!("Status check failed: {error}");
            None
        }
        Err(_) => {
            eprintln!("Status check timed out");
            None
        }
    };

    let server_is_offline = server_status
        .as_ref()
        .is_some_and(|server_status| !server_status.online);
    if action != StatusAction::Start || !server_is_offline {
        return ServerCheck::Status(server_status);
    }

    let start_request = tokio::time::timeout(Duration::from_secs(10), trigger_app.redeploy()).await;
    let result = match start_request {
        Ok(Ok(reply)) if reply.status == StatusCode::ACCEPTED => StartResult::Queued,
        Ok(Ok(reply)) if reply.status == StatusCode::CONFLICT => StartResult::AlreadyRunning,
        Ok(Ok(reply)) => {
            eprintln!("Start request returned {}", reply.status);
            StartResult::Rejected
        }
        _ => StartResult::Unconfirmed,
    };

    ServerCheck::Start(result)
}

#[cfg(test)]
#[path = "../../tests/unit/services/server.rs"]
mod tests;
