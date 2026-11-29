# Running a Waypoint server

`waypoint-server` shares one workspace with a team: the same core as the desktop application, an
authenticated HTTP API, the web version of the interface, and an MCP endpoint for agents. It keeps
two files in its data folder: `waypoint.db` (the workspace) and `auth.db` (passwords, sessions and
tokens).

The workspace file never carries a secret: it can be copied, exported or opened by the desktop
application as it is. `auth.db` holds the argon2 hash of each password and the SHA-256 hash of each
session and token (32 random bytes, `wps_` and `wpt_` prefixes), looked up by hash and compared in
constant time. A member is an ordinary human actor of the workspace: a disabled member keeps its
history.

## Install with Docker

```sh
git clone https://github.com/Cairn-Foundry/waypoint.git && cd waypoint
docker build -t waypoint-server -f deploy/Dockerfile .
docker run -d --name waypoint -p 127.0.0.1:8470:8470 -v waypoint-data:/data waypoint-server
```

Then create the first member, an admin (the password is asked twice, or read from
`WAYPOINT_PASSWORD`; it never goes on the command line):

```sh
docker exec -it waypoint waypoint-server user add sam --name "Sam Example" --admin
```

Open `http://localhost:8470` and sign in. Until a member exists, nobody can sign in.

## Put it behind HTTPS

The server speaks plain HTTP and expects a TLS proxy in front of it as soon as it leaves the
machine. [`deploy/docker-compose.yml`](docker-compose.yml) runs it behind Caddy, which
obtains the certificate by itself:

```sh
WAYPOINT_DOMAIN=waypoint.example.com docker compose -f deploy/docker-compose.yml up -d
docker compose -f deploy/docker-compose.yml exec waypoint waypoint-server user add sam --name "Sam Example" --admin
```

Set `WAYPOINT_PUBLIC_URL` to the public address (`https://waypoint.example.com`): the session cookie
is then marked `Secure`, and requests from that origin pass the CSRF checks.

## Without Docker

```sh
(cd crates && cargo build --release -p waypoint-server)
(cd front && pnpm install && pnpm web:build)
sudo install crates/target/release/waypoint-server /usr/local/bin/
sudo mkdir -p /usr/local/share/waypoint && sudo cp -r front/dist /usr/local/share/waypoint/web
sudo cp deploy/waypoint-server.service /etc/systemd/system/ && sudo systemctl enable --now waypoint-server
```

The unit runs the server as a dynamic user with a hardened sandbox and its data in
`/var/lib/waypoint`; its header shows how to add members as that user. [`deploy/Caddyfile`](Caddyfile)
is a ready TLS proxy (point its upstream at `127.0.0.1:8470`).

## Options

| Option | Environment | Default |
| --- | --- | --- |
| `--bind` | `WAYPOINT_BIND` | `127.0.0.1:8470` (`0.0.0.0:8470` in the image) |
| `--data` | `WAYPOINT_DATA` | `./waypoint-data` (`/data` in the image) |
| `--web` | `WAYPOINT_WEB` | none (the image ships the front in `/srv/waypoint/web`) |
| `--public-url` | `WAYPOINT_PUBLIC_URL` | none |
| | `WAYPOINT_LANGUAGE` | `en`: the language of the default statuses of a new workspace (`fr` or `en`) |

## Members

```sh
waypoint-server user add <handle> --name "<display name>" [--admin]
waypoint-server user list
waypoint-server user passwd <handle>     # signs every session out, revokes the tokens
waypoint-server user disable <handle>    # ends the sessions, revokes the tokens; the history stays
```

A handle is lower case letters, digits and dashes; a password has 10 characters at least. Five
failed sign-ins lock the handle and the address for a delay that doubles at each further failure.

## Connect agents and the command line

A profile of the local `waypoint` command holds the address of a server and one of two secrets:

- **a session**, signed in with your handle and password: `waypoint profile add team
  https://waypoint.example.com --handle sam` reads the password from `WAYPOINT_PASSWORD` or the
  standard input (without echo on a terminal), never from the command line, signs in once and keeps
  the session (`wps_...`), never the password. It serves MCP and opens in the desktop application. A
  session lasts 30 days, and ends when the password is reset or the member disabled: sign in again
  the same way, under the same name.
- **a personal access token** (`wpt_...`, shown once), created from the API (`POST /api/tokens`) or
  the settings of the interface: `waypoint profile add team https://waypoint.example.com --token`
  reads it from `WAYPOINT_TOKEN` or the standard input (`--token` is the default). It serves MCP
  only, which suits an agent that should never hold a password.

`waypoint profile list` shows the kind of each profile, never its secret. An MCP client then talks
to the server through the local command:

```sh
waypoint profile add team https://waypoint.example.com --handle sam
waypoint mcp --profile team                              # the command the MCP client runs
```

In the configuration most clients read:

```json
{ "mcpServers": { "waypoint-team": { "command": "waypoint", "args": ["mcp", "--profile", "team"] } } }
```

The desktop application opens the same workspace: **Servers...** in the menu at the bottom of the
navigation adds a profile (a name, the address, your handle and password) and switches to it: the
application signs in once and keeps the session, never the password. Profiles live in
`profiles.json` next to the local workspace (readable by its owner only), shared with the command
line; the session stays in the shell and the page never sees it.

`WAYPOINT_PROFILE=<name>` opens the application on that profile at start, the way
`waypoint mcp --profile <name>` serves it to an agent. A profile that holds a personal access token
shows as "agent only" in the application, which offers to sign it in: that replaces the token with a
session under the same name. When a session ends, the application asks to sign in again for that
profile, or to go back to the local workspace.

Each request of `waypoint mcp --profile` gives up after 30 seconds (10 to connect): a server that
stops answering gets the MCP client an error for that request, and the bridge goes on.

A personal access token opens `/mcp` only: the rest of the API (`/api/rpc`, the event stream, the
tokens themselves) needs a signed-in session, so a leaked agent token can neither delete nor change
the configuration. Every member works on every project, milestone and ticket. Only an administrator
(`--admin`) changes what all of them share: the statuses, types and custom fields, the settings, the
names of the actors, and the emptying of the trash (the `Admin` lines of
`crates/waypoint-core/src/rpc.rs`).

The client acts as the member who owns the token: its changes show under that member in the
activity. A client that speaks MCP over HTTP can use `https://waypoint.example.com/mcp` directly with
`Authorization: Bearer wpt_...`. Revoking the token (`DELETE /api/tokens/<id>`) cuts it off at once.

## Backups and upgrades

Every day the server copies both files into `<data>/backups/` (`waypoint-<date>.db`,
`auth-<date>.db`) and keeps the seven most recent. To restore, stop the server and copy a pair back
as `waypoint.db` and `auth.db`.

To upgrade, pull the new version, rebuild the image (or the binary) and restart: a workspace written
by an earlier version migrates on open; one written by a newer version is refused.

## HTTP API

| Route | |
| --- | --- |
| `GET /api/health` | No authentication |
| `POST /api/auth/login` | `{ handle, password }`: sets the session cookie and returns `{ actor, handle, is_admin }`; with `X-Waypoint-Session: token`, sets no cookie and adds the session as `token`, for a client that sends it as a bearer |
| `POST /api/auth/logout`, `GET /api/auth/me` | |
| `GET /api/tokens`, `POST /api/tokens` `{ name }`, `DELETE /api/tokens/<id>` | Personal access tokens of the caller |
| `POST /api/rpc/<method>` | A JSON body: the same operations as the desktop application; errors carry the stable codes of the core |
| `GET /api/events?after=<id>` | WebSocket: batches of activity events, resumed after the given id |
| `POST /mcp` | MCP over HTTP, JSON answers |

Every route but health and login requires `Authorization: Bearer <token>` or the session cookie. A
request authenticated by the cookie that changes something must carry `X-Waypoint-Request: 1` and,
when the browser sends one, an `Origin` of the server itself.
