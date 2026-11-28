# 0004 - Activity entries carry an increasing integer id

## Context

Every identifier of the domain is a UUID v7. The application must find the activity written by
other processes since the last entry it saw, cheaply, to refresh what changed.

## Decision

The `activity` table uses an `INTEGER PRIMARY KEY AUTOINCREMENT` id. A client keeps the last id it
saw and asks for the entries after it (`activity_since`). The shell watches `PRAGMA data_version`
every second and on focus, then emits the new entries to the front.

## Consequences

- Ordering and "what changed since" are one indexed range query.
- The v2 server can stream the same ids over WebSocket; a client that reconnects resumes from its
  last id.
