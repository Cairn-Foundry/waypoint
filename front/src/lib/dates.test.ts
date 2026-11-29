// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import i18next from 'i18next';
import { describe, expect, it } from 'vitest';

import { dayIso, formatDay, parseDay, relativeTime, shortDate, utcMidnight } from '@/lib/dates';

describe('formatDay', () => {
  it('never shifts a calendar day', () => {
    expect(formatDay('2026-11-27', 'en', { day: 'numeric', month: 'short' })).toBe('Nov 27');
  });

  it('keeps the day a timestamp starts with, even near midnight', () => {
    expect(formatDay('2026-11-27T23:59:59.999Z', 'en', { day: 'numeric', month: 'short' })).toBe('Nov 27');
    expect(formatDay('2026-11-28T00:00:00.000Z', 'en', { day: 'numeric', month: 'short' })).toBe('Nov 28');
    expect(formatDay('2026-12-31', 'fr', { day: 'numeric', month: 'long', year: 'numeric' })).toBe('31 décembre 2026');
  });

  it('says nothing of a date that does not parse', () => {
    expect(formatDay('not a date', 'en', { day: 'numeric', month: 'short' })).toBe('');
    expect(formatDay('', 'en', { day: 'numeric', month: 'short' })).toBe('');
  });
});

describe('utcMidnight', () => {
  it('drops the time of a timestamp', () => {
    expect(utcMidnight('2026-11-27T23:59:59.999Z')).toBe(Date.UTC(2026, 10, 27));
  });
});

describe('shortDate', () => {
  it('says nothing of a timestamp that does not parse', () => {
    expect(shortDate('not a date', 'en')).toBe('');
  });
});

describe('relativeTime', () => {
  const t = i18next.getFixedT('en');
  const now = Date.parse('2026-11-28T12:00:00.000Z');
  const ago = (ms: number) => relativeTime(new Date(now - ms).toISOString(), t, now);
  const minute = 60_000;

  it('counts minutes, then hours, then days', () => {
    expect(relativeTime('2026-11-28T11:59:40.000Z', t, now)).toBe(t('common.justNow'));
    expect(relativeTime('2026-11-28T11:48:00.000Z', t, now)).toBe(t('common.minutesAgo', { count: 12 }));
    expect(relativeTime('2026-11-28T09:00:00.000Z', t, now)).toBe(t('common.hoursAgo', { count: 3 }));
    expect(relativeTime('2026-11-26T12:00:00.000Z', t, now)).toBe(t('common.daysAgo', { count: 2 }));
  });

  it('changes unit exactly at each boundary', () => {
    expect(ago(minute - 1)).toBe(t('common.justNow'));
    expect(ago(minute)).toBe(t('common.minutesAgo', { count: 1 }));
    expect(ago(60 * minute - 1)).toBe(t('common.minutesAgo', { count: 59 }));
    expect(ago(60 * minute)).toBe(t('common.hoursAgo', { count: 1 }));
    expect(ago(24 * 60 * minute - 1)).toBe(t('common.hoursAgo', { count: 23 }));
    expect(ago(24 * 60 * minute)).toBe(t('common.daysAgo', { count: 1 }));
  });

  it('reads a moment slightly ahead of the clock as just now', () => {
    expect(ago(-5 * minute)).toBe(t('common.justNow'));
  });

  it('says nothing of a timestamp that does not parse', () => {
    expect(relativeTime('not a date', t, now)).toBe('');
  });
});

describe('parseDay', () => {
  it('reads a calendar day and gives it back unchanged', () => {
    const day = parseDay('2026-03-01');
    expect(day && dayIso(day)).toBe('2026-03-01');
  });

  it('refuses a day that does not exist or another format', () => {
    expect(parseDay('2026-02-31')).toBeUndefined();
    expect(parseDay('2026-13-01')).toBeUndefined();
    expect(parseDay('2026-11-27T10:00:00Z')).toBeUndefined();
    expect(parseDay('')).toBeUndefined();
  });
});
