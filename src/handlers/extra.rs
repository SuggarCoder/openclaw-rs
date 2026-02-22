use std::collections::HashMap;

use crate::dispatch::HandlerRef;

pub fn empty_extra_handlers() -> HashMap<String, HandlerRef> {
    HashMap::new()
}
