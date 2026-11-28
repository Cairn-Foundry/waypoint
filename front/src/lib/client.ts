// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The client of the application. The front never imports @tauri-apps/api for data: it goes through
// WaypointClient, so a remote profile only swaps the transport.

import { createClient, type WaypointClient } from '@waypoint/client';
import { tauriTransport } from '@waypoint/client/tauri';
import { createContext, useContext } from 'react';

export const ClientContext = createContext<WaypointClient | null>(null);

export function defaultClient(): WaypointClient {
  return createClient(tauriTransport());
}

export function useClient(): WaypointClient {
  const client = useContext(ClientContext);
  if (!client) throw new Error('useClient outside of ClientContext');
  return client;
}
