// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { formatShortcut, moveCursor } from '@/lib/keyboard';

describe('moveCursor', () => {
  const keys = ['DEMO-1', 'DEMO-2', 'DEMO-3'];

  it('starts at the first or the last item', () => {
    expect(moveCursor(keys, null, 1)).toBe('DEMO-1');
    expect(moveCursor(keys, null, -1)).toBe('DEMO-3');
  });

  it('stops at both ends', () => {
    expect(moveCursor(keys, 'DEMO-3', 1)).toBe('DEMO-3');
    expect(moveCursor(keys, 'DEMO-1', -1)).toBe('DEMO-1');
    expect(moveCursor([], 'DEMO-1', 1)).toBeNull();
  });
});

describe('formatShortcut', () => {
  it('draws the symbols of a Mac keyboard', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', 'Espace', true)).toBe('⌘⇧Espace');
  });

  it('spells the keys elsewhere', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', 'Space', false)).toBe('Ctrl+Shift+Space');
    expect(formatShortcut('Alt+k', 'Space', false)).toBe('Alt+K');
  });
});
