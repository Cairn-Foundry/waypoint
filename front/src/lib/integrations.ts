// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The commands that plug an MCP client into Waypoint, shown by the first run and the settings.

/** The command any MCP client runs: the server speaks over standard input and output. */
export const MCP_COMMAND = 'waypoint mcp';

export const MCP_JSON = JSON.stringify({ mcpServers: { waypoint: { command: 'waypoint', args: ['mcp'] } } }, null, 2);

/** The commands that connect an MCP client to a server, for the origin the page is served from. */
export function serverCommands(origin: string) {
  return {
    profile: [`waypoint profile add team ${origin}`, 'waypoint mcp --profile team'],
    direct: `${origin}/mcp`,
  };
}
