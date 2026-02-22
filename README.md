# gateway-rs

Standalone Rust implementation of the OpenClaw gateway minimal core.

This project is intentionally independent from the TypeScript gateway runtime. It does not call into the TS codebase.

## Implemented scope

- WebSocket link and connection lifecycle
- Handshake gate:
  - server sends `connect.challenge`
  - first client packet must be `req/connect`
  - handshake failure is rejected immediately and closed
  - no business method handling before successful handshake
- Auth for `connect`:
  - `token` mode
  - `password` mode
- Method authorization:
  - `authorize(method, role, scopes)`
- Method dispatch:
  - `extraHandlers` first
  - `coreGatewayHandlers` fallback
  - unknown method returns explicit error
- Broadcast:
  - event scope guards for sensitive events
  - slow-consumer protection with buffered-bytes threshold

## Core files

- `src/server.rs`: server startup, WS route (`/ws`)
- `src/connection.rs`: handshake and request pipeline
- `src/auth.rs`: connect auth and nonce/protocol checks
- `src/authorize.rs`: role/scope authorization rules
- `src/dispatch.rs`: two-layer dispatch engine
- `src/broadcast.rs`: event filtering and backpressure handling
- `src/handlers/core.rs`: built-in methods (`health`, `status`, `echo`)

## Requirements

- Rust toolchain (tested with `rustc 1.93+`)

## Run

From `gateway-rs/`:

```bash
cargo run
```

Default bind is `ws://127.0.0.1:18789/ws`.

## Environment variables

- `GATEWAY_HOST` (default: `127.0.0.1`)
- `GATEWAY_PORT` (default: `18789`)
- `GATEWAY_AUTH_MODE` (`token` or `password`, default: `token`)
- `GATEWAY_AUTH_TOKEN` (required when `GATEWAY_AUTH_MODE=token`)
- `GATEWAY_AUTH_PASSWORD` (required when `GATEWAY_AUTH_MODE=password`)
- `GATEWAY_HANDSHAKE_TIMEOUT_MS` (default: `10000`)
- `GATEWAY_MAX_BUFFERED_BYTES` (default: `52428800`)
- `GATEWAY_SLOW_CONSUMER_MODE` (`close` or `drop`, default: `close`)

Example:

```bash
GATEWAY_AUTH_MODE=token GATEWAY_AUTH_TOKEN=test-token cargo run
```

## Protocol quick reference

### 1. Server challenge

Server sends:

```json
{
  "type": "event",
  "event": "connect.challenge",
  "payload": { "nonce": "<nonce>", "ts": 1730000000000 }
}
```

### 2. First client packet (must be `connect`)

```json
{
  "type": "req",
  "id": "connect-1",
  "method": "connect",
  "params": {
    "minProtocol": 3,
    "maxProtocol": 3,
    "nonce": "<nonce-from-challenge>",
    "client": {
      "id": "example-client",
      "version": "1.0.0",
      "platform": "linux",
      "mode": "cli"
    },
    "role": "operator",
    "scopes": ["operator.read", "operator.write"],
    "auth": { "token": "test-token" }
  }
}
```

### 3. Handshake success (`hello-ok`)

Server responds with `type: "res", ok: true` and `payload.type: "hello-ok"`.

### 4. Business request after handshake

```json
{
  "type": "req",
  "id": "health-1",
  "method": "health",
  "params": {}
}
```

## Built-in methods

- `health`
- `status`
- `echo`

`connect` exists in core handlers only to return:

`connect is only valid as the first request`

## Authorization model

- Roles: `operator`, `node`
- Scopes:
  - `operator.admin`
  - `operator.read`
  - `operator.write`
  - `operator.approvals`
  - `operator.pairing`

Unknown operator methods require `operator.admin` (default deny).

## Broadcast guards

Sensitive events are scope-gated:

- `exec.approval.requested`, `exec.approval.resolved` -> `operator.approvals`
- `device.pair.requested`, `device.pair.resolved` -> `operator.pairing`
- `node.pair.requested`, `node.pair.resolved` -> `operator.pairing`

`operator.admin` bypasses these event scope checks.

## Slow-consumer behavior

Per-connection buffered bytes are tracked. If a connection exceeds `GATEWAY_MAX_BUFFERED_BYTES`:

- with `drop_if_slow=true`: skip sending that event
- otherwise: close the slow connection (`1008`, reason `slow consumer`)

## Tests

Run:

```bash
cargo test
```

Coverage includes:

- first packet must be `connect`
- handshake failure never reaches method dispatch
- authorize role/scope checks
- two-layer dispatch precedence (`extra` over `core`)
- explicit unknown-method response
- event scope filtering in broadcast
- slow-consumer close behavior
