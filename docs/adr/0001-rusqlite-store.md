# 0001 - The SQLite store uses rusqlite, synchronous, behind the `Store` trait

## Context

The cadrage names sqlx (asynchronous, compile-time checked queries, a path to Postgres). The core
needs short transactions that take the write lock up front (`BEGIN IMMEDIATE`) so that a claim is
checked and applied as one step, across processes. The other products of the suite use rusqlite.

## Decision

The SQLite backend uses rusqlite with the bundled SQLite (FTS5 included). The core is synchronous:
`Store::read` and `Store::write` run a closure in one transaction; `write` opens it with
`BEGIN IMMEDIATE`. Async entry points (Tauri commands, the v2 server) call the core on a blocking
thread. The queries are plain SQL in `waypoint-store-sqlite`, never in the core.

## Consequences

- No compile-time query checking: the store is covered by the integration tests of
  `crates/waypoint-store-sqlite/src/tests.rs`, which run every rule against a real database.
- A Postgres backend remains possible: it implements the `Store` and `Tx` traits; the services and
  their rules do not change.
- No async runtime is needed by the CLI and the MCP server.
