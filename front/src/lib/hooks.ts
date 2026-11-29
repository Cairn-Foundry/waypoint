// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Hooks over the browser that several views share: the keys of the window, a media query, a value
// that settles, a task run one at a time.

import { useCallback, useEffect, useEffectEvent, useRef, useState } from 'react';

/**
 * Listens to every key pressed in the window while the component is shown. The handler always sees
 * the latest render, so it needs no list of dependencies.
 */
export function useWindowKeydown(onKey: (event: KeyboardEvent) => void) {
  const handle = useEffectEvent(onKey);
  useEffect(() => {
    const listener = (event: KeyboardEvent) => handle(event);
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, []);
}

function mediaMatches(query: string): boolean {
  return typeof window !== 'undefined' && (window.matchMedia?.(query).matches ?? false);
}

/** Whether a media query matches, followed as the window or the system changes. */
export function useMediaQuery(query: string): boolean {
  const [matches, setMatches] = useState(() => mediaMatches(query));
  useEffect(() => {
    const media = window.matchMedia?.(query);
    if (!media) return;
    const onChange = () => setMatches(media.matches);
    media.addEventListener('change', onChange);
    return () => media.removeEventListener('change', onChange);
  }, [query]);
  return matches;
}

/** The value once it stopped changing for `delay` ms: a search waits for the person to pause. */
export function useDebounced<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

/**
 * Runs an async task one at a time: a call while the previous one is still running is dropped. The
 * pending flag of a mutation only turns true on the next render, so a second Enter in between would
 * otherwise send the same write twice.
 */
export function useSingleFlight() {
  const isRunning = useRef(false);
  return useCallback((task: () => Promise<unknown>) => {
    if (isRunning.current) return;
    isRunning.current = true;
    void task().finally(() => (isRunning.current = false));
  }, []);
}
