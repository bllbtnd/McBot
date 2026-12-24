//! Gives the Minecraft server its stats script and receives player totals from it.

use crate::{
    Error,
    player_stats::{ActivityUpdate, PlayerStats, PlayerStatsStore},
};
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::Response,
    routing::{get, put},
};
use serde::Deserialize;
use std::{
    net::{Ipv4Addr, Ipv6Addr},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpListener;

// Built into the bot so a release also updates the script the Minecraft server runs.
const SYNC_SCRIPT: &str = include_str!("../scripts/minecraft-stats-sync.sh");

#[derive(Clone)]
struct ServerState {
    store: Arc<PlayerStatsStore>,
    api_key: Arc<str>,
}

#[derive(Deserialize)]
struct StatsUpdate {
    players: Vec<PlayerStats>,
    #[serde(default)]
    activity: Vec<ActivityUpdate>,
}

/// Listens on IPv6 and IPv4, because older Railway environments only use IPv6 internally.
pub async fn bind(port: u16) -> Result<TcpListener, Error> {
    match TcpListener::bind((Ipv6Addr::UNSPECIFIED, port)).await {
        Ok(listener) => Ok(listener),
        Err(_) => Ok(TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await?),
    }
}

pub async fn serve(
    listener: TcpListener,
    store: Arc<PlayerStatsStore>,
    api_key: String,
) -> Result<(), Error> {
    let state = ServerState {
        store,
        api_key: api_key.into(),
    };
    let app = Router::new()
        .route("/api/player-stats", put(update_stats))
        .route("/api/stats-script", get(|| async { SYNC_SCRIPT }))
        .layer(middleware::from_fn_with_state(state.clone(), authorize))
        .with_state(state);
    axum::serve(listener, app).await?;
    Ok(())
}

// Runs before the body is read, so callers without the key cannot make the bot parse data.
async fn authorize(
    State(state): State<ServerState>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let given = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !keys_match(given, &state.api_key) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

// Compares every byte so the response time does not reveal how much of the key was right.
fn keys_match(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}

async fn update_stats(
    State(state): State<ServerState>,
    Json(update): Json<StatsUpdate>,
) -> StatusCode {
    // An empty list means something went wrong on the sender; keep the last good totals.
    if update.players.is_empty() {
        return StatusCode::UNPROCESSABLE_ENTITY;
    }

    let updated_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    match state
        .store
        .replace(update.players, update.activity, updated_at)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(error) => {
            eprintln!("Failed to save player stats: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/stats_server.rs"]
mod tests;
