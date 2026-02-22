use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::GatewayError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientInfo {
    pub id: String,
    #[serde(default, rename = "displayName")]
    pub display_name: Option<String>,
    pub version: String,
    pub platform: String,
    #[serde(default, rename = "deviceFamily")]
    pub device_family: Option<String>,
    #[serde(default, rename = "modelIdentifier")]
    pub model_identifier: Option<String>,
    pub mode: String,
    #[serde(default, rename = "instanceId")]
    pub instance_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConnectAuth {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectParams {
    #[serde(rename = "minProtocol")]
    pub min_protocol: u32,
    #[serde(rename = "maxProtocol")]
    pub max_protocol: u32,
    pub client: ClientInfo,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub scopes: Option<Vec<String>>,
    #[serde(default)]
    pub auth: Option<ConnectAuth>,
    pub nonce: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestFrame {
    #[serde(rename = "type")]
    pub frame_type: String,
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RequestFrame {
    pub fn validate(self) -> Result<Self, GatewayError> {
        if self.frame_type != "req" {
            return Err(GatewayError::InvalidRequest(
                "invalid request frame: type must be 'req'".to_string(),
            ));
        }
        if self.id.trim().is_empty() {
            return Err(GatewayError::InvalidRequest(
                "invalid request frame: id is required".to_string(),
            ));
        }
        if self.method.trim().is_empty() {
            return Err(GatewayError::InvalidRequest(
                "invalid request frame: method is required".to_string(),
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorShape {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    #[serde(
        default,
        rename = "retryAfterMs",
        skip_serializing_if = "Option::is_none"
    )]
    pub retry_after_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateVersion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseFrame {
    #[serde(rename = "type")]
    pub frame_type: &'static str,
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorShape>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventFrame {
    #[serde(rename = "type")]
    pub frame_type: &'static str,
    pub event: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    #[serde(
        default,
        rename = "stateVersion",
        skip_serializing_if = "Option::is_none"
    )]
    pub state_version: Option<StateVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub presence: Vec<Value>,
    #[serde(rename = "stateVersion")]
    pub state_version: StateVersion,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloOk {
    #[serde(rename = "type")]
    pub frame_type: &'static str,
    pub protocol: u32,
    pub server: HelloServer,
    pub features: HelloFeatures,
    pub snapshot: Snapshot,
    #[serde(
        default,
        rename = "canvasHostUrl",
        skip_serializing_if = "Option::is_none"
    )]
    pub canvas_host_url: Option<String>,
    pub policy: HelloPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloServer {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(rename = "connId")]
    pub conn_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloFeatures {
    pub methods: Vec<String>,
    pub events: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloPolicy {
    #[serde(rename = "maxPayload")]
    pub max_payload: usize,
    #[serde(rename = "maxBufferedBytes")]
    pub max_buffered_bytes: usize,
    #[serde(rename = "tickIntervalMs")]
    pub tick_interval_ms: u64,
}

pub fn parse_request_frame(text: &str) -> Result<RequestFrame, GatewayError> {
    let frame = serde_json::from_str::<RequestFrame>(text)
        .map_err(|err| GatewayError::InvalidRequest(format!("invalid request frame: {err}")))?;
    frame.validate()
}

pub fn build_ok_response(id: &str, payload: Value) -> ResponseFrame {
    ResponseFrame {
        frame_type: "res",
        id: id.to_string(),
        ok: true,
        payload: Some(payload),
        error: None,
    }
}

pub fn build_error_response(id: &str, err: GatewayError) -> ResponseFrame {
    ResponseFrame {
        frame_type: "res",
        id: id.to_string(),
        ok: false,
        payload: None,
        error: Some(err.to_shape()),
    }
}
