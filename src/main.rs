use gateway_rs::{
    config::GatewayConfig, handlers::extra::empty_extra_handlers, server::start_gateway_server,
};
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).with_target(false).init();

    let config = GatewayConfig::from_env()?;
    let server = start_gateway_server(config, empty_extra_handlers()).await?;
    tokio::signal::ctrl_c().await?;
    server.shutdown().await?;
    Ok(())
}
