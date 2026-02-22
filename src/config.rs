use std::{env, time::Duration};

use crate::error::GatewayError;

pub const DEFAULT_PROTOCOL_VERSION: u32 = 3;
pub const DEFAULT_HANDSHAKE_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_MAX_PAYLOAD_BYTES: usize = 25 * 1024 * 1024;
pub const DEFAULT_MAX_BUFFERED_BYTES: usize = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Token,
    Password,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlowConsumerMode {
    Drop,
    Close,
}

#[derive(Debug, Clone)]
pub struct GatewayConfig {
    pub host: String,
    pub port: u16,
    pub protocol_version: u32,
    pub handshake_timeout: Duration,
    pub max_payload_bytes: usize,
    pub max_buffered_bytes: usize,
    pub auth_mode: AuthMode,
    pub auth_secret: String,
    pub slow_consumer_mode: SlowConsumerMode,
}

impl GatewayConfig {
    pub fn new(host: String, port: u16, auth_mode: AuthMode, auth_secret: String) -> Self {
        Self {
            host,
            port,
            protocol_version: DEFAULT_PROTOCOL_VERSION,
            handshake_timeout: Duration::from_millis(DEFAULT_HANDSHAKE_TIMEOUT_MS),
            max_payload_bytes: DEFAULT_MAX_PAYLOAD_BYTES,
            max_buffered_bytes: DEFAULT_MAX_BUFFERED_BYTES,
            auth_mode,
            auth_secret,
            slow_consumer_mode: SlowConsumerMode::Close,
        }
    }

    pub fn from_env() -> Result<Self, GatewayError> {
        let host = env::var("GATEWAY_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("GATEWAY_PORT")
            .ok()
            .and_then(|raw| raw.parse::<u16>().ok())
            .unwrap_or(18_789);
        let auth_mode = match env::var("GATEWAY_AUTH_MODE")
            .unwrap_or_else(|_| "token".to_string())
            .to_lowercase()
            .as_str()
        {
            "token" => AuthMode::Token,
            "password" => AuthMode::Password,
            other => {
                return Err(GatewayError::InvalidRequest(format!(
                    "invalid GATEWAY_AUTH_MODE: {other}"
                )));
            }
        };
        let auth_secret = match auth_mode {
            AuthMode::Token => env::var("GATEWAY_AUTH_TOKEN").unwrap_or_default(),
            AuthMode::Password => env::var("GATEWAY_AUTH_PASSWORD").unwrap_or_default(),
        };
        if auth_secret.trim().is_empty() {
            return Err(GatewayError::InvalidRequest(
                "gateway auth secret is required".to_string(),
            ));
        }
        let handshake_timeout_ms = env::var("GATEWAY_HANDSHAKE_TIMEOUT_MS")
            .ok()
            .and_then(|raw| raw.parse::<u64>().ok())
            .unwrap_or(DEFAULT_HANDSHAKE_TIMEOUT_MS);
        let max_buffered_bytes = env::var("GATEWAY_MAX_BUFFERED_BYTES")
            .ok()
            .and_then(|raw| raw.parse::<usize>().ok())
            .unwrap_or(DEFAULT_MAX_BUFFERED_BYTES);
        let slow_consumer_mode = match env::var("GATEWAY_SLOW_CONSUMER_MODE")
            .unwrap_or_else(|_| "close".to_string())
            .to_lowercase()
            .as_str()
        {
            "drop" => SlowConsumerMode::Drop,
            _ => SlowConsumerMode::Close,
        };
        Ok(Self {
            host,
            port,
            protocol_version: DEFAULT_PROTOCOL_VERSION,
            handshake_timeout: Duration::from_millis(handshake_timeout_ms.max(1)),
            max_payload_bytes: DEFAULT_MAX_PAYLOAD_BYTES,
            max_buffered_bytes,
            auth_mode,
            auth_secret,
            slow_consumer_mode,
        })
    }
}
