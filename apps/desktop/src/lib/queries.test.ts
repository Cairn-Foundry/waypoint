// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient } from '@tanstack/react-query';
import type { ActivityEvent } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { invalidateFor, keys } from '@/lib/queries';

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

  it('leaves the cache alone for an empty batch', () => {
    const { queryClient, isStale } = seeded();
    invalidateFor(queryClient, []);
    expect(isStale(keys.overview)).toBe(false);
  });
});
