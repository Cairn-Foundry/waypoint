// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The commands that plug an MCP client into Waypoint, shown by the first run and the settings.

/**
 * The command any MCP client runs: the server speaks over standard input and output. It opens the
 * local workspace, or the server of a remote profile when one is named.
 */
export function mcpCommand(profile: string | null): string {
  return ['waypoint', ...mcpArgs(profile)].join(' ');
}

/** The same command, as the JSON configuration of an MCP client. */
export function mcpJson(profile: string | null): string {
  return JSON.stringify({ mcpServers: { waypoint: { command: 'waypoint', args: mcpArgs(profile) } } }, null, 2);
}

function mcpArgs(profile: string | null): string[] {
  return profile ? ['mcp', '--profile', profile] : ['mcp'];
}

/** The commands that connect an MCP client to a server, for the origin the page is served from. */
export function serverCommands(origin: string) {
  return {
    profile: [`waypoint profile add team ${origin}`, 'waypoint mcp --profile team'],
    direct: `${origin}/mcp`,
  };
}
