<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.png">
    <img alt="Waypoint: plan your projects in milestones and tickets, then hand them to any agent through MCP" src="docs/images/banner-light.png">
  </picture>
</p>

Waypoint, by Cairn Foundry, is a local desktop application for framing work: projects, milestones
(lots), tickets with acceptance criteria, a Definition of Ready, dependencies, and one overview of
every project. It is opinionated on purpose: one global configuration, six fixed status categories,
no per-project schemes, so the overview always means the same thing.

Everything Waypoint holds is reachable through an MCP server (`waypoint mcp`) that works even when the
application is closed. An agent can read a ticket, take it atomically, comment, check its criteria and
move it, with nothing else to help it. Waypoint itself embeds no AI: the help to break an idea down
comes from your own MCP client, through the `breakdown_project` and `refine_ticket` prompts.

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/demo-dark.webp">
    <img alt="Demo: an agent takes a ready ticket through MCP, checks its criteria, comments and moves it to review while the board follows" src="docs/images/demo-light.webp">
  </picture>
</p>

- **Local first.** One SQLite file per workspace, readable, yours. No account, no network.
- **Keyboard first.** A command palette (`Cmd K`), single-key shortcuts, a side panel instead of
  heavy pages.
- **Ready means ready.** A ticket only enters a ready status when it meets the Definition of Ready;
  taking it (`claim_ticket`) is one atomic statement, so two agents never take the same ticket.
- **Your data stays readable.** Deterministic markdown export, daily backups, a portable
  `waypoint.config.json`.

## In four steps

<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/story-dark.png">
    <img alt="Four steps: frame the work, wait until a ticket is ready, hand it to any agent, see who did what" src="docs/images/story-light.png">
  </picture>
</p>

## Install

Download the bundle of your system from the [releases](https://github.com/Cairn-Foundry/waypoint/releases):
a `.dmg` for macOS (Apple silicon or Intel), an `.AppImage` or `.deb` for Linux, an installer for
Windows.

The builds are not signed yet. On macOS, the first launch needs a right click on the application,
then **Open**; on Windows, SmartScreen asks for **More info**, then **Run anyway**.

The application ships the `waypoint` command line next to itself. Its path is shown in
**Settings > Integrations**; link it into your `PATH` to use it from a terminal:

```sh
# macOS
ln -s /Applications/Waypoint.app/Contents/MacOS/waypoint /usr/local/bin/waypoint
```

## Connect an agent

Any MCP client starts the server with one command, `waypoint mcp` (standard input and output). In
the configuration most clients read:

```json
{ "mcpServers": { "waypoint": { "command": "waypoint", "args": ["mcp"] } } }
```

Each client is recorded as an actor under its own name (`clientInfo.name`, or `--actor <handle>`),
and every change it makes is attributed to it in the activity of the ticket.

| Tools | |
| --- | --- |
| Read | `get_overview`, `get_configuration`, `list_projects`, `get_project`, `list_tickets`, `get_ticket` |
| Write | `capture`, `create_project`, `create_milestone`, `create_tickets`, `update_ticket`, `set_status`, `claim_ticket`, `release_ticket`, `add_comment`, `set_checklist_item`, `add_link` |
| Prompts | `breakdown_project` (an idea into milestones and tickets), `refine_ticket` (a draft until it meets the DoR) |

Nothing is deleted through MCP: only a person deletes, from the application. The schemas of every
tool are published in [`crates/waypoint-mcp/contract`](crates/waypoint-mcp/contract) and follow
semantic versioning.

## Command line

```text
waypoint mcp [--actor <handle>]                  Serve MCP on stdio (works with the app closed)
waypoint export [--project KEY] [--include-archived] <dir>
                                                 Write a markdown export into <dir>/waypoint-export
waypoint backup                                  Write a backup of the workspace now
waypoint doctor                                  Check the workspace and list its backups
waypoint doctor --restore <backup-file> --yes    Replace the workspace with a backup
waypoint mcp --profile <name>                    Serve MCP on stdio for a server profile
waypoint profile add <name> <url> --handle <handle>
                                                 Sign in to a server (password from WAYPOINT_PASSWORD
                                                 or stdin): for the application and MCP
waypoint profile add <name> <url> [--token]      An agent profile, MCP only (personal access token
                                                 from WAYPOINT_TOKEN or stdin)
waypoint profile list | remove <name>
```

## Share it with a team

`waypoint-server` serves one workspace to several people: the web version of the interface, the same
operations over an authenticated HTTP API, live updates over a WebSocket, and MCP over HTTP with
personal access tokens. It runs from one Docker image:

```sh
docker build -t waypoint-server -f deploy/Dockerfile .
docker run -d --name waypoint -p 127.0.0.1:8470:8470 -v waypoint-data:/data waypoint-server
docker exec -it waypoint waypoint-server user add sam --name "Sam Example" --admin
```

An agent connects through a profile of the local command line:
`waypoint profile add team https://waypoint.example.com --handle sam` (or `--token` for a personal
access token), then `waypoint mcp --profile team`; a signed-in profile opens in the application too.
HTTPS, members, backups and upgrades are in [deploy/README.md](deploy/README.md).

## Where the data lives

| System | Workspace |
| --- | --- |
| macOS | `~/Library/Application Support/com.bonneton-dev.cairn-foundry.waypoint/waypoint.db` |
| Linux | `$XDG_DATA_HOME/com.bonneton-dev.cairn-foundry.waypoint/waypoint.db` (`~/.local/share/...`) |
| Windows | `%APPDATA%\com.bonneton-dev.cairn-foundry.waypoint\waypoint.db` |

`WAYPOINT_DB` points the application and the command line at another file. A backup is written
every day (`VACUUM INTO`) into `backups/` next to the workspace; the seven most recent are kept.

## How it works

| Concept | |
| --- | --- |
| Project | A key of 2 to 6 capitals (`DEMO`), zero or more repositories, its own labels |
| Milestone | A deliverable increment: a goal, optional dates, a progress |
| Ticket | `DEMO-12`: a type, a status, a priority, a description in markdown, acceptance criteria, subtasks, dependencies, links, custom fields, assignees |
| Status | Renamable, in one of six fixed categories: triage, draft, ready, in progress, done, cancelled |
| Definition of Ready | The rules a ticket meets before ready: a project, a description, an acceptance criterion, a target repository, and the optional ones you turn on |
| Blocked | A flag, not a status: set by hand, or while a dependency is not closed. A dependency in progress with a merge request no longer blocks the start, so work can stack on its branch; the ticket still waits for it to be closed before it can be done |

The configuration is global and never per project: you can add a "Testing" status in progress, a
custom field, a type with its description template, and every project gets it.

## Build from source

Requirements: stable Rust 1.90 or newer, Node 22.13 or newer with pnpm 12, and on Linux the
libraries Tauri builds against (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libxdo-dev
libssl-dev pkg-config`).

```sh
git clone https://github.com/Cairn-Foundry/waypoint.git && cd waypoint/front
pnpm install
pnpm dev                 # the application, with the front hot-reloaded
pnpm build               # the installable bundle of your system
cd ../crates && cargo run -p waypoint-cli -- mcp
```

Keep your real workspace out of experiments: `WAYPOINT_DB=/tmp/waypoint-try.db pnpm dev` (in `front/`).

The layout of the repository, the commands and the conventions are in [AGENTS.md](AGENTS.md); running
a shared server is described in [`deploy/README.md`](deploy/README.md).

## License

Waypoint is distributed under the GNU Affero General Public License v3.0, or any later version
(AGPL-3.0-or-later): see [LICENSE](LICENSE). The license covers the code, not the name or the logo:
see [TRADEMARK.md](TRADEMARK.md). Contributions are welcome under the terms of
[CONTRIBUTING.md](CONTRIBUTING.md).

Waypoint, by Cairn Foundry.
