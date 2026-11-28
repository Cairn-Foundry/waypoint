// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Where the front runs: inside the desktop shell on the local workspace or on a remote profile, or
// served by waypoint-server to a signed-in member. The web session rides the HttpOnly cookie of the server, never a stored token.

import type { HttpOptions } from '@waypoint/client/http';
import { createContext, useContext } from 'react';

export type Session =
  | { mode: 'desktop' }
  | { mode: 'remote'; profile: string; url: string }
  | { mode: 'web'; handle: string; isAdmin: boolean; http: HttpOptions; signOut: () => Promise<void> };

export const SessionContext = createContext<Session>({ mode: 'desktop' });

export function useSession(): Session {
  return useContext(SessionContext);
}
