// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The commands that plug an MCP client into Waypoint, shown by the first run and the settings.

export const MCP_COMMAND = 'claude mcp add waypoint -- waypoint mcp';

export const MCP_JSON = JSON.stringify({ mcpServers: { waypoint: { command: 'waypoint', args: ['mcp'] } } }, null, 2);

/** The commands that connect an MCP client to a server, for the origin the page is served from. */
export function serverCommands(origin: string) {
  return {
    profile: [`waypoint profile add team ${origin}`, 'claude mcp add waypoint-team -- waypoint mcp --profile team'],
    direct: `${origin}/mcp`,
  };
}
