// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The start in the desktop shell: the local workspace, or a remote profile carried by the shell. A
// profile the server no longer opens (an agent token, an ended session) asks for a sign-in instead.

import { createClient, WaypointError } from '@waypoint/client';
import { remoteTransport } from '@waypoint/client/tauri';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { defaultClient } from '@/lib/client';
import { activeProfile, isFirstStart, profiles, shell, switchProfile, type ProfileInfo } from '@/lib/shell';
import { LoginView } from '@/views/LoginView';

import { App, queryClient, type Start } from './App';

type SignInReason = 'agent-only' | 'expired';

type DesktopState =
  | { step: 'starting' }
  | { step: 'open'; start: Start }
  | { step: 'sign-in'; profile: ProfileInfo; reason: SignInReason };

/**
 * The profile named by `WAYPOINT_PROFILE` on the first start of the window, else the one chosen
 * last, if it still exists; else the local workspace. After a switch the page reloads: the choice
 * then wins over the variable, or "Back to the local workspace" would bring the profile back.
 */
async function desktopStart(onUnauthorized: (profile: ProfileInfo) => void): Promise<DesktopState> {
  const info = await shell.appInfo().catch(() => null);
  const startProfile = isFirstStart() ? info?.start_profile : null;
  const name = startProfile ?? activeProfile();
  if (name) {
    const profile = (await profiles.list().catch(() => [])).find((p) => p.name === name);
    if (profile && !profile.can_open) return { step: 'sign-in', profile, reason: 'agent-only' };
    if (profile) {
      // An unreachable server leaves the screens editable: it refuses what the member may not do.
      const member = await profiles.member(profile.name).catch((error: WaypointError) => error);
      if (member instanceof WaypointError && member.body.code === 'unauthorized') {
        return { step: 'sign-in', profile, reason: 'expired' };
      }
      const transport = remoteTransport(profile.name, { onUnauthorized: () => onUnauthorized(profile) });
      return {
        step: 'open',
        start: {
          client: createClient(transport),
          session: {
            mode: 'remote',
            profile: profile.name,
            url: profile.url,
            isAdmin: member instanceof WaypointError || member.is_admin,
          },
        },
      };
    }
  }
  return { step: 'open', start: { client: defaultClient(), session: { mode: 'desktop' } } };
}

export function DesktopRoot() {
  const [state, setState] = useState<DesktopState>({ step: 'starting' });
  useEffect(() => {
    const signInAgain = (profile: ProfileInfo) => {
      queryClient.clear();
      setState({ step: 'sign-in', profile, reason: 'expired' });
    };
    void desktopStart(signInAgain).then(setState);
  }, []);
  if (state.step === 'sign-in') return <ProfileSignIn profile={state.profile} reason={state.reason} />;
  return state.step === 'open' ? <App client={state.start.client} session={state.start.session} /> : null;
}

/** Signs a profile in again under its name, which replaces the token it held with a session. */
function ProfileSignIn({ profile, reason }: { profile: ProfileInfo; reason: SignInReason }) {
  const { t } = useTranslation();
  return (
    <LoginView
      title={t('profiles.signInTitle', { name: profile.name })}
      hint={reason === 'agent-only' ? t('profiles.agentOnlyStart') : t('profiles.expired')}
      signIn={(handle, password) => profiles.add(profile.name, profile.url, handle, password)}
      onSignedIn={() => switchProfile(profile.name)}
      secondary={{ label: t('profiles.backToLocal'), onClick: () => switchProfile(null) }}
    />
  );
}
