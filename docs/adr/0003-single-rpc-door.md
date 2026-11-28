# 0003 - One `rpc` door into the core

## Context

The front reaches the core through `WaypointClient`; in v1 the transport is Tauri IPC, in v2 it is
HTTP. One Tauri command per operation would duplicate the list of operations in the shell, then
again in the server, and each copy is a place where a rule could creep in.

## Decision

`waypoint_core::rpc::dispatch(workspace, actor, method, params)` maps a method name and a JSON
object to a core call. The desktop shell exposes a single `rpc` command that forwards to it; the v2
server exposes the same dispatch over HTTP. `WaypointClient` has one typed method per operation and
sends `(method, params)` through its transport.

## Consequences

- A new operation is added once in the core (`rpc.rs`) and once in `WaypointClient`.
- The shell and the server hold no rule; a test checks every listed method has its branch.
- Errors travel as the `ErrorBody` of the core, with its stable code, whatever the transport.
