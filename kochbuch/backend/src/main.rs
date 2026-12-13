//! Add-on entry point. Shuts down gracefully on SIGTERM/SIGINT and exits with code 0, so the
//! Supervisor does not warn "did not handle SIGTERM".

use std::net::SocketAddr;

use kochbuch::config::Settings;
use kochbuch::homeassistant::HomeAssistant;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let settings = Settings::from_env();
    let host = std::env::var("KOCHBUCH_HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let port = std::env::var("KOCHBUCH_PORT").unwrap_or_else(|_| "8099".into());
    let ha = HomeAssistant::new(&settings.ha_api_url, settings.supervisor_token.clone());
    let version = settings.version.clone();
    // the add-on never sets KOCHBUCH_HOST; development and ui_check.py do
    let as_addon = settings.supervisor_token.is_some() && std::env::var("KOCHBUCH_HOST").is_err();
    let mut app = kochbuch::create_app(settings, ha, kochbuch::web_client());
    if as_addon {
        app = kochbuch::ingress_only(app);
    }
    let listener = tokio::net::TcpListener::bind(format!("{host}:{port}")).await?;
    eprintln!("Kochbuch {version} listening on http://{host}:{port}");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown())
        .await?;
    eprintln!("Kochbuch stopped");
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
