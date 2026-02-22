use std::collections::HashSet;

use gateway_rs::authorize::{ADMIN_SCOPE, READ_SCOPE, Role, WRITE_SCOPE, authorize};

#[test]
fn node_role_allows_node_methods_only() {
    let scopes = HashSet::<String>::new();
    assert!(authorize("node.event", Role::Node, &scopes).is_ok());
    assert!(authorize("health", Role::Node, &scopes).is_err());
}

#[test]
fn operator_read_scope_can_call_health() {
    let scopes = HashSet::from([READ_SCOPE.to_string()]);
    assert!(authorize("health", Role::Operator, &scopes).is_ok());
}

#[test]
fn operator_read_scope_cannot_call_write_method() {
    let scopes = HashSet::from([READ_SCOPE.to_string()]);
    let err = authorize("echo", Role::Operator, &scopes).expect_err("expected scope failure");
    assert!(err.to_string().contains("missing scope: operator.write"));
}

#[test]
fn admin_scope_allows_unknown_operator_method() {
    let scopes = HashSet::from([ADMIN_SCOPE.to_string()]);
    assert!(authorize("custom.plugin.method", Role::Operator, &scopes).is_ok());
}

#[test]
fn connect_is_allowed_for_error_handler_path() {
    let scopes = HashSet::from([WRITE_SCOPE.to_string()]);
    assert!(authorize("connect", Role::Operator, &scopes).is_ok());
}
