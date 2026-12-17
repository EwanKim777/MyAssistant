use anyhow::Context;
use kernel_gateway::bootstrap;
use kernel_gateway::config::Settings;
use kernel_gateway::runtime::init_tracing;
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let settings = Settings::from_env().context("failed to load configuration")?;
    init_tracing(&settings.log_level);

    let bind_addr = settings.bind_addr();
    let (router, state) =
        bootstrap(settings).context("failed to initialize runtime directories")?;

    let ready_paths: Vec<String> = state
        .created_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();

    info!(
        app_name = %state.settings.app_name,
        environment = %state.settings.environment,
        host = %state.settings.host,
        port = state.settings.port,
        "Application bootstrapped"
    );
    info!(directories = %ready_paths.join(", "), "Runtime directories ready");

    let listener = TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("failed to bind TCP listener on {bind_addr}"))?;

    info!(address = %bind_addr, "kernel-gateway listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("gateway server exited with error")?;

    info!("kernel-gateway shut down cleanly");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    info!("shutdown signal received, draining connections");
}
