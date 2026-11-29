// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider, createMemoryHistory, createRootRoute, createRoute, createRouter } from '@tanstack/react-router';
import { act, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { StatusGateProvider } from '@/components/StatusGate';
import { ClientContext } from '@/lib/client';
import { createFakeClient, fullTicket } from '@/test/fake-client';
import { TicketPageView } from '@/views/TicketPageView';

function renderPage(getTicket: (key: string) => Promise<ReturnType<typeof fullTicket>>) {
  const { client } = createFakeClient({ getTicket });
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const rootRoute = createRootRoute();
  const ticketRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: 'tickets/$key',
    component: () => (
      <StatusGateProvider>
        <TicketPageView />
      </StatusGateProvider>
    ),
  });
  const router = createRouter({
    routeTree: rootRoute.addChildren([ticketRoute]),
    history: createMemoryHistory({ initialEntries: ['/tickets/DEMO-1'] }),
  });
  render(
    <ClientContext.Provider value={client}>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </ClientContext.Provider>,
  );
  return queryClient;
}

describe('TicketPageView', () => {
  it('keeps a loaded ticket on screen when a refetch fails', async () => {
    let isFailing = false;
    const queryClient = renderPage(async (key) => {
      if (isFailing) throw new Error('server unreachable');
      return fullTicket({ key });
    });
    expect(await screen.findByRole('navigation', { name: 'Where this ticket lives' })).toBeTruthy();
    isFailing = true;
    await act(() => queryClient.refetchQueries({ queryKey: ['ticket', 'DEMO-1'] }));
    expect(screen.queryByText('This ticket does not exist or is in the trash.')).toBeNull();
    expect(screen.getByRole('navigation', { name: 'Where this ticket lives' })).toBeTruthy();
  });

  it('says the ticket is not found when it was never read', async () => {
    renderPage(async () => {
      throw new Error('not found');
    });
    expect(await screen.findByText('This ticket does not exist or is in the trash.')).toBeTruthy();
  });
});
