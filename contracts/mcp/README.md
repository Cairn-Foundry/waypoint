# MCP contract

The public contract of the Waypoint MCP server (`waypoint mcp`, stdio transport). Every file here is
**generated** from the Rust types of `crates/waypoint-mcp` by its tests: do not edit them by hand.

| File | Content |
| --- | --- |
| `tools/<name>.json` | One tool: name, description, input schema and output schema (`structuredContent`) |
| `error.schema.json` | The body of a failed call (`isError: true`), with its stable `code` |
| `prompts.json` | The prompts the server exposes and their arguments |
| `server.json` | The server name and the MCP protocol versions it negotiates |

After a deliberate change to a tool:

```sh
WAYPOINT_UPDATE_CONTRACT=1 cargo test -p waypoint-mcp --test contract
```

## Versioning

The contract follows semantic versioning, with the version of the Waypoint release that ships it.

- **Patch**: descriptions reworded, bugs fixed, no schema change.
- **Minor**: a new tool, a new optional input field, a new output field, a new error code.
- **Major**: a tool removed or renamed, a field removed, renamed or made required, a type changed, an
  error code that changes meaning.

A client that ignores unknown output fields keeps working across minor versions.

## Error codes

`not_found`, `validation_failed` (with `fields`), `dor_not_met` (with `rules`), `not_ready`, `blocked`,
`already_claimed`, `conflict`, `forbidden`, `unauthorized`, `internal`.
