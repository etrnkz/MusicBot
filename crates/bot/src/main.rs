use musicbot_bot::BotState;
use musicbot_common::BotConfig;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env()
            .add_directive("musicbot=info".parse().unwrap())
            .add_directive("teloxide=warn".parse().unwrap()))
        .with_target(true)
        .init();

    dotenvy::dotenv().ok();
    info!("Loading configuration...");
    let config = BotConfig::from_env()?;

    info!("Initializing bot state...");
    let state = BotState::new(config).await?;

    info!("Starting Telegram bot...");
    musicbot_bot::dispatcher::run(state).await?;

    Ok(())
}
