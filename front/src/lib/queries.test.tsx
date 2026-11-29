// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, renderHook, waitFor } from '@testing-library/react';
import type { ActivityEvent, TicketFilter, TicketSummary } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { ClientContext } from '@/lib/client';
import { invalidateFor, keys, useTickets } from '@/lib/queries';
import { createFakeClient, tickets } from '@/test/fake-client';

function seeded() {
  const queryClient = new QueryClient();
  queryClient.setQueryData(keys.configuration, {});
  queryClient.setQueryData(keys.ticket('DEMO-1'), {});
  queryClient.setQueryData(keys.overview, {});
  const isStale = (key: readonly unknown[]) => queryClient.getQueryState(key)?.isInvalidated ?? false;
  return { queryClient, isStale };
}

const event = (entity_type: string) => ({ id: 1, entity_type }) as unknown as ActivityEvent;

describe('invalidateFor', () => {
  it('refreshes every read but the configuration after a ticket changed', () => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, [event('ticket')]);
    expect(isStale(keys.ticket('DEMO-1'))).toBe(true);
    expect(isStale(keys.overview)).toBe(true);
    expect(isStale(keys.configuration)).toBe(false);
  });

  it('refreshes the configuration when one of its entities changed', () => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, [event('status')]);
    expect(isStale(keys.configuration)).toBe(true);
  });

  // The entity types the core logs (Entity in crates/waypoint-core/src/service): only those of the
  // configuration reach the cached configuration.
  it.each(['status', 'ticket_type', 'custom_field', 'label', 'settings'])('refreshes the configuration after a %s change', (type) => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, [event(type)]);
    expect(isStale(keys.configuration)).toBe(true);
  });

  it.each(['ticket', 'project', 'milestone', 'actor', 'trash'])('keeps the configuration after a %s change', (type) => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, [event(type)]);
    expect(isStale(keys.configuration)).toBe(false);
    expect(isStale(keys.overview)).toBe(true);
  });

  it('leaves the cache alone for an empty batch', () => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, []);
    expect(isStale(keys.overview)).toBe(false);
  });
});

describe('useTickets', () => {
  function setup() {
    const answers = new Map<string, (value: { items: TicketSummary[]; next_cursor: null; total: number }) => void>();
    const { client } = createFakeClient({
      listTickets: (filter) =>
        new Promise((resolve) => {
          answers.set(filter.project ?? '', resolve);
        }),
    });
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: React.ReactNode }) => (
      <ClientContext.Provider value={client}>
        <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
      </ClientContext.Provider>
    );
    const { result, rerender } = renderHook(({ filter }: { filter: TicketFilter }) => useTickets(filter), {
      wrapper,
      initialProps: { filter: { project: 'DEMO' } as TicketFilter },
    });
    return { result, rerender, answers };
  }

  async function loaded() {
    const hook = setup();
    await waitFor(() => expect(hook.answers.has('DEMO')).toBe(true));
    act(() => hook.answers.get('DEMO')?.({ items: tickets, next_cursor: null, total: tickets.length }));
    await waitFor(() => expect(hook.result.current.data).toHaveLength(tickets.length));
    return hook;
  }

  it('keeps the cards of the project while a new filter of it loads', async () => {
    const { result, rerender } = await loaded();
    rerender({ filter: { project: 'DEMO', priority: 'high' } });
    expect(result.current.data).toHaveLength(tickets.length);
  });

  it('never shows the cards of another project while it loads', async () => {
    const { result, rerender } = await loaded();
    rerender({ filter: { project: 'SAMPLE' } });
    expect(result.current.data).toBeUndefined();
  });
});
