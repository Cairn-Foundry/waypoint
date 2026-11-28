# Security policy

## Supported versions

Only the latest release of Waypoint receives security fixes.

## Reporting a vulnerability

Please report a vulnerability privately, through
[GitHub security advisories](https://github.com/Cairn-Foundry/waypoint/security/advisories/new),
not in a public issue. Describe the problem, the version, and the steps to reproduce it. You will get
an answer within a week; a fix is released as soon as it is ready, and you are credited unless you
ask otherwise.

## What Waypoint protects

- The workspace is a local SQLite file, readable by its owner only (`0600` on Unix). Waypoint opens
  no network port and sends nothing over the network.
- The MCP server speaks on stdio only, to the process that started it. Every write is attributed to
  the actor of the client; an MCP client can neither delete nor change the configuration, and can
  never act as the local human.
- The desktop window loads only the files it ships: its content security policy allows no remote
  origin, markdown is rendered without raw HTML, and only `http`, `https` and `mailto` links open,
  in the system browser.
- Links stored in tickets are restricted to `http` and `https`.
- The server (`waypoint-server`) requires a credential on every route but its health check and
  sign-in, hashes passwords with argon2, stores session and token secrets only as SHA-256 hashes,
  refuses cross-site writes riding the session cookie, slows down repeated failed sign-ins, and binds
  to `127.0.0.1` unless told otherwise: put it behind a TLS proxy to share it.
