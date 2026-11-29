// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Where the front runs: inside the desktop shell on the local workspace or on a remote profile, or
// served by waypoint-server to a signed-in member. The web session rides the HttpOnly cookie of the
// server, never a stored token. Views ask useCapabilities what they may offer rather than test a mode.

import type { HttpOptions } from '@waypoint/client/http';
import { createContext, useContext } from 'react';

export type Session =
  | { mode: 'desktop' }
  | { mode: 'remote'; profile: string; url: string; isAdmin: boolean }
  | { mode: 'web'; handle: string; isAdmin: boolean; http: HttpOptions; signOut: () => Promise<void> };

export const SessionContext = createContext<Session>({ mode: 'desktop' });

export function useSession(): Session {
  return useContext(SessionContext);
}

export interface Capabilities {
  /** Files, backups, the export and the global capture shortcut act on the workspace of this machine. */
  canUseLocalWorkspace: boolean;
  /** The shell keeps the remote profiles; the web version signs in and out instead. */
  canSwitchProfile: boolean;
  /** A member who is not an admin reads the configuration of the server without changing it. */
  isConfigReadOnly: boolean;
  /** Ends the session of the web version; null where there is no sign-in. */
  signOut: (() => Promise<void>) | null;
  /** Where the web front of this workspace answers, for a link a teammate can open; null on the local workspace. */
  webAddress: string | null;
  /**
   * The server the page signed in to itself, where a member manages their own personal access
   * tokens; null in the shell, whose agents run `waypoint mcp` instead.
   */
  serverHttp: HttpOptions | null;
  /**
   * The profile an MCP client of this machine names to reach the workspace shown, since a plain
   * `waypoint mcp` opens the local one; null on the local workspace and in the web version.
   */
  mcpProfile: string | null;
}

export function capabilitiesOf(session: Session): Capabilities {
  return {
    canUseLocalWorkspace: session.mode === 'desktop',
    canSwitchProfile: session.mode !== 'web',
    isConfigReadOnly: session.mode !== 'desktop' && !session.isAdmin,
    signOut: session.mode === 'web' ? session.signOut : null,
    webAddress:
      session.mode === 'web'
        ? `${globalThis.location.origin}${globalThis.location.pathname}`
        : session.mode === 'remote'
          ? `${session.url.replace(/\/+$/, '')}/`
          : null,
    serverHttp: session.mode === 'web' ? session.http : null,
    mcpProfile: session.mode === 'remote' ? session.profile : null,
  };
}

export function useCapabilities(): Capabilities {
  return capabilitiesOf(useSession());
}
