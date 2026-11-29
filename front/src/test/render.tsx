// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Renders a piece of the interface with what the application gives it: the client, the cache, a router.

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider, createMemoryHistory, createRootRoute, createRouter } from '@tanstack/react-router';
import { render } from '@testing-library/react';
import type { WaypointClient } from '@waypoint/client';

import { StatusGateProvider } from '@/components/StatusGate';
import { ClientContext } from '@/lib/client';

export function renderWithApp(ui: React.ReactNode, client: WaypointClient, path = '/') {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const rootRoute = createRootRoute({ component: () => <StatusGateProvider>{ui}</StatusGateProvider> });
  const router = createRouter({ routeTree: rootRoute, history: createMemoryHistory({ initialEntries: [path] }) });
  const rendered = render(
    <ClientContext.Provider value={client}>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </ClientContext.Provider>,
  );
  return { ...rendered, router, queryClient };
}
