// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { formatDay, formatShortcut } from './dates';

describe('formatShortcut', () => {
  it('draws the symbols of a Mac keyboard', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', 'Espace', true)).toBe('⌘⇧Espace');
  });

  it('spells the keys elsewhere', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', 'Space', false)).toBe('Ctrl+Shift+Space');
    expect(formatShortcut('Alt+k', 'Space', false)).toBe('Alt+K');
  });
});

describe('formatDay', () => {
  it('never shifts a calendar day', () => {
    expect(formatDay('2026-11-27', 'en', { day: 'numeric', month: 'short' })).toBe('Nov 27');
  });
});
