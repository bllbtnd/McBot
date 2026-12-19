mod bot;
mod commands;
mod config;
mod location_store;
mod trigger_app;

type Error = Box<dyn std::error::Error + Send + Sync>;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let config = config::Config::from_env()?;
    bot::run(config).await
}
