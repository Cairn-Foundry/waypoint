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
