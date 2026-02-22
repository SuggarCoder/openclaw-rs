use std::{collections::HashMap, sync::Arc};

use async_trait::async_trait;
use serde_json::Value;

use crate::{
    authorize::Role, error::GatewayError, handlers::core::core_handlers, state::SharedState,
};

pub type HandlerRef = Arc<dyn GatewayHandler + Send + Sync>;

#[derive(Clone)]
pub struct RequestContext {
    pub state: Arc<SharedState>,
    pub conn_id: String,
    pub role: Role,
}

#[async_trait]
pub trait GatewayHandler {
    async fn handle(&self, params: Value, ctx: &RequestContext) -> Result<Value, GatewayError>;
}

pub struct GatewayDispatcher {
    extra_handlers: HashMap<String, HandlerRef>,
    core_handlers: HashMap<String, HandlerRef>,
}

impl GatewayDispatcher {
    pub fn new(extra_handlers: HashMap<String, HandlerRef>) -> Self {
        Self {
            extra_handlers,
            core_handlers: core_handlers(),
        }
    }

    pub fn method_list(&self) -> Vec<String> {
        let mut methods = self
            .extra_handlers
            .keys()
            .chain(self.core_handlers.keys())
            .cloned()
            .collect::<Vec<_>>();
        methods.sort();
        methods.dedup();
        methods
    }

    pub async fn dispatch(
        &self,
        method: &str,
        params: Value,
        ctx: &RequestContext,
    ) -> Result<Value, GatewayError> {
        if let Some(handler) = self.extra_handlers.get(method) {
            return handler.handle(params, ctx).await;
        }
        if let Some(handler) = self.core_handlers.get(method) {
            return handler.handle(params, ctx).await;
        }
        Err(GatewayError::InvalidRequest(format!(
            "unknown method: {method}"
        )))
    }
}
