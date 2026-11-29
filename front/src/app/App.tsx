// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The application once its client and session are known, whichever root found them.

import { QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import type { WaypointClient } from '@waypoint/client';

import { Preferences } from '@/components/Preferences';
import { TooltipProvider } from '@/components/ui/tooltip';
import { ClientContext } from '@/lib/client';
import { showReadError } from '@/lib/errors';
import { SessionContext, type Session } from '@/lib/session';
import { router } from '@/router';

/** One cache for the page: the web root clears it when the session ends. A failed read says so. */
export const queryClient = new QueryClient({
  queryCache: new QueryCache({ onError: showReadError }),
  defaultOptions: { queries: { staleTime: 5_000, refetchOnWindowFocus: false, retry: 1 } },
});

export interface Start {
  client: WaypointClient;
  session: Session;
}

export function App({ client, session }: Start) {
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
