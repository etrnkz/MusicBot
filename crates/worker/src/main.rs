use musicbot_common::BotConfig;
use musicbot_worker::WorkerState;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env()
            .add_directive("musicbot=info".parse().unwrap()))
        .with_target(true)
        .init();

    dotenvy::dotenv().ok();
    info!("Loading worker configuration...");
    let config = BotConfig::from_env_with_prefix("WORKER_")?;

    info!("Initializing worker state...");
    let state = WorkerState::new(config).await?;

    info!("Starting worker pipelines...");
    musicbot_worker::pipeline::run(state).await?;

    Ok(())
}
