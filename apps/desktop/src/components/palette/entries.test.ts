// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { groupEntries, parseQuery, type Entry } from './entries';

const entry = (id: string, group: Entry['group'], label: string, hint?: string): Entry => ({ id, group, label, icon: null, hint, run: () => {} });

const entries: Entry[] = [
  entry('inbox', 'navigation', 'Go to the inbox', 'G I'),
  ...Array.from({ length: 10 }, (_, index) => entry(`p-${index}`, 'projects', `Demo app ${index}`)),
  entry('new-ticket', 'actions', 'New ticket', 'C'),
];

describe('parseQuery', () => {
  it('reads the mode from the first character', () => {
    expect(parseQuery(' queue ')).toEqual({ mode: 'all', text: 'queue' });
    expect(parseQuery('>new')).toEqual({ mode: 'commands', text: 'new' });
    expect(parseQuery('#demo')).toEqual({ mode: 'projects', text: 'demo' });
  });
});

describe('groupEntries', () => {
  it('keeps eight projects until the person types', () => {
    const groups = groupEntries(entries, 'all', '');
    expect(groups.map((g) => [g.group, g.items.length])).toEqual([
      ['navigation', 1],
      ['projects', 8],
      ['actions', 1],
    ]);
  });

  it('matches labels and hints, and narrows by mode', () => {
    expect(groupEntries(entries, 'all', 'g i').map((g) => g.group)).toEqual(['navigation']);
    expect(groupEntries(entries, 'commands', 'demo')).toEqual([]);
    expect(groupEntries(entries, 'projects', '')[0]?.items).toHaveLength(8);
  });
});
