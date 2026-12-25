//! utterance — derive music from the structure of a voice.
//! Entry point: open the store, build the router, serve.

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser as _;
use tracing_subscriber::EnvFilter;
use utterance::{
    config::{Cli, Config, Invocation, invocation},
    routes,
    state::AppState,
    store::Store,
    webauth::WebAuth,
};

#[tokio::main]
async fn main() -> Result<()> {
    // Read before anything is opened or bound, and before the logger is set up.
    // Someone asking what the flags are should get an answer rather than a
    // startup log, and a bad argument should cost nothing.
    match invocation(Cli::try_parse()) {
        Ok(Invocation::Print(text)) => {
            println!("{text}");
            return Ok(());
        }
        Err(complaint) => {
            eprintln!("{complaint}");
            std::process::exit(2);
        }
        Ok(Invocation::Serve) => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = Config::from_env();
    let auth = WebAuth::from_env()?.map(Arc::new);
    let store = Store::open(&cfg.data_dir)
        .with_context(|| format!("opening the recording store at {}", cfg.data_dir.display()))?;

    tracing::info!("recordings in {}", cfg.data_dir.display());
    if let Some(dir) = &cfg.static_dir {
        tracing::info!("serving the frontend from {}", dir.display());
    } else {
        tracing::info!("API only — run the frontend with `ng serve`");
    }

    let bind_addr = cfg.bind_addr.clone();
    let state = AppState::new(cfg, store);
    // After an upgrade every take is analysed again when it is first asked for. Asked
    // for here, so that nobody waits for all of them at once.
    let stored = state.store.clone();
    tokio::task::spawn_blocking(move || match stored.list() {
        Ok(takes) => tracing::info!("{} takes at hand", takes.len()),
        Err(e) => tracing::error!("the store cannot be read: {e}"),
    });
    let app = routes::router(state, auth);

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("binding {bind_addr}"))?;
    tracing::info!("utterance listening on http://{bind_addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// Resolves when the platform asks us to stop, so `serve` finishes the requests
/// already in flight instead of dropping them on every rollout. A handler that
/// fails to install is logged and never fires: losing a clean stop is no reason
/// to refuse to run.
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    let sigterm = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::error!("cannot listen for SIGTERM, shutdown will not be graceful: {e:#}");
                std::future::pending::<()>().await;
            }
        }
    };
    let sigint = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!("cannot listen for ctrl-c: {e:#}");
            std::future::pending::<()>().await;
        }
    };

    tokio::select! {
        () = sigterm => tracing::info!("SIGTERM — draining in-flight requests"),
        () = sigint => tracing::info!("interrupted — draining in-flight requests"),
    }
}
