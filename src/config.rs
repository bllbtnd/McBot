//! Reads the bot's settings from environment variables.

use crate::Error;
use std::{env, io, io::ErrorKind};

pub struct Config {
    pub discord_token: String,
    pub trigger_app_url: String,
    pub trigger_api_key: String,
    pub bot_channel_id: u64,
    pub announcements_channel_id: u64,
    pub hotline_channel_id: u64,
    pub bot_info_message_id: Option<u64>,
    pub guild_id: Option<u64>,
}

impl Config {
    /// Reads settings from the process environment.
    pub fn from_env() -> Result<Self, Error> {
        Self::from_lookup(|name| env::var(name))
    }

    // Taking a lookup function lets tests provide settings without changing process variables.
    fn from_lookup(
        mut lookup: impl FnMut(&str) -> Result<String, env::VarError>,
    ) -> Result<Self, Error> {
        let discord_token = required_env("DISCORD_TOKEN", &mut lookup)?;
        let trigger_app_url = required_env("TRIGGER_APP_URL", &mut lookup)?;
        let trigger_api_key = required_env("TRIGGER_API_KEY", &mut lookup)?;
        let bot_channel_id = required_id("BOT_CHANNEL_ID", &mut lookup)?;
        let announcements_channel_id = required_id("ANNOUNCEMENTS_CHANNEL_ID", &mut lookup)?;
        let hotline_channel_id = required_id("HOTLINE_CHANNEL_ID", &mut lookup)?;
        let bot_info_message_id = optional_id("BOT_INFO_MESSAGE_ID", &mut lookup)?;
        let guild_id = optional_id("GUILD_ID", &mut lookup)?;

        Ok(Self {
            discord_token,
            trigger_app_url,
            trigger_api_key,
            bot_channel_id,
            announcements_channel_id,
            hotline_channel_id,
            bot_info_message_id,
            guild_id,
        })
    }
}

fn required_env(
    name: &str,
    lookup: &mut impl FnMut(&str) -> Result<String, env::VarError>,
) -> Result<String, Error> {
    lookup(name).map_err(|_| {
        io::Error::new(
            ErrorKind::NotFound,
            format!("missing required environment variable {name}"),
        )
        .into()
    })
}

fn required_id(
    name: &str,
    lookup: &mut impl FnMut(&str) -> Result<String, env::VarError>,
) -> Result<u64, Error> {
    let value = required_env(name, lookup)?;
    parse_id(name, &value)
}

fn optional_id(
    name: &str,
    lookup: &mut impl FnMut(&str) -> Result<String, env::VarError>,
) -> Result<Option<u64>, Error> {
    match lookup(name) {
        Ok(value) => Ok(Some(parse_id(name, &value)?)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(error.into()),
    }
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

#[cfg(test)]
#[path = "../tests/unit/config.rs"]
mod tests;
