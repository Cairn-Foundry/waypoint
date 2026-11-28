# AGENTS.md

What an agent (or a human) must know before changing Waypoint. The [README](README.md) describes the
product and its use; this file describes how to work in it.

## The project in short

Waypoint is a local desktop application (Tauri) to frame projects in milestones and tickets, and an
MCP server that exposes that work to any agent. One Rust core holds every rule; thin entry points
call it:

- the **core** (`crates/waypoint-core`): the domain, its rules and services, the `Store` trait, the
  `rpc` dispatch every front-facing entry point uses;
- the **store** (`crates/waypoint-store-sqlite`): SQLite (WAL, `BEGIN IMMEDIATE` writes, FTS5),
  migrations, backups, the data folder;
- the **MCP server** (`crates/waypoint-mcp`) and the **CLI** (`crates/waypoint-cli`, binary
  `waypoint`): `waypoint mcp` opens the database directly, so it works with the application closed;
- the **export** (`crates/waypoint-export`): the deterministic markdown copy of a workspace;
- the **server** (`crates/waypoint-server`, binary `waypoint-server`): the same core for a team, with
  sign-in, personal access tokens, the rpc door over HTTP, a WebSocket of the activity, MCP over HTTP
  and the web build of the front (see [docs/server.md](docs/server.md));
- the **desktop shell** (`apps/desktop/src-tauri`): one `rpc` command into the core, the watch of
  `PRAGMA data_version`, the quick capture window and its global shortcut;
- the **front** (`apps/desktop/src`): React 19, TypeScript strict, Vite, Tailwind 4, shadcn/ui,
  TanStack Query and Router, which reaches the core only through **`WaypointClient`**
  (`packages/client`).

One Cargo workspace at the root (`cargo` from the root), one pnpm workspace at the root (`pnpm` from
the root or from a package).

## Where things live

| Path | Content |
| --- | --- |
| `crates/waypoint-api/src/lib.rs` | The data transfer types: the only description of the contract |
| `crates/waypoint-core/src/rules/` | Pure rules: keys, Definition of Ready, blocking, cycles, stagnation, field values, fractional positions |
| `crates/waypoint-core/src/service/` | One module per aggregate: config, projects, milestones, tickets, actors, views (read models) |
| `crates/waypoint-core/src/store.rs` | The rows and the `Store` / `Tx` traits a backend implements |
| `crates/waypoint-core/src/rpc.rs` | Method name and JSON params to a core call: the door of the shell (and of the v2 server) |
| `crates/waypoint-store-sqlite/src/schema.rs` | The schema, as an ordered list of migrations |
| `crates/waypoint-store-sqlite/src/tests.rs` | The rules run against a real SQLite workspace, concurrent claims included |
| `crates/waypoint-mcp/` | The MCP server: tools, prompts, JSON-RPC over stdio |
| `crates/waypoint-server/src/lib.rs` | The HTTP routes, the authentication extractor, CSRF and security headers |
| `crates/waypoint-server/src/auth.rs` | `auth.db`: password hashes, sessions, personal access tokens |
| `crates/waypoint-cli/src/remote.rs` | Server profiles and the stdio-to-HTTP MCP bridge |
| `packages/client/src/http.ts` | The HTTP transport of `WaypointClient`, for a server |
| `deploy/`, `Dockerfile` | The server image, compose with TLS, a hardened systemd unit |
| `contracts/mcp/` | The generated MCP contract (do not edit by hand) |
| `packages/client/src/contract.ts` | The generated TypeScript twin of `waypoint-api` (do not edit by hand) |
| `packages/client/src/index.ts` | `WaypointClient`, one typed method per core operation, over a `Transport` |
| `apps/desktop/src/views/` | One view per screen: home, inbox, roadmap, project (board, list, lots, settings), ticket, settings |
| `apps/desktop/src/components/` | Shared components; `ui/` is generated shadcn |
| `apps/desktop/src/i18n/messages/` | The texts of the interface, one file per area, English and French |
| `docs/adr/` | Short decision records: context, decision, consequences |
| `docs/ideas.md` | Ideas outside the scope, noted rather than built |

## Commands

```sh
pnpm install
pnpm lint && pnpm typecheck && pnpm test        # front and client
pnpm --filter @waypoint/desktop web:build       # the front alone, as the CI does

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test

# Desktop shell, outside the default members (needs the webview libraries on Linux)
cargo clippy -p waypoint-desktop --all-targets -- -D warnings
pnpm dev                                        # the application, front hot-reloaded
```

To drive the real front in a plain browser (for a screenshot or a browser automation tool), run the
development bridge on a throwaway workspace and inject `apps/desktop/scripts/dev-bridge.js` before
the page loads; it stands in for the Tauri IPC:

```sh
cargo run -p waypoint-store-sqlite --example seed -- /tmp/waypoint-demo.db 6 30
cargo run -p waypoint-store-sqlite --example rpc_bridge -- /tmp/waypoint-demo.db
pnpm --filter @waypoint/desktop web:dev
```

A single test: `cargo test -p waypoint-store-sqlite <name>` or `pnpm --filter @waypoint/desktop test <file>`.

## Never touch the real workspace

`pnpm dev`, the application and `waypoint` open the real workspace of the machine (see the README).

- For any manual run, set `WAYPOINT_DB` to a throwaway file.
- `cargo test` and `pnpm test` are safe: in-memory SQLite, temporary folders, a fake client.
- Test data and fixtures are always invented (projects `DEMO`, `SAMPLE`, people like "Sam Example",
  agents like `demo-agent`, hosts under `example.com`). Never a real name, address, token or path.

## The contracts

The Rust is the only description of what the core sends and accepts.

- After a change in `crates/waypoint-api`:

  ```sh
  WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-api
  pnpm typecheck
  ```

- After a change to an MCP tool: `WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-mcp --test contract`,
  and follow the versioning rules of [`contracts/mcp/README.md`](contracts/mcp/README.md).

## Invariants to keep

- **No business rule outside the core.** Not in the front, not in a Tauri command, not in the MCP
  layer. An entry point parses, calls the core, serializes.
- **Every mutation writes its `Activity` entry in its own transaction**, attributed to the `ActorCtx`
  of the caller. The activity is the history of a ticket and the base of the v2 sync.
- **The logic reads the category, never the name of a status.** The six categories are fixed.
- **The configuration is global.** No status, type or field may be created per project.
- **The claim is atomic**: one conditional `UPDATE` inside `BEGIN IMMEDIATE`. Keep it that way.
- **The front never imports `@tauri-apps/api` for data**: it goes through `WaypointClient`. Only
  `lib/shell.ts` (files, backups, the capture window, remote profiles) and the capture view talk to
  the shell.
- **A token never reaches the page of the desktop application**: a remote profile goes through the
  `remote_rpc` command of the shell. The web version relies on the HttpOnly session cookie.
- **Tickets are designated by their key** (`DEMO-12`) in every answer of the MCP, never by UUID.
- **Nothing is deleted through MCP.** Deleting, emptying the trash and changing the configuration are
  human actions.
- **The workspace migrates**: a database written by an earlier version must open. A schema change is
  a new entry at the end of `MIGRATIONS`, never an edit of an old one.
- **The export is deterministic**: same database, same files, byte for byte.
- **The interface, the code, the states and the documentation never name another tool** that
  consumes Waypoint. Every MCP client is treated the same way.
- **Security of the server**: every route but `/api/health` and `/api/auth/login` requires a
  credential; a write authenticated by the cookie needs `X-Waypoint-Request: 1` and a same origin;
  secrets are stored only as SHA-256 hashes and never logged; the server binds `127.0.0.1` unless told
  otherwise. A new route keeps these checks and gets a test in `crates/waypoint-server/tests/api.rs`.
- **Security of the shell**: the CSP of `tauri.conf.json` allows no remote origin; markdown is
  rendered without raw HTML; links open only for `http`, `https` and `mailto`. A new capability in
  `capabilities/default.json` needs a reason.
- **Scope**: an idea outside the cadrage goes to `docs/ideas.md`; a technical decision not covered
  goes to a short ADR in `docs/adr/`.

## Conventions

- Code, comments, commits and repository documentation in English. The interface speaks English and
  French: every text the person reads has an entry in both languages in
  `apps/desktop/src/i18n/messages/`, French with its accents.
- What only a model reads (tool descriptions, prompts) is written once, in English.
- Every source file starts with the license header, before the `//!` of a Rust module:

  ```rust
  // Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
  // SPDX-License-Identifier: AGPL-3.0-or-later
  ```

- A comment says why, not what. Each Rust module opens with a one-sentence `//!`.
- Rust: edition 2024, `rustfmt` at 120 columns, `clippy` without a warning.
- TypeScript: `import type` for types, `@/` alias for `apps/desktop/src`, modules in kebab-case,
  components in PascalCase, booleans prefixed with `is` / `has` / `can`.
- `apps/desktop/src/components/ui/` comes from shadcn: added with its tool, not retouched by hand.
- Plain ASCII punctuation only (the standard dash `-`), no emoji anywhere.
- No new dependency without a real need; `Cargo.lock` and `pnpm-lock.yaml` are committed.

## Git

- Conventional commits, ticket at the end of the subject: `type(scope): description, WPT-4`.
- Subject of 80 characters at most, saying what the change brings.
- Usual scopes: `core`, `store`, `mcp`, `cli`, `export`, `server`, `desktop`, `web`, `client`, `contract`, `repo`, `ci`.
- One logical change per commit. Branches: `{type}/{ticket}/{name}`.
- Every commit is signed off (`git commit -s`): see [CONTRIBUTING.md](CONTRIBUTING.md).
