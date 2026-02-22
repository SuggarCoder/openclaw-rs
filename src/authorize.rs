use std::collections::HashSet;

use once_cell::sync::Lazy;

use crate::error::GatewayError;

pub const ADMIN_SCOPE: &str = "operator.admin";
pub const READ_SCOPE: &str = "operator.read";
pub const WRITE_SCOPE: &str = "operator.write";
pub const APPROVALS_SCOPE: &str = "operator.approvals";
pub const PAIRING_SCOPE: &str = "operator.pairing";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Operator,
    Node,
}

impl Role {
    pub fn parse(raw: Option<&str>) -> Result<Self, GatewayError> {
        match raw.unwrap_or("operator") {
            "operator" => Ok(Self::Operator),
            "node" => Ok(Self::Node),
            other => Err(GatewayError::InvalidRequest(format!(
                "invalid role: {other}"
            ))),
        }
    }
}

static APPROVAL_METHODS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "exec.approval.request",
        "exec.approval.waitDecision",
        "exec.approval.resolve",
    ])
});
static NODE_ROLE_METHODS: Lazy<HashSet<&'static str>> =
    Lazy::new(|| HashSet::from(["node.invoke.result", "node.event", "skills.bins"]));
static PAIRING_METHODS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "node.pair.request",
        "node.pair.list",
        "node.pair.approve",
        "node.pair.reject",
        "node.pair.verify",
        "device.pair.list",
        "device.pair.approve",
        "device.pair.reject",
        "device.token.rotate",
        "device.token.revoke",
        "node.rename",
    ])
});
static READ_METHODS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "health",
        "status",
        "logs.tail",
        "channels.status",
        "usage.status",
        "usage.cost",
        "tts.status",
        "models.list",
        "skills.status",
        "sessions.list",
        "sessions.preview",
        "cron.list",
        "cron.status",
        "cron.runs",
        "system-presence",
        "last-heartbeat",
        "node.list",
        "node.describe",
        "chat.history",
        "config.get",
    ])
});
static WRITE_METHODS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "echo",
        "send",
        "agent",
        "agent.wait",
        "wake",
        "talk.mode",
        "tts.convert",
        "voicewake.set",
        "node.invoke",
        "chat.send",
        "chat.abort",
        "browser.request",
    ])
});

pub fn authorize(method: &str, role: Role, scopes: &HashSet<String>) -> Result<(), GatewayError> {
    if method == "connect" {
        return Ok(());
    }
    if NODE_ROLE_METHODS.contains(method) {
        if role == Role::Node {
            return Ok(());
        }
        return Err(GatewayError::InvalidRequest(format!(
            "unauthorized role: {}",
            role_label(role)
        )));
    }
    if role == Role::Node {
        return Err(GatewayError::InvalidRequest(format!(
            "unauthorized role: {}",
            role_label(role)
        )));
    }
    if scopes.contains(ADMIN_SCOPE) {
        return Ok(());
    }
    if APPROVAL_METHODS.contains(method) && !scopes.contains(APPROVALS_SCOPE) {
        return Err(GatewayError::InvalidRequest(
            "missing scope: operator.approvals".to_string(),
        ));
    }
    if PAIRING_METHODS.contains(method) && !scopes.contains(PAIRING_SCOPE) {
        return Err(GatewayError::InvalidRequest(
            "missing scope: operator.pairing".to_string(),
        ));
    }
    if READ_METHODS.contains(method)
        && !(scopes.contains(READ_SCOPE) || scopes.contains(WRITE_SCOPE))
    {
        return Err(GatewayError::InvalidRequest(
            "missing scope: operator.read".to_string(),
        ));
    }
    if WRITE_METHODS.contains(method) && !scopes.contains(WRITE_SCOPE) {
        return Err(GatewayError::InvalidRequest(
            "missing scope: operator.write".to_string(),
        ));
    }
    if APPROVAL_METHODS.contains(method)
        || PAIRING_METHODS.contains(method)
        || READ_METHODS.contains(method)
        || WRITE_METHODS.contains(method)
    {
        return Ok(());
    }

    Err(GatewayError::InvalidRequest(
        "missing scope: operator.admin".to_string(),
    ))
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::Operator => "operator",
        Role::Node => "node",
    }
}
