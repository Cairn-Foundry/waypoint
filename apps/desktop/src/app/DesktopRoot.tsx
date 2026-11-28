// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The start in the desktop shell: the local workspace, or a remote profile carried by the shell.

import { createClient } from '@waypoint/client';
import { remoteTransport } from '@waypoint/client/tauri';
import { useEffect, useState } from 'react';

import { defaultClient } from '@/lib/client';
import { activeProfile, profiles, shell } from '@/lib/shell';

import { App, type Start } from './App';

/**
 * The profile named by `WAYPOINT_PROFILE`, else the one chosen last, if it still exists; else the
 * local workspace.
 */
async function desktopStart(): Promise<Start> {
  const info = await shell.appInfo().catch(() => null);
  const name = info?.start_profile ?? activeProfile();
  if (name) {
    const profile = (await profiles.list().catch(() => [])).find((p) => p.name === name);
    if (profile) {
      return {
        client: createClient(remoteTransport(profile.name)),
        session: { mode: 'remote', profile: profile.name, url: profile.url },
      };
    }
  }
  return { client: defaultClient(), session: { mode: 'desktop' } };
}

export function DesktopRoot() {
  const [start, setStart] = useState<Start | null>(null);
  useEffect(() => {
    void desktopStart().then(setStart);
  }, []);
  return start ? <App client={start.client} session={start.session} /> : null;
}
