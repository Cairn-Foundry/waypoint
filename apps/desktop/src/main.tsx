// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import './index.css';
import './i18n';

import { createClient, WaypointError, type WaypointClient } from '@waypoint/client';
import { httpTransport, logout, me, type HttpOptions } from '@waypoint/client/http';
import { remoteTransport } from '@waypoint/client/tauri';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { StrictMode, useCallback, useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';

import { Preferences } from '@/components/Preferences';
import { TooltipProvider } from '@/components/ui/tooltip';
import { ClientContext, defaultClient } from '@/lib/client';
import { SessionContext, type Session } from '@/lib/session';
import { activeProfile, isDesktop, profiles, shell } from '@/lib/shell';
import { router } from '@/router';
import { LoginView } from '@/views/LoginView';

const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 5_000, refetchOnWindowFocus: false, retry: 1 } },
});

function App({ client, session }: { client: WaypointClient; session: Session }) {
  return (
    <SessionContext.Provider value={session}>
      <ClientContext.Provider value={client}>
        <QueryClientProvider client={queryClient}>
          <TooltipProvider delayDuration={400}>
            <Preferences />
            <RouterProvider router={router} />
          </TooltipProvider>
        </QueryClientProvider>
      </ClientContext.Provider>
    </SessionContext.Provider>
  );
}

type WebState = { step: 'checking' } | { step: 'signed-out' } | { step: 'signed-in'; handle: string; isAdmin: boolean };

/** Served by waypoint-server: same origin, the session cookie, a sign-in screen when it is missing. */
function WebRoot() {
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

  if (state.step === 'checking') return null;
  if (!session) return <LoginView http={{ baseUrl: '' }} onSignedIn={() => void check()} />;
  return <App client={client} session={session} />;
}

/**
 * In the shell: the profile named by `WAYPOINT_PROFILE`, else the one chosen last, if it still
 * exists; else the local workspace.
 */
async function desktopStart(): Promise<{ client: WaypointClient; session: Session }> {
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

function DesktopRoot() {
  const [start, setStart] = useState<{ client: WaypointClient; session: Session } | null>(null);
  useEffect(() => {
    void desktopStart().then(setStart);
  }, []);
  return start ? <App client={start.client} session={start.session} /> : null;
}

const root = document.getElementById('root');
if (root) {
  createRoot(root).render(
    <StrictMode>{isDesktop() ? <DesktopRoot /> : <WebRoot />}</StrictMode>,
  );
}
