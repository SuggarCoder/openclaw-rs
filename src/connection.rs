use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::extract::ws::{CloseCode, CloseFrame, Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{sync::mpsc, time::timeout};
use uuid::Uuid;

use crate::{
    auth::authenticate_connect,
    authorize::authorize,
    broadcast::GATEWAY_EVENTS,
    dispatch::RequestContext,
    error::GatewayError,
    protocol::{
        ConnectParams, HelloFeatures, HelloOk, HelloPolicy, HelloServer, RequestFrame, Snapshot,
        StateVersion, build_error_response, build_ok_response, parse_request_frame,
    },
    state::{ClientSession, OutboundMessage, SharedState},
};

const TICK_INTERVAL_MS: u64 = 30_000;

pub async fn handle_socket(socket: WebSocket, state: Arc<SharedState>) {
    let conn_id = Uuid::new_v4().to_string();
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<OutboundMessage>(256);
    let buffered_bytes = Arc::new(AtomicUsize::new(0));
    let writer_buffer = buffered_bytes.clone();

    let writer = tokio::spawn(async move {
        while let Some(item) = out_rx.recv().await {
            match item {
                OutboundMessage::Frame { json, bytes } => {
                    let send_result = ws_tx.send(Message::Text(json.into())).await;
                    writer_buffer.fetch_sub(bytes, Ordering::AcqRel);
                    if send_result.is_err() {
                        break;
                    }
                }
                OutboundMessage::Close { code, reason } => {
                    let _ = ws_tx
                        .send(Message::Close(Some(CloseFrame {
                            code: CloseCode::from(code),
                            reason: reason.into(),
                        })))
                        .await;
                    break;
                }
            }
        }
    });

    let challenge_nonce = Uuid::new_v4().to_string();
    if !enqueue_frame(
        &out_tx,
        &buffered_bytes,
        state.config.max_buffered_bytes,
        serde_json::to_string(&crate::protocol::EventFrame {
            frame_type: "event",
            event: "connect.challenge".to_string(),
            payload: Some(json!({
              "nonce": challenge_nonce,
              "ts": now_ms(),
            })),
            seq: None,
            state_version: None,
        }),
    ) {
        let _ = out_tx
            .send(OutboundMessage::Close {
                code: 1011,
                reason: "failed to enqueue challenge".to_string(),
            })
            .await;
        let _ = writer.await;
        return;
    }

    let first_req = match read_request_frame(
        &mut ws_rx,
        state.config.handshake_timeout,
        "invalid",
        &out_tx,
        &buffered_bytes,
        state.config.max_buffered_bytes,
    )
    .await
    {
        Ok(frame) => frame,
        Err(err) => {
            send_error_and_close(
                "invalid",
                err,
                &out_tx,
                &buffered_bytes,
                state.config.max_buffered_bytes,
            )
            .await;
            let _ = writer.await;
            return;
        }
    };

    if first_req.method != "connect" {
        send_error_and_close(
            &first_req.id,
            GatewayError::InvalidRequest(
                "invalid handshake: first request must be connect".to_string(),
            ),
            &out_tx,
            &buffered_bytes,
            state.config.max_buffered_bytes,
        )
        .await;
        let _ = writer.await;
        return;
    }

    let connect = match serde_json::from_value::<ConnectParams>(first_req.params.clone()) {
        Ok(connect) => connect,
        Err(err) => {
            send_error_and_close(
                &first_req.id,
                GatewayError::InvalidRequest(format!("invalid connect params: {err}")),
                &out_tx,
                &buffered_bytes,
                state.config.max_buffered_bytes,
            )
            .await;
            let _ = writer.await;
            return;
        }
    };

    let authenticated = match authenticate_connect(&state.config, connect, &challenge_nonce) {
        Ok(authenticated) => authenticated,
        Err(err) => {
            send_error_and_close(
                &first_req.id,
                err,
                &out_tx,
                &buffered_bytes,
                state.config.max_buffered_bytes,
            )
            .await;
            let _ = writer.await;
            return;
        }
    };

    let methods = state.dispatcher.method_list();
    let events = GATEWAY_EVENTS
        .iter()
        .map(|event| event.to_string())
        .collect::<Vec<_>>();
    let hello = HelloOk {
        frame_type: "hello-ok",
        protocol: state.config.protocol_version,
        server: HelloServer {
            version: env!("CARGO_PKG_VERSION").to_string(),
            commit: option_env!("GIT_COMMIT").map(ToString::to_string),
            host: Some(state.config.host.clone()),
            conn_id: conn_id.clone(),
        },
        features: HelloFeatures { methods, events },
        snapshot: Snapshot {
            presence: Vec::<Value>::new(),
            state_version: StateVersion {
                presence: Some(0),
                health: Some(0),
            },
            health: None,
        },
        canvas_host_url: None,
        policy: HelloPolicy {
            max_payload: state.config.max_payload_bytes,
            max_buffered_bytes: state.config.max_buffered_bytes,
            tick_interval_ms: TICK_INTERVAL_MS,
        },
    };

    let role = authenticated.role;
    let scopes = authenticated.scopes.clone();
    state.clients.insert(
        conn_id.clone(),
        ClientSession {
            conn_id: conn_id.clone(),
            role,
            scopes: scopes.clone(),
            client: authenticated.client,
            sender: out_tx.clone(),
            buffered_bytes: buffered_bytes.clone(),
        },
    );

    if !enqueue_response(
        &out_tx,
        &buffered_bytes,
        state.config.max_buffered_bytes,
        build_ok_response(&first_req.id, json!(hello)),
    ) {
        let _ = out_tx
            .send(OutboundMessage::Close {
                code: 1011,
                reason: "failed to send hello".to_string(),
            })
            .await;
        state.clients.remove(&conn_id);
        let _ = writer.await;
        return;
    }

    while let Some(next) = ws_rx.next().await {
        let msg = match next {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let request = match parse_message_to_request(msg) {
            Ok(Some(request)) => request,
            Ok(None) => continue,
            Err(err) => {
                let _ = enqueue_response(
                    &out_tx,
                    &buffered_bytes,
                    state.config.max_buffered_bytes,
                    build_error_response("invalid", err),
                );
                continue;
            }
        };
        let request_id = request.id.clone();
        let req = match request.validate() {
            Ok(req) => req,
            Err(err) => {
                let _ = enqueue_response(
                    &out_tx,
                    &buffered_bytes,
                    state.config.max_buffered_bytes,
                    build_error_response(&request_id, err),
                );
                continue;
            }
        };

        if let Err(err) = authorize(&req.method, role, &scopes) {
            let _ = enqueue_response(
                &out_tx,
                &buffered_bytes,
                state.config.max_buffered_bytes,
                build_error_response(&req.id, err),
            );
            continue;
        }

        let ctx = RequestContext {
            state: state.clone(),
            conn_id: conn_id.clone(),
            role,
        };
        match state
            .dispatcher
            .dispatch(&req.method, req.params.clone(), &ctx)
            .await
        {
            Ok(payload) => {
                let _ = enqueue_response(
                    &out_tx,
                    &buffered_bytes,
                    state.config.max_buffered_bytes,
                    build_ok_response(&req.id, payload),
                );
            }
            Err(err) => {
                let _ = enqueue_response(
                    &out_tx,
                    &buffered_bytes,
                    state.config.max_buffered_bytes,
                    build_error_response(&req.id, err),
                );
            }
        }
    }

    state.clients.remove(&conn_id);
    drop(out_tx);
    let _ = writer.await;
}

async fn read_request_frame(
    ws_rx: &mut futures_util::stream::SplitStream<WebSocket>,
    timeout_duration: Duration,
    default_id: &str,
    out_tx: &mpsc::Sender<OutboundMessage>,
    buffered: &Arc<AtomicUsize>,
    max_buffered_bytes: usize,
) -> Result<RequestFrame, GatewayError> {
    let incoming = timeout(timeout_duration, ws_rx.next())
        .await
        .map_err(|_| GatewayError::InvalidRequest("handshake timeout".to_string()))?;
    let message = incoming
        .ok_or_else(|| {
            GatewayError::InvalidRequest("connection closed during handshake".to_string())
        })?
        .map_err(|_| {
            GatewayError::InvalidRequest("connection error during handshake".to_string())
        })?;
    match parse_message_to_request(message) {
        Ok(Some(frame)) => Ok(frame),
        Ok(None) => Err(GatewayError::InvalidRequest(
            "invalid handshake: first request must be connect".to_string(),
        )),
        Err(err) => {
            let _ = enqueue_response(
                out_tx,
                buffered,
                max_buffered_bytes,
                build_error_response(default_id, err),
            );
            Err(GatewayError::InvalidRequest(
                "invalid request frame".to_string(),
            ))
        }
    }
}

fn parse_message_to_request(msg: Message) -> Result<Option<RequestFrame>, GatewayError> {
    match msg {
        Message::Text(text) => parse_request_frame(&text).map(Some),
        Message::Binary(bytes) => {
            let text = String::from_utf8(bytes.to_vec()).map_err(|err| {
                GatewayError::InvalidRequest(format!("binary frame is not utf8: {err}"))
            })?;
            parse_request_frame(&text).map(Some)
        }
        Message::Close(_) => Ok(None),
        Message::Ping(_) | Message::Pong(_) => Ok(None),
    }
}

async fn send_error_and_close(
    id: &str,
    err: GatewayError,
    out_tx: &mpsc::Sender<OutboundMessage>,
    buffered: &Arc<AtomicUsize>,
    max_buffered_bytes: usize,
) {
    let _ = enqueue_response(
        out_tx,
        buffered,
        max_buffered_bytes,
        build_error_response(id, err),
    );
    let _ = out_tx
        .send(OutboundMessage::Close {
            code: 1008,
            reason: "policy violation".to_string(),
        })
        .await;
}

fn enqueue_response(
    out_tx: &mpsc::Sender<OutboundMessage>,
    buffered: &Arc<AtomicUsize>,
    max_buffered_bytes: usize,
    frame: crate::protocol::ResponseFrame,
) -> bool {
    let json = match serde_json::to_string(&frame) {
        Ok(value) => value,
        Err(_) => return false,
    };
    enqueue_frame(
        out_tx,
        buffered,
        max_buffered_bytes,
        Ok::<String, serde_json::Error>(json),
    )
}

fn enqueue_frame(
    out_tx: &mpsc::Sender<OutboundMessage>,
    buffered: &Arc<AtomicUsize>,
    max_buffered_bytes: usize,
    json: Result<String, serde_json::Error>,
) -> bool {
    let json = match json {
        Ok(value) => value,
        Err(_) => return false,
    };
    let bytes = json.len();
    let previous = buffered.fetch_add(bytes, Ordering::AcqRel);
    if previous + bytes > max_buffered_bytes {
        buffered.fetch_sub(bytes, Ordering::AcqRel);
        return false;
    }
    if out_tx
        .try_send(OutboundMessage::Frame { json, bytes })
        .is_err()
    {
        buffered.fetch_sub(bytes, Ordering::AcqRel);
        return false;
    }
    true
}

fn now_ms() -> u64 {
    use std::time::SystemTime;
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
