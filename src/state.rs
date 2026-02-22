use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize},
    },
    time::Instant,
};

use dashmap::DashMap;
use tokio::sync::mpsc;

use crate::{
    authorize::Role, config::GatewayConfig, dispatch::GatewayDispatcher, protocol::ClientInfo,
};

#[derive(Debug)]
pub enum OutboundMessage {
    Frame { json: String, bytes: usize },
    Close { code: u16, reason: String },
}

#[derive(Clone)]
pub struct ClientSession {
    pub conn_id: String,
    pub role: Role,
    pub scopes: HashSet<String>,
    pub client: ClientInfo,
    pub sender: mpsc::Sender<OutboundMessage>,
    pub buffered_bytes: Arc<AtomicUsize>,
}

pub struct SharedState {
    pub config: GatewayConfig,
    pub clients: DashMap<String, ClientSession>,
    pub broadcast_seq: AtomicU64,
    pub started_at: Instant,
    pub dispatcher: GatewayDispatcher,
}

impl SharedState {
    pub fn new(config: GatewayConfig, dispatcher: GatewayDispatcher) -> Arc<Self> {
        Arc::new(Self {
            config,
            clients: DashMap::new(),
            broadcast_seq: AtomicU64::new(0),
            started_at: Instant::now(),
            dispatcher,
        })
    }
}
