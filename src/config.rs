use crate::Error;
use std::{env, io, io::ErrorKind};

pub struct Config {
    pub discord_token: String,
    pub trigger_app_url: String,
    pub trigger_api_key: String,
    pub bot_channel_id: u64,
    pub announcements_channel_id: u64,
    pub bot_info_message_id: Option<u64>,
    pub guild_id: Option<u64>,
}

impl Config {
    pub fn from_env() -> Result<Self, Error> {
        let discord_token = required_env("DISCORD_TOKEN")?;
        let trigger_app_url = required_env("TRIGGER_APP_URL")?;
        let trigger_api_key = required_env("TRIGGER_API_KEY")?;
        let bot_channel_id = parse_id("BOT_CHANNEL_ID", &required_env("BOT_CHANNEL_ID")?)?;
        let announcements_channel_id = parse_id(
            "ANNOUNCEMENTS_CHANNEL_ID",
            &required_env("ANNOUNCEMENTS_CHANNEL_ID")?,
        )?;
        let bot_info_message_id = match env::var("BOT_INFO_MESSAGE_ID") {
            Ok(value) => Some(parse_id("BOT_INFO_MESSAGE_ID", &value)?),
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(error.into()),
        };
        let guild_id = match env::var("GUILD_ID") {
            Ok(value) => Some(parse_id("GUILD_ID", &value)?),
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            discord_token,
            trigger_app_url,
            trigger_api_key,
            bot_channel_id,
            announcements_channel_id,
            bot_info_message_id,
            guild_id,
        })
    }
}

fn required_env(name: &str) -> Result<String, Error> {
    env::var(name).map_err(|_| {
        io::Error::new(
            ErrorKind::NotFound,
            format!("missing required environment variable {name}"),
        )
        .into()
    })
}

fn parse_id(name: &str, value: &str) -> Result<u64, Error> {
    value.parse().map_err(|error| {
        io::Error::new(
            ErrorKind::InvalidInput,
            format!("{name} must be a valid number: {error}"),
        )
        .into()
    })
}
