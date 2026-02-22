use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, atomic::Ordering},
};

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::{
    authorize::{ADMIN_SCOPE, APPROVALS_SCOPE, PAIRING_SCOPE, Role},
    protocol::{EventFrame, StateVersion},
    state::{OutboundMessage, SharedState},
};

pub static GATEWAY_EVENTS: &[&str] = &[
    "connect.challenge",
    "health",
    "status",
    "tick",
    "exec.approval.requested",
    "exec.approval.resolved",
    "device.pair.requested",
    "device.pair.resolved",
    "node.pair.requested",
    "node.pair.resolved",
];

static EVENT_SCOPE_GUARDS: Lazy<HashMap<&'static str, Vec<&'static str>>> = Lazy::new(|| {
    HashMap::from([
        ("exec.approval.requested", vec![APPROVALS_SCOPE]),
        ("exec.approval.resolved", vec![APPROVALS_SCOPE]),
        ("device.pair.requested", vec![PAIRING_SCOPE]),
        ("device.pair.resolved", vec![PAIRING_SCOPE]),
        ("node.pair.requested", vec![PAIRING_SCOPE]),
        ("node.pair.resolved", vec![PAIRING_SCOPE]),
    ])
});

#[derive(Debug, Clone, Default)]
pub struct BroadcastOpts {
    pub drop_if_slow: bool,
    pub state_version: Option<StateVersion>,
    pub target_conn_ids: Option<HashSet<String>>,
}

pub async fn broadcast(state: &Arc<SharedState>, event: &str, payload: Value, opts: BroadcastOpts) {
    let targeted = opts.target_conn_ids.as_ref();
    let seq = if targeted.is_some() {
        None
    } else {
        Some(state.broadcast_seq.fetch_add(1, Ordering::SeqCst) + 1)
    };
    let frame = EventFrame {
        frame_type: "event",
        event: event.to_string(),
        payload: Some(payload),
        seq,
        state_version: opts.state_version,
    };
    let json = match serde_json::to_string(&frame) {
        Ok(value) => value,
        Err(_) => return,
    };

    for client in state.clients.iter() {
        let session = client.value();
        if let Some(targets) = targeted
            && !targets.contains(&session.conn_id)
        {
            continue;
        }
        if !has_event_scope(session.role, &session.scopes, event) {
            continue;
        }
        let pending = session.buffered_bytes.load(Ordering::Relaxed);
        if pending > state.config.max_buffered_bytes {
            if opts.drop_if_slow {
                continue;
            }
            let _ = session.sender.try_send(OutboundMessage::Close {
                code: 1008,
                reason: "slow consumer".to_string(),
            });
            continue;
        }
        let bytes = json.len();
        let previous = session.buffered_bytes.fetch_add(bytes, Ordering::AcqRel);
        if previous + bytes > state.config.max_buffered_bytes {
            session.buffered_bytes.fetch_sub(bytes, Ordering::AcqRel);
            if opts.drop_if_slow {
                continue;
            }
            let _ = session.sender.try_send(OutboundMessage::Close {
                code: 1008,
                reason: "slow consumer".to_string(),
            });
            continue;
        }
        if session
            .sender
            .try_send(OutboundMessage::Frame {
                json: json.clone(),
                bytes,
            })
            .is_err()
        {
            session.buffered_bytes.fetch_sub(bytes, Ordering::AcqRel);
        }
    }
}

fn has_event_scope(role: Role, scopes: &HashSet<String>, event: &str) -> bool {
    let required = match EVENT_SCOPE_GUARDS.get(event) {
        Some(required) => required,
        None => return true,
    };
    if role != Role::Operator {
        return false;
    }
    if scopes.contains(ADMIN_SCOPE) {
        return true;
    }
    required.iter().any(|scope| scopes.contains(*scope))
}
