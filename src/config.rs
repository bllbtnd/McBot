//! Reads the bot's settings from environment variables.

use crate::Error;
use std::{env, io, io::ErrorKind, num::ParseIntError, str::FromStr};

const DEFAULT_STATS_SYNC_PORT: u16 = 8080;

pub struct Config {
    pub discord_token: String,
    pub trigger_app_url: String,
    pub trigger_api_key: String,
    pub bot_channel_id: u64,
    pub announcements_channel_id: u64,
    pub hotline_channel_id: u64,
    pub bot_info_message_id: Option<u64>,
    pub guild_id: Option<u64>,
    pub stats_sync_key: Option<String>,
    pub stats_sync_port: u16,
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
        // Without a key the bot still runs, but does not accept stats from the Minecraft server.
        let stats_sync_key = lookup("STATS_SYNC_KEY")
            .ok()
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty());
        let stats_sync_port = match lookup("STATS_SYNC_PORT") {
            Ok(value) => parse_number("STATS_SYNC_PORT", &value)?,
            Err(_) => DEFAULT_STATS_SYNC_PORT,
        };

        Ok(Self {
            discord_token,
            trigger_app_url,
            trigger_api_key,
            bot_channel_id,
            announcements_channel_id,
            hotline_channel_id,
            bot_info_message_id,
            guild_id,
            stats_sync_key,
            stats_sync_port,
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
    parse_number(name, &value)
}

fn optional_id(
    name: &str,
    lookup: &mut impl FnMut(&str) -> Result<String, env::VarError>,
) -> Result<Option<u64>, Error> {
    match lookup(name) {
        Ok(value) => Ok(Some(parse_number(name, &value)?)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn parse_number<T>(name: &str, value: &str) -> Result<T, Error>
where
    T: FromStr<Err = ParseIntError>,
{
    value.parse().map_err(|error: ParseIntError| {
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
