//! Validates announcements and handles delivery to Minecraft.

use crate::{
    tools::text::{normalize_message, normalize_username},
    trigger_app::{ApiReply, TriggerApp},
};
use reqwest::StatusCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnouncementColor {
    Gold,
    Aqua,
    Green,
    Red,
    Yellow,
    White,
    Gray,
}

impl AnnouncementColor {
    fn as_api_value(self) -> &'static str {
        match self {
            Self::Gold => "gold",
            Self::Aqua => "aqua",
            Self::Green => "green",
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::White => "white",
            Self::Gray => "gray",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PreparedAnnouncement {
    pub username: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnouncementInputError {
    InvalidUsername,
    InvalidMessageLength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageInputError {
    InvalidLength,
}

pub enum MinecraftDelivery {
    Sent,
    Offline,
    RconUnavailable,
    Failed(String),
}

pub fn prepare_announcement(
    username: &str,
    message: &str,
) -> Result<PreparedAnnouncement, AnnouncementInputError> {
    let username = normalize_username(username);
    if username.is_empty() {
        return Err(AnnouncementInputError::InvalidUsername);
    }

    let message = prepare_message(message)
        .map_err(|MessageInputError::InvalidLength| AnnouncementInputError::InvalidMessageLength)?;

    Ok(PreparedAnnouncement { username, message })
}

pub fn prepare_message(message: &str) -> Result<String, MessageInputError> {
    let message = normalize_message(message);
    if !(1..=256).contains(&message.chars().count()) {
        return Err(MessageInputError::InvalidLength);
    }

    Ok(message)
}

pub async fn send_to_minecraft(
    trigger_app: &TriggerApp,
    username: &str,
    message: &str,
    color: Option<AnnouncementColor>,
) -> MinecraftDelivery {
    let api_color = color.map(AnnouncementColor::as_api_value);
    match trigger_app.announce(username, message, api_color).await {
        Ok(reply) => classify_delivery(reply),
        Err(error) => MinecraftDelivery::Failed(format!("could not reach trigger app: {error}")),
    }
}

fn classify_delivery(reply: ApiReply<serde_json::Value>) -> MinecraftDelivery {
    match reply.status {
        StatusCode::OK => {
            if reply.data.as_ref().and_then(|body| body["ok"].as_bool()) == Some(true) {
                MinecraftDelivery::Sent
            } else {
                eprintln!("Trigger app returned 200 without ok: true for an announcement");
                MinecraftDelivery::Failed("trigger app returned an unexpected response".to_string())
            }
        }
        StatusCode::BAD_REQUEST => {
            MinecraftDelivery::Failed(format!("Minecraft rejected the message: {}", reply.message))
        }
        StatusCode::UNAUTHORIZED => MinecraftDelivery::Failed(
            "the trigger app rejected its API key; check TRIGGER_API_KEY".to_string(),
        ),
        StatusCode::CONFLICT => MinecraftDelivery::Offline,
        StatusCode::INTERNAL_SERVER_ERROR => MinecraftDelivery::Failed(
            "the trigger app is missing its RESTART_PASSWORD configuration".to_string(),
        ),
        StatusCode::SERVICE_UNAVAILABLE => MinecraftDelivery::RconUnavailable,
        status => {
            MinecraftDelivery::Failed(format!("trigger app returned {status}: {}", reply.message))
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/services/announcement.rs"]
mod tests;
