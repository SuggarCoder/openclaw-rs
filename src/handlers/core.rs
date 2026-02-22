use std::{collections::HashMap, sync::Arc, time::SystemTime};

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::{
    dispatch::GatewayHandler, dispatch::HandlerRef, dispatch::RequestContext, error::GatewayError,
};

struct HealthHandler;
struct StatusHandler;
struct EchoHandler;
struct ConnectHandler;

pub fn core_handlers() -> HashMap<String, HandlerRef> {
    HashMap::from([
        (
            "connect".to_string(),
            Arc::new(ConnectHandler) as HandlerRef,
        ),
        ("health".to_string(), Arc::new(HealthHandler) as HandlerRef),
        ("status".to_string(), Arc::new(StatusHandler) as HandlerRef),
        ("echo".to_string(), Arc::new(EchoHandler) as HandlerRef),
    ])
}

#[async_trait]
impl GatewayHandler for ConnectHandler {
    async fn handle(&self, _params: Value, _ctx: &RequestContext) -> Result<Value, GatewayError> {
        Err(GatewayError::InvalidRequest(
            "connect is only valid as the first request".to_string(),
        ))
    }
}

#[async_trait]
impl GatewayHandler for HealthHandler {
    async fn handle(&self, _params: Value, ctx: &RequestContext) -> Result<Value, GatewayError> {
        let ts = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|err| GatewayError::Unavailable(format!("clock error: {err}")))?
            .as_millis() as u64;
        Ok(json!({
          "ok": true,
          "ts": ts,
          "uptime_ms": ctx.state.started_at.elapsed().as_millis() as u64,
        }))
    }
}

#[async_trait]
impl GatewayHandler for StatusHandler {
    async fn handle(&self, _params: Value, ctx: &RequestContext) -> Result<Value, GatewayError> {
        Ok(json!({
          "server": "openclaw-gateway-rs",
          "protocol": ctx.state.config.protocol_version,
          "clients": ctx.state.clients.len(),
          "connId": ctx.conn_id,
        }))
    }
}

#[async_trait]
impl GatewayHandler for EchoHandler {
    async fn handle(&self, params: Value, _ctx: &RequestContext) -> Result<Value, GatewayError> {
        Ok(params)
    }
}
