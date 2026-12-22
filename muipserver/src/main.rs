use common::{init_config, init_tracing, load_config};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    tracing::info!(executable=?std::env::current_exe().ok(), "Build: {}", common::BUILD_ID);

    let cfg = load_config()?;
    init_config(cfg);

    muipserver::run(muipserver::MuipOptions::from_config()).await
}
