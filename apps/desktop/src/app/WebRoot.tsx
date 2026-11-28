// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The start served by waypoint-server: same origin, the session cookie, a sign-in screen when it is
// missing or revoked.

import { createClient, WaypointError } from '@waypoint/client';
import { httpTransport, login, logout, me, type HttpOptions } from '@waypoint/client/http';
import { useCallback, useEffect, useMemo, useState } from 'react';

import type { Session } from '@/lib/session';
import { LoginView } from '@/views/LoginView';

import { App, queryClient } from './App';

type WebState = { step: 'checking' } | { step: 'signed-out' } | { step: 'signed-in'; handle: string; isAdmin: boolean };

/** Asks the server who the cookie belongs to; a 401 at any later call signs the page out. */
function useWebSession() {
  const [state, setState] = useState<WebState>({ step: 'checking' });
  const signedOut = useCallback(() => {
    queryClient.clear();
    setState({ step: 'signed-out' });
  }, []);
  const http = useMemo<HttpOptions>(() => ({ baseUrl: '', onUnauthorized: signedOut }), [signedOut]);
  const client = useMemo(() => createClient(httpTransport(http)), [http]);

  const check = useCallback(async () => {
    try {
      const who = await me({ baseUrl: '' });
      setState({ step: 'signed-in', handle: who.handle, isAdmin: who.is_admin });
    } catch (error) {
      if (!(error instanceof WaypointError) || error.code !== 'unauthorized') console.error(error);
      setState({ step: 'signed-out' });
    }
  }, []);
  useEffect(() => {
    void check();
  }, [check]);

  const session = useMemo<Session | null>(
    () =>
      state.step === 'signed-in'
        ? {
            mode: 'web',
            handle: state.handle,
            isAdmin: state.isAdmin,
            http,
            signOut: async () => {
              await logout(http).catch(() => undefined);
              signedOut();
            },
          }
        : null,
    [state, http, signedOut],
  );

  return { isChecking: state.step === 'checking', session, client, check };
}

export function WebRoot() {
  const { isChecking, session, client, check } = useWebSession();
  if (isChecking) return null;
  if (!session) return <LoginView signIn={(handle, password) => login({ baseUrl: '' }, handle, password)} onSignedIn={() => void check()} />;
  return <App client={client} session={session} />;
}
