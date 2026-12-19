use crate::Error;
use std::{env, io, io::ErrorKind};

pub struct Config {
    pub discord_token: String,
    pub trigger_app_url: String,
    pub trigger_api_key: String,
    pub general_channel_id: u64,
    pub guild_id: Option<u64>,
}

impl Config {
    pub fn from_env() -> Result<Self, Error> {
        let discord_token = required_env("DISCORD_TOKEN")?;
        let trigger_app_url = required_env("TRIGGER_APP_URL")?;
        let trigger_api_key = required_env("TRIGGER_API_KEY")?;
        let general_channel_id =
            parse_id("GENERAL_CHANNEL_ID", &required_env("GENERAL_CHANNEL_ID")?)?;
        let guild_id = match env::var("GUILD_ID") {
            Ok(value) => Some(parse_id("GUILD_ID", &value)?),
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            discord_token,
            trigger_app_url,
            trigger_api_key,
            general_channel_id,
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
