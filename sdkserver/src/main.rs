use common::{host, http_port, init_config, init_tracing, load_config};
use database::{DatabaseSettings, SqlitePool, migrate_or_rescue};
use reqwest::Client;
use std::net::SocketAddr;
use tracing::info;

mod handlers;
mod middleware;
mod models;

use middleware::crypto::sdk_encryption;
use middleware::logging::full_logger;

#[derive(Clone)]
pub struct SdkState {
    pub http_client: Client,
}

#[derive(Clone)]
pub struct AppState {
    pub sdk: SdkState,
    pub db: SqlitePool,
}

fn build_http_client() -> anyhow::Result<Client> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // Another caller may install the same process-wide provider first.
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    Ok(Client::builder().build()?)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    info!(executable=?std::env::current_exe().ok(), "Build: {}", common::BUILD_ID);
    let http_client = build_http_client()?;

    let cfg = load_config()?;
    init_config(cfg.clone());

    let db = migrate_or_rescue(&DatabaseSettings {
        db_name: cfg.database.path.to_string_lossy().to_string(),
    })
    .await?;

    let state = AppState {
        sdk: SdkState { http_client },
        db,
    };

    let with_encryption = handlers::router::account_router()
        .merge(handlers::router::trade_router())
        .layer(axum::middleware::from_fn(full_logger))
        .layer(axum::middleware::from_fn(sdk_encryption));

    let without_encryption = handlers::router::game_router()
        .merge(handlers::router::jsp_router())
        .merge(handlers::router::index_router())
        .layer(axum::middleware::from_fn(full_logger));

    let app = with_encryption.merge(without_encryption).with_state(state);
    let addr: SocketAddr = format!("{}:{}", host(), http_port()).parse()?;
    info!("SDK is listening on http://{}", addr);

    axum_server::bind(addr)
        .serve(app.into_make_service())
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn no_provider_tls_client_initializes_and_can_be_built_again() {
        let client = super::build_http_client().expect("ring-backed client must initialize");
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
        client.get("https://127.0.0.1/").build().unwrap();
        super::build_http_client().expect("provider initialization must be repeatable");
    }
}
