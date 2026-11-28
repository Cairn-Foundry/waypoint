# Architecture decision records

Short records of the technical decisions the cadrage did not settle, or settled differently. Each
one says the context, the decision and its consequences. A record is never rewritten: a new one
supersedes it.

| Record | Decision |
| --- | --- |
| [0001](0001-rusqlite-store.md) | The SQLite store uses rusqlite, synchronous, behind the `Store` trait |
| [0002](0002-hand-rolled-mcp.md) | The MCP server speaks JSON-RPC itself instead of depending on an SDK |
| [0003](0003-single-rpc-door.md) | One `rpc` door into the core for the shell and the server |
| [0004](0004-activity-sequence.md) | Activity entries carry an increasing integer id |
| [0005](0005-inbox-keys.md) | Tickets without project are numbered `INBOX-n` from a global sequence |
| [0006](0006-server-credentials.md) | The server keeps passwords, sessions and tokens in its own `auth.db` |
