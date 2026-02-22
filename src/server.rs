use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{State, ws::WebSocketUpgrade},
    response::IntoResponse,
    routing::get,
};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};
use tracing::info;

use crate::{
    config::GatewayConfig,
    connection::handle_socket,
    dispatch::{GatewayDispatcher, HandlerRef},
    error::GatewayError,
    state::SharedState,
};

pub struct GatewayServerHandle {
    pub local_addr: SocketAddr,
    pub state: Arc<SharedState>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: JoinHandle<std::io::Result<()>>,
}

impl GatewayServerHandle {
    pub async fn shutdown(mut self) -> Result<(), GatewayError> {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        let result = self
            .join
            .await
            .map_err(|err| GatewayError::Unavailable(format!("server join error: {err}")))?;
        result.map_err(|err| GatewayError::Unavailable(format!("server error: {err}")))
    }
}

pub async fn start_gateway_server(
    config: GatewayConfig,
    extra_handlers: HashMap<String, HandlerRef>,
) -> Result<GatewayServerHandle, GatewayError> {
    let dispatcher = GatewayDispatcher::new(extra_handlers);
    let state = SharedState::new(config.clone(), dispatcher);

    let listener = TcpListener::bind((config.host.as_str(), config.port))
        .await
        .map_err(|err| {
            GatewayError::Unavailable(format!(
                "failed to bind ws://{}:{}: {err}",
                config.host, config.port
            ))
        })?;
    let local_addr = listener
        .local_addr()
        .map_err(|err| GatewayError::Unavailable(format!("failed to read local addr: {err}")))?;

    let app = Router::new()
        .route("/ws", get(ws_route))
        .with_state(state.clone());
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let join = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
    });

    info!("gateway-rs listening on ws://{local_addr}/ws");

    Ok(GatewayServerHandle {
        local_addr,
        state,
        shutdown_tx: Some(shutdown_tx),
        join,
    })
}

async fn ws_route(
    ws: WebSocketUpgrade,
    State(state): State<Arc<SharedState>>,
) -> impl IntoResponse {
    ws.max_message_size(state.config.max_payload_bytes)
        .on_upgrade(move |socket| handle_socket(socket, state))
}
