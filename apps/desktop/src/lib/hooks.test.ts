// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { useDebounced, useWindowKeydown } from '@/lib/hooks';
import { readStored, writeStored } from '@/lib/storage';

afterEach(() => {
  vi.useRealTimers();
  window.localStorage.clear();
});

describe('useWindowKeydown', () => {
  it('answers with the handler of the latest render and stops once unmounted', () => {
    const seen: string[] = [];
    const { rerender, unmount } = renderHook(({ tag }) => useWindowKeydown((event) => seen.push(`${tag}:${event.key}`)), {
      initialProps: { tag: 'first' },
    });
    fireEvent.keyDown(window, { key: 'j' });
    rerender({ tag: 'second' });
    fireEvent.keyDown(window, { key: 'k' });
    unmount();
    fireEvent.keyDown(window, { key: 'j' });
    expect(seen).toEqual(['first:j', 'second:k']);
  });
});

describe('useDebounced', () => {
  it('keeps the last value once it settled', () => {
    vi.useFakeTimers();
    const { result, rerender } = renderHook(({ value }) => useDebounced(value, 150), { initialProps: { value: 'DE' } });
    rerender({ value: 'DEMO' });
    expect(result.current).toBe('DE');
    act(() => vi.advanceTimersByTime(150));
    expect(result.current).toBe('DEMO');
  });
});

describe('stored choices', () => {
  it('reads back what was stored and forgets it for null', () => {
    expect(writeStored('waypoint.test', 'rail')).toBe(true);
    expect(readStored('waypoint.test')).toBe('rail');
    writeStored('waypoint.test', null);
    expect(readStored('waypoint.test')).toBeNull();
  });
});
