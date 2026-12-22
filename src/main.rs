//! Starts the bot by loading its configuration and connecting to Discord.

mod bot;
mod commands;
mod config;
mod hotline_store;
mod location_store;
mod services;
mod tools;
mod trigger_app;

type Error = Box<dyn std::error::Error + Send + Sync>;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let config = config::Config::from_env()?;
    bot::run(config).await
}
