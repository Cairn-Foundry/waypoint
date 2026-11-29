// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The start served by waypoint-server: same origin, the session cookie, a sign-in screen when it is
// missing or revoked, a retry when the server does not answer.

import { createClient, WaypointError } from '@waypoint/client';
import { httpTransport, login, logout, me, type HttpOptions } from '@waypoint/client/http';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Logo } from '@/components/Logo';
import { useAppearance } from '@/components/Preferences';
import { Button } from '@/components/ui/button';

import type { Session } from '@/lib/session';
import { LoginView } from '@/views/LoginView';

import { App, queryClient } from './App';

type WebState =
  | { step: 'checking' }
  | { step: 'signed-out' }
  | { step: 'unreachable' }
  | { step: 'signed-in'; handle: string; isAdmin: boolean };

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
      // Only a 401 means no session: a network failure or a 5xx keeps the cookie, worth a retry.
      if (error instanceof WaypointError && error.code === 'unauthorized') {
        setState({ step: 'signed-out' });
        return;
      }
      console.error(error);
      setState({ step: 'unreachable' });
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

  return { isChecking: state.step === 'checking', isUnreachable: state.step === 'unreachable', session, client, check };
}

function Unreachable({ onRetry }: { onRetry: () => void }) {
  const { t } = useTranslation();
  useAppearance('system', 'system');
  return (
    <main className="grid min-h-screen place-items-center bg-background px-4">
      <div className="flex w-full max-w-[360px] flex-col items-start gap-4 rounded-xl border bg-card p-7 shadow-sm">
        <Logo size={32} />
        <p role="alert" className="m-0 text-[13px] text-muted-foreground">
          {t('login.unreachable')}
        </p>
        <Button type="button" onClick={onRetry}>
          {t('login.retry')}
        </Button>
      </div>
    </main>
  );
}

export function WebRoot() {
  const { isChecking, isUnreachable, session, client, check } = useWebSession();
  if (isChecking) return null;
  if (isUnreachable) return <Unreachable onRetry={() => void check()} />;
  if (!session) return <LoginView signIn={(handle, password) => login({ baseUrl: '' }, handle, password)} onSignedIn={() => void check()} />;
  return <App client={client} session={session} />;
}
