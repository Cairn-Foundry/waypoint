// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { formatShortcut, isMac, moveCursor } from '@/lib/keyboard';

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

describe('isMac', () => {
  it('prefers the client hints, then the platform, then the user agent', () => {
    expect(isMac({ userAgentData: { platform: 'macOS' }, platform: 'Win32' })).toBe(true);
    expect(isMac({ userAgentData: { platform: 'Windows' }, platform: 'MacIntel' })).toBe(false);
    expect(isMac({ platform: 'MacIntel' })).toBe(true);
    expect(isMac({ platform: 'Linux x86_64' })).toBe(false);
    expect(isMac({ platform: '', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)' })).toBe(true);
    expect(isMac({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' })).toBe(false);
    expect(isMac(undefined)).toBe(false);
  });
});

describe('formatShortcut', () => {
  const mac = { isMac: true };
  const other = { isMac: false };

  it('draws the symbols of a Mac keyboard', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', { ...mac, space: 'Espace' })).toBe('⌘⇧Espace');
    expect(formatShortcut('CmdOrCtrl+K', mac)).toBe('⌘K');
    expect(formatShortcut('CommandOrControl+Enter', mac)).toBe('⌘↵');
    expect(formatShortcut('Alt+T', mac)).toBe('⌥T');
    expect(formatShortcut('Control+Option+k', mac)).toBe('⌃⌥K');
    expect(formatShortcut('Delete', mac)).toBe('⌫');
  });

  it('names the Mac keys aloud', () => {
    expect(formatShortcut('CommandOrControl+K', { ...mac, isSpoken: true })).toBe('Command+K');
    expect(formatShortcut('Alt+Shift+Space', { ...mac, isSpoken: true })).toBe('Option+Shift+Space');
  });

  it('spells the keys on Windows and Linux, without a Mac symbol or name', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', other)).toBe('Ctrl+Shift+Space');
    expect(formatShortcut('CmdOrCtrl+K', { ...other, isSpoken: true })).toBe('Ctrl+K');
    expect(formatShortcut('CommandOrControl+Enter', other)).toBe('Ctrl+Enter');
    expect(formatShortcut('Alt+k', other)).toBe('Alt+K');
    expect(formatShortcut('Option+T', other)).toBe('Alt+T');
    expect(formatShortcut('Super+Space', { ...other, space: 'Espace' })).toBe('Super+Espace');
    expect(formatShortcut('Delete', other)).toBe('Del');
  });
});
