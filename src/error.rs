use crate::protocol::ErrorShape;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("not linked: {0}")]
    NotLinked(String),
    #[error("not paired: {0}")]
    NotPaired(String),
}

impl GatewayError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest(_) => "INVALID_REQUEST",
            Self::Unavailable(_) => "UNAVAILABLE",
            Self::NotLinked(_) => "NOT_LINKED",
            Self::NotPaired(_) => "NOT_PAIRED",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::InvalidRequest(message)
            | Self::Unavailable(message)
            | Self::NotLinked(message)
            | Self::NotPaired(message) => message.clone(),
        }
    }

    pub fn to_shape(&self) -> ErrorShape {
        ErrorShape {
            code: self.code().to_string(),
            message: self.message(),
            details: None,
            retryable: None,
            retry_after_ms: None,
        }
    }
}
