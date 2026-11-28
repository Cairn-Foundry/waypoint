// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The transport of the desktop application: Tauri IPC to the shell, which calls the core in process.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { ActivityEvent } from './contract';
import { WaypointError, isErrorBody, type Transport, type Unsubscribe } from './index';

/** The event the shell emits when the workspace changed, from this process or another one. */
export const ACTIVITY_EVENT = 'waypoint://activity';

export function tauriTransport(): Transport {
  return {
    async call(method, params) {
      try {
        return await invoke('rpc', { method, params });
      } catch (error) {
        if (isErrorBody(error)) throw new WaypointError(error);
        throw new WaypointError({ code: 'internal', message: String(error) });
      }
    },
    subscribe(onChange): Unsubscribe {
      let stop: (() => void) | null = null;
      let isClosed = false;
      void listen<ActivityEvent[]>(ACTIVITY_EVENT, (event) => onChange(event.payload)).then((unlisten) => {
        if (isClosed) unlisten();
        else stop = unlisten;
      });
      return () => {
        isClosed = true;
        stop?.();
      };
    },
  };
}

/** How often a remote profile asks its server for new activity. */
const REMOTE_POLL_MS = 2_000;

/**
 * The transport of a remote profile in the desktop application: the shell carries each call to the
 * server with the token it keeps, so the page never holds a credential nor talks to a remote origin.
 */
export function remoteTransport(profile: string, pollMs = REMOTE_POLL_MS): Transport {
  const call = async (method: string, params: Record<string, unknown>) => {
    try {
      return await invoke('remote_rpc', { profile, method, params });
    } catch (error) {
      if (isErrorBody(error)) throw new WaypointError(error);
      throw new WaypointError({ code: 'internal', message: String(error) });
    }
  };
  return {
    call,
    subscribe(onChange): Unsubscribe {
      let after: number | null = null;
      let timer: ReturnType<typeof setTimeout> | null = null;
      let isClosed = false;
      const tick = async () => {
        try {
          if (after === null) {
            after = (await call('last_activity_id', {})) as number;
          } else {
            const events = (await call('activity_since', { after, limit: 500 })) as ActivityEvent[];
            const tail = events.at(-1);
            if (tail) {
              after = tail.id;
              onChange(events);
            }
          }
        } catch {
          // The server is away for a moment: the next tick tries again.
        }
        if (!isClosed) timer = setTimeout(() => void tick(), pollMs);
      };
      void tick();
      return () => {
        isClosed = true;
        if (timer) clearTimeout(timer);
      };
    },
  };
}
