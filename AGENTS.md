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
  and the web build of the front (see [deploy/README.md](deploy/README.md));
- the **desktop shell** (`crates/waypoint-desktop`): one `rpc` command into the core, the watch of
  `PRAGMA data_version`, the quick capture window and its global shortcut;
- the **front** (`front/src`): React 19, TypeScript strict, Vite, Tailwind 4, shadcn/ui,
  TanStack Query and Router, which reaches the core only through **`WaypointClient`**
  (`front/client`).

The root holds only the project documents and one directory per role: `crates/` is the Cargo
workspace (`cargo` from there, the desktop crate included), `front/` the pnpm workspace (`pnpm` from
there, the client package in `front/client`), `deploy/` the server image and its companions,
`docs/` the images of the README, `.github/` the CI.

## Where things live

| Path | Content |
| --- | --- |
| `crates/waypoint-api/src/lib.rs` | The data transfer types: the only description of the contract |
| `crates/waypoint-core/src/rules/` | Pure rules: keys, Definition of Ready, blocking, cycles, stagnation, field values, fractional positions |
| `crates/waypoint-core/src/service/` | One module per aggregate: config, projects, milestones, tickets, actors, views (read models); the large ones are folders split by concern |
| `crates/waypoint-core/src/store.rs` | The rows and the `Store` / `Tx` traits a backend implements |
| `crates/waypoint-core/src/rpc.rs` | The table of operations: method name, access (member or admin) and JSON params to a core call |
| `crates/waypoint-store-sqlite/src/schema.rs` | The schema, as an ordered list of migrations |
| `crates/waypoint-store-sqlite/src/tests/` | The rules run against a real SQLite workspace, one file per topic, concurrent claims included |
| `crates/waypoint-mcp/` | The MCP server: tools (`tools/mod.rs` declares them, `tools/run.rs` runs them), prompts, JSON-RPC over stdio |
| `crates/waypoint-server/src/lib.rs` | The router (every route in one place), the state and the configuration |
| `crates/waypoint-server/src/extract.rs` | The credential of a request, the CSRF and same-origin checks of the cookie |
| `crates/waypoint-server/src/routes/` | The handlers: session, tokens, the rpc and MCP doors, events, web front and headers |
| `crates/waypoint-server/src/auth.rs` | `auth.db`: password hashes, sessions, personal access tokens |
| `crates/waypoint-cli/src/remote.rs` | Server profiles and the stdio-to-HTTP MCP bridge |
| `crates/waypoint-desktop/src/` | The shell: `state`, `workspace` (rpc and file commands), `capture`, `watch`, `remote`, `cli` |
| `front/client/src/http.ts` | The HTTP transport of `WaypointClient`, for a server |
| `deploy/` | The server image (`Dockerfile`), compose with TLS, a hardened systemd unit |
| `crates/waypoint-mcp/contract/` | The generated MCP contract (do not edit by hand) |
| `front/client/src/contract.ts` | The generated TypeScript twin of `waypoint-api` (do not edit by hand) |
| `front/client/src/index.ts` | `WaypointClient`, one typed method per core operation, over a `Transport` |
| `front/src/app/` | The start: `App` (providers, the one `QueryClient`), `DesktopRoot` (local or remote profile), `WebRoot` (sign-in) |
| `front/src/lib/` | Front plumbing: `queries` (every query key and hook), `shell` (the only door to Tauri), `session` (`useCapabilities`), `hooks`, `dates`, `errors` |
| `front/src/views/` | One view per screen: home, inbox, roadmap, project (board, list, lots, settings), ticket, settings |
| `front/src/components/` | Shared components (`ConfirmDialog`, `CopyButton`, `sidebar/`, `palette/`, `ticket/`); `ui/` is generated shadcn |
| `front/src/i18n/messages/` | The texts of the interface, one file per area, English and French |
| `deploy/README.md` | Running the shared server: install, TLS, members, tokens, backups, HTTP API |

## Commands

```sh
cd front
pnpm install
pnpm lint && pnpm typecheck && pnpm test        # front and client
pnpm web:build                                  # the front alone, as the CI does

cd ../crates
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test

# Desktop shell, outside the default members (needs the webview libraries on Linux)
cargo clippy -p waypoint-desktop --all-targets -- -D warnings
cd ../front && pnpm dev                         # the application, front hot-reloaded

# The server image, built from the root of the repository
docker build -t waypoint-server -f deploy/Dockerfile .
```

To run the front in a plain browser (a screenshot, a browser automation tool), serve a seeded
throwaway workspace with the server and point the development front at it:

```sh
cd crates
cargo run -p waypoint-store-sqlite --example seed -- /tmp/waypoint-demo/waypoint.db 6 30
WAYPOINT_PASSWORD=demo-password cargo run -p waypoint-server -- user add sam --name "Sam Example" --admin --data /tmp/waypoint-demo
cargo run -p waypoint-server -- serve --data /tmp/waypoint-demo
cd ../front && WAYPOINT_SERVER=http://127.0.0.1:8470 pnpm web:dev
```

A single test: `cargo test -p waypoint-store-sqlite <name>` in `crates/`, or `pnpm exec vitest run <file>`
in `front/` (in `front/client` for a client test).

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
  cd crates && WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-api    # writes front/client/src/contract.ts
  cd ../front && pnpm typecheck
  ```

- After a change to an MCP tool: `WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-mcp --test contract`
  in `crates/` (it writes `crates/waypoint-mcp/contract/`), and follow the versioning rules of
  [`crates/waypoint-mcp/contract/README.md`](crates/waypoint-mcp/contract/README.md).

## Adding an operation

One operation of the core, from the rule to the screen:

1. **Types**, if the input or the answer is new: in `crates/waypoint-api`, then regenerate the
   TypeScript contract (see above).
2. **The rule**: a method on `Workspace` in the matching module of `crates/waypoint-core/src/service/`.
   A mutation runs in `self.write(|tx| ...)`, writes its activity with `self.log(tx, ctx, ...)` in that
   same transaction, and calls `require_human` when only a person may do it.
3. **The door**: one line in the `operations!` table of `crates/waypoint-core/src/rpc.rs`, with its
   access (`Member`, or `Admin` for what every member shares: configuration, names, trash), its method
   name and how its params map onto the call. Params that are not an api type get a small
   `#[derive(Deserialize)]` struct at the top of that file. The desktop `rpc` command and the server
   route `/api/rpc/{method}` (with its admin check) read the table: nothing to add there.
4. **The test**: in the matching file of `crates/waypoint-store-sqlite/src/tests/`, against a real
   workspace; the refusals too.
5. **The client**: one typed method in `front/client/src/index.ts`, calling the same method name.
6. **For agents**, only if a model should do it (never a deletion or a configuration change): an
   input struct and a `tool!` entry in `crates/waypoint-mcp/src/tools/mod.rs`, its handler of the same
   name in `tools/run.rs`, then regenerate the MCP contract and follow its versioning rules.

## Changing the front

The paths below are under `front/src/`.

- **A screen**: a view in `views/` (its parts in `views/<area>/`), a route in `router.tsx`, a link in
  `components/sidebar/use-sidebar.ts` or an entry in `components/palette/entries.ts` if it needs one.
  A project tab is one more name in `views/project/tabs.ts`; a settings section one more in
  `views/settings/sections.ts` and in `SECTION_VIEWS` of `SettingsView.tsx`.
- **A read**: a method on `WaypointClient` if the core call is new, then a key in `keys` and a
  `use...` hook in `lib/queries.ts`. Nothing else: `useAction` refreshes every read after a write,
  the activity stream after a write of the MCP or the CLI (the configuration only when one of its
  entities changed).
- **A write**: `useAction((client, ...args) => client.method(...))`; a refusal toasts on its own.
  An irreversible one asks through `ConfirmDialog`; any other failure goes to `showError`.
- **A text**: the same key in `en` and `fr` of the area file in `i18n/messages/`; a new area is
  registered in `messages/index.ts`.
- **The shell or the session**: through `lib/shell.ts` (ESLint refuses `@tauri-apps` anywhere else)
  and `useCapabilities()`, never a test of `session.mode` in a view.
- **A keyboard shortcut**: `useWindowKeydown`, guarded by `isTyping`; the global ones live in
  `components/use-global-shortcuts.ts`.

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

## Conventions

- Code, comments, commits and repository documentation in English. The interface speaks English and
  French: every text the person reads has an entry in both languages in
  `front/src/i18n/messages/`, French with its accents.
- What only a model reads (tool descriptions, prompts) is written once, in English.
- Every source file starts with the license header, before the `//!` of a Rust module:

  ```rust
  // Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
  // SPDX-License-Identifier: AGPL-3.0-or-later
  ```

- A comment says why, not what. Each Rust module opens with a one-sentence `//!`.
- Rust: edition 2024, `rustfmt` at 120 columns, `clippy` without a warning.
- TypeScript: `import type` for types, `@/` alias for `front/src`, modules in kebab-case,
  components in PascalCase, booleans prefixed with `is` / `has` / `can`.
- `front/src/components/ui/` comes from shadcn: added with its tool, not retouched by hand.
- Plain ASCII punctuation only (the standard dash `-`), no emoji anywhere.
- No new dependency without a real need; `crates/Cargo.lock` and `front/pnpm-lock.yaml` are committed.

## Git

- Conventional commits, ticket at the end of the subject: `type(scope): description, WPT-4`.
- Subject of 80 characters at most, saying what the change brings.
- Usual scopes: `core`, `store`, `mcp`, `cli`, `export`, `server`, `desktop`, `web`, `client`, `contract`, `repo`, `ci`.
- One logical change per commit. Branches: `{type}/{ticket}/{name}`.
- Every commit is signed off (`git commit -s`): see [CONTRIBUTING.md](CONTRIBUTING.md).
