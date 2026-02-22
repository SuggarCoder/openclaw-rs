use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use gateway_rs::{
    broadcast::{BroadcastOpts, broadcast},
    config::{AuthMode, GatewayConfig},
    dispatch::{GatewayHandler, HandlerRef, RequestContext},
    handlers::extra::empty_extra_handlers,
    server::{GatewayServerHandle, start_gateway_server},
};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{self, Message as WsMessage},
};

struct CountingHandler {
    counter: Arc<AtomicUsize>,
    payload: Value,
}

#[async_trait]
impl GatewayHandler for CountingHandler {
    async fn handle(
        &self,
        _params: Value,
        _ctx: &RequestContext,
    ) -> Result<Value, gateway_rs::error::GatewayError> {
        self.counter.fetch_add(1, Ordering::SeqCst);
        Ok(self.payload.clone())
    }
}

fn test_config() -> GatewayConfig {
    GatewayConfig::new(
        "127.0.0.1".to_string(),
        0,
        AuthMode::Token,
        "test-token".to_string(),
    )
}

async fn start_test_server(extra: HashMap<String, HandlerRef>) -> GatewayServerHandle {
    start_gateway_server(test_config(), extra)
        .await
        .expect("server should start")
}

async fn connect_and_handshake(
    server: &GatewayServerHandle,
    scopes: Vec<&str>,
) -> (
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    String,
) {
    let url = format!("ws://{}/ws", server.local_addr);
    let (mut ws, _) = connect_async(url).await.expect("ws connect should succeed");

    let challenge = next_json_frame(&mut ws).await;
    let nonce = challenge
        .get("payload")
        .and_then(|payload| payload.get("nonce"))
        .and_then(Value::as_str)
        .expect("challenge nonce should exist");

    let connect_req = json!({
      "type": "req",
      "id": "connect-1",
      "method": "connect",
      "params": {
        "minProtocol": 3,
        "maxProtocol": 3,
        "nonce": nonce,
        "client": {
          "id": "test-client",
          "version": "1.0.0",
          "platform": "test",
          "mode": "cli"
        },
        "role": "operator",
        "scopes": scopes,
        "auth": { "token": "test-token" }
      }
    });
    ws.send(WsMessage::Text(connect_req.to_string().into()))
        .await
        .expect("send connect request");

    let hello = next_json_frame(&mut ws).await;
    assert!(hello.get("ok").and_then(Value::as_bool).unwrap_or(false));
    let conn_id = hello
        .get("payload")
        .and_then(|payload| payload.get("server"))
        .and_then(|server| server.get("connId"))
        .and_then(Value::as_str)
        .expect("hello connId")
        .to_string();
    (ws, conn_id)
}

async fn next_json_frame(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    let message = timeout(Duration::from_secs(2), ws.next())
        .await
        .expect("frame timeout")
        .expect("stream next")
        .expect("ws frame");
    match message {
        WsMessage::Text(text) => serde_json::from_str::<Value>(&text).expect("valid json frame"),
        other => panic!("unexpected websocket frame: {other:?}"),
    }
}

#[tokio::test]
async fn handshake_requires_connect_first_and_skips_dispatch() {
    let counter = Arc::new(AtomicUsize::new(0));
    let extra = HashMap::from([(
        "status".to_string(),
        Arc::new(CountingHandler {
            counter: counter.clone(),
            payload: json!({"from":"extra"}),
        }) as HandlerRef,
    )]);
    let server = start_test_server(extra).await;

    let url = format!("ws://{}/ws", server.local_addr);
    let (mut ws, _) = connect_async(url).await.expect("ws connect should succeed");
    let _challenge = next_json_frame(&mut ws).await;

    let bad_first_req = json!({
      "type": "req",
      "id": "first-1",
      "method": "status",
      "params": {}
    });
    ws.send(WsMessage::Text(bad_first_req.to_string().into()))
        .await
        .expect("send first request");
    let response = next_json_frame(&mut ws).await;
    assert!(!response.get("ok").and_then(Value::as_bool).unwrap_or(true));
    let message = response
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    assert!(message.contains("first request must be connect"));

    let _ = timeout(Duration::from_secs(2), ws.next()).await;
    assert_eq!(counter.load(Ordering::SeqCst), 0);
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn connect_then_health_request_works() {
    let server = start_test_server(empty_extra_handlers()).await;
    let (mut ws, _) = connect_and_handshake(&server, vec!["operator.read"]).await;

    let req = json!({
      "type": "req",
      "id": "health-1",
      "method": "health",
      "params": {}
    });
    ws.send(WsMessage::Text(req.to_string().into()))
        .await
        .expect("send health");
    let response = next_json_frame(&mut ws).await;
    assert!(response.get("ok").and_then(Value::as_bool).unwrap_or(false));
    assert_eq!(
        response
            .get("payload")
            .and_then(|payload| payload.get("ok"))
            .and_then(Value::as_bool),
        Some(true)
    );
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn authorize_blocks_echo_without_write_scope() {
    let server = start_test_server(empty_extra_handlers()).await;
    let (mut ws, _) = connect_and_handshake(&server, vec!["operator.read"]).await;

    let req = json!({
      "type": "req",
      "id": "echo-1",
      "method": "echo",
      "params": {"hello":"world"}
    });
    ws.send(WsMessage::Text(req.to_string().into()))
        .await
        .expect("send echo");
    let response = next_json_frame(&mut ws).await;
    assert!(!response.get("ok").and_then(Value::as_bool).unwrap_or(true));
    let message = response
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(message.contains("missing scope: operator.write"));
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn dispatch_prefers_extra_handlers_over_core() {
    let extra = HashMap::from([(
        "status".to_string(),
        Arc::new(CountingHandler {
            counter: Arc::new(AtomicUsize::new(0)),
            payload: json!({"source":"extra"}),
        }) as HandlerRef,
    )]);
    let server = start_test_server(extra).await;
    let (mut ws, _) = connect_and_handshake(&server, vec!["operator.read"]).await;

    let req = json!({
      "type": "req",
      "id": "status-1",
      "method": "status",
      "params": {}
    });
    ws.send(WsMessage::Text(req.to_string().into()))
        .await
        .expect("send status");
    let response = next_json_frame(&mut ws).await;
    assert!(response.get("ok").and_then(Value::as_bool).unwrap_or(false));
    assert_eq!(
        response
            .get("payload")
            .and_then(|payload| payload.get("source"))
            .and_then(Value::as_str),
        Some("extra")
    );
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn unknown_method_returns_explicit_error() {
    let server = start_test_server(empty_extra_handlers()).await;
    let (mut ws, _) = connect_and_handshake(&server, vec!["operator.admin"]).await;

    let req = json!({
      "type": "req",
      "id": "unknown-1",
      "method": "does.not.exist",
      "params": {}
    });
    ws.send(WsMessage::Text(req.to_string().into()))
        .await
        .expect("send unknown");
    let response = next_json_frame(&mut ws).await;
    assert!(!response.get("ok").and_then(Value::as_bool).unwrap_or(true));
    let message = response
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(message.contains("unknown method: does.not.exist"));
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn broadcast_filters_sensitive_events_by_scope() {
    let server = start_test_server(empty_extra_handlers()).await;
    let (mut read_only, _) = connect_and_handshake(&server, vec!["operator.read"]).await;
    let (mut pairing, _) = connect_and_handshake(&server, vec!["operator.pairing"]).await;

    broadcast(
        &server.state,
        "device.pair.requested",
        json!({"requestId":"r-1"}),
        BroadcastOpts::default(),
    )
    .await;

    let received_pairing = next_json_frame(&mut pairing).await;
    assert_eq!(
        received_pairing.get("event").and_then(Value::as_str),
        Some("device.pair.requested")
    );
    let no_read_only_event = timeout(Duration::from_millis(300), read_only.next()).await;
    assert!(no_read_only_event.is_err());
    server.shutdown().await.expect("server shutdown");
}

#[tokio::test]
async fn slow_consumer_is_closed_when_drop_if_slow_is_false() {
    let server = start_test_server(empty_extra_handlers()).await;
    let (mut ws, conn_id) = connect_and_handshake(&server, vec!["operator.admin"]).await;

    {
        let entry = server
            .state
            .clients
            .get_mut(&conn_id)
            .expect("client should exist");
        entry
            .buffered_bytes
            .store(server.state.config.max_buffered_bytes + 1, Ordering::SeqCst);
    }

    broadcast(
        &server.state,
        "health",
        json!({"status":"ok"}),
        BroadcastOpts {
            drop_if_slow: false,
            state_version: None,
            target_conn_ids: None,
        },
    )
    .await;

    let close_or_end = timeout(Duration::from_secs(2), ws.next())
        .await
        .expect("expected close")
        .expect("stream item");
    match close_or_end {
        Ok(WsMessage::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => {}
        other => panic!("expected close frame, got {other:?}"),
    }
    server.shutdown().await.expect("server shutdown");
}
