use std::collections::HashSet;

use subtle::ConstantTimeEq;

use crate::{
    authorize::Role,
    config::{AuthMode, GatewayConfig},
    error::GatewayError,
    protocol::{ClientInfo, ConnectAuth, ConnectParams},
};

#[derive(Debug, Clone)]
pub struct AuthenticatedConnect {
    pub role: Role,
    pub scopes: HashSet<String>,
    pub client: ClientInfo,
}

pub fn authenticate_connect(
    config: &GatewayConfig,
    connect: ConnectParams,
    challenge_nonce: &str,
) -> Result<AuthenticatedConnect, GatewayError> {
    if connect.max_protocol < config.protocol_version
        || connect.min_protocol > config.protocol_version
    {
        return Err(GatewayError::InvalidRequest(
            "protocol mismatch".to_string(),
        ));
    }
    if connect.nonce.trim() != challenge_nonce {
        return Err(GatewayError::InvalidRequest(
            "nonce mismatch in connect handshake".to_string(),
        ));
    }
    let role = Role::parse(connect.role.as_deref())?;
    let scopes = connect
        .scopes
        .unwrap_or_default()
        .into_iter()
        .filter_map(|scope| {
            let trimmed = scope.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .collect::<HashSet<_>>();
    verify_auth(config, connect.auth.as_ref())?;
    Ok(AuthenticatedConnect {
        role,
        scopes,
        client: connect.client,
    })
}

fn verify_auth(config: &GatewayConfig, auth: Option<&ConnectAuth>) -> Result<(), GatewayError> {
    let provided = auth.cloned().unwrap_or_default();
    let valid = match config.auth_mode {
        AuthMode::Token => provided
            .token
            .as_deref()
            .is_some_and(|token| secret_eq(token, &config.auth_secret)),
        AuthMode::Password => provided
            .password
            .as_deref()
            .is_some_and(|password| secret_eq(password, &config.auth_secret)),
    };
    if valid {
        return Ok(());
    }
    Err(GatewayError::InvalidRequest("unauthorized".to_string()))
}

fn secret_eq(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}
