# 0006 - The server keeps its credentials in its own `auth.db`

## Context

The v2 server has members who sign in with a password, sessions for the web front and the desktop,
and personal access tokens for MCP clients. Members are human actors of the workspace, so the
history of a ticket names them like any actor. The workspace file is exported, copied and backed
up; the desktop application opens the same kind of file and has no use for passwords.

## Decision

The server keeps the credentials in a second SQLite file, `<data>/auth.db`, owned by the
`waypoint-server` crate: `user` (the actor id, the handle, the argon2 hash of the password, the
admin flag, the disabled date), `session` and `token`. Session and token secrets are 32 random bytes
(`wps_` and `wpt_` prefixes); only their SHA-256 hash is stored, looked up by hash and compared in
constant time. A token is shown once, when it is created.

The workspace schema does not change: a member is an ordinary human actor
(`Workspace::create_human`), and a disabled member keeps its actor and its history.

## Consequences

- A workspace file never carries a secret: it can be exported, attached to an issue or opened by the
  desktop application without leaking a password hash or a token.
- The server backs both files up every day (`backups/waypoint-<date>.db` and `backups/auth-<date>.db`);
  restoring a server means restoring both.
- The core and the store stay free of authentication; a Postgres store later does not have to carry it.
