// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import i18next from 'i18next';
import { describe, expect, it } from 'vitest';

import { formatDay, relativeTime } from '@/lib/dates';

describe('formatDay', () => {
  it('never shifts a calendar day', () => {
    expect(formatDay('2026-11-27', 'en', { day: 'numeric', month: 'short' })).toBe('Nov 27');
  });
});

describe('relativeTime', () => {
  const t = i18next.getFixedT('en');
  const now = Date.parse('2026-11-28T12:00:00.000Z');

  it('counts minutes, then hours, then days', () => {
    expect(relativeTime('2026-11-28T11:59:40.000Z', t, now)).toBe(t('common.justNow'));
    expect(relativeTime('2026-11-28T11:48:00.000Z', t, now)).toBe(t('common.minutesAgo', { count: 12 }));
    expect(relativeTime('2026-11-28T09:00:00.000Z', t, now)).toBe(t('common.hoursAgo', { count: 3 }));
    expect(relativeTime('2026-11-26T12:00:00.000Z', t, now)).toBe(t('common.daysAgo', { count: 2 }));
  });

  it('says nothing of a timestamp that does not parse', () => {
    expect(relativeTime('not a date', t, now)).toBe('');
  });
});
