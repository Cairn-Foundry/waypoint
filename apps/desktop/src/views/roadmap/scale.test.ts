// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import {
  addDays,
  addMonths,
  daysBetween,
  dragDays,
  dragSpan,
  isoWeek,
  packRows,
  place,
  spanOf,
  startOfQuarter,
  startOfWeek,
  ticks,
  windowFor,
} from './scale';

describe('day arithmetic', () => {
  it('adds days across months and years', () => {
    expect(addDays('2026-12-30', 3)).toBe('2027-01-02');
    expect(addDays('2027-03-01', -1)).toBe('2027-02-28');
    expect(daysBetween('2026-11-01', '2026-12-01')).toBe(30);
  });

  it('finds the start of weeks, months and quarters', () => {
    expect(startOfWeek('2026-11-27')).toBe('2026-11-23');
    expect(startOfWeek('2026-11-23')).toBe('2026-11-23');
    expect(addMonths('2026-11-27', 2)).toBe('2027-01-01');
    expect(startOfQuarter('2026-11-27')).toBe('2026-10-01');
  });

  it('numbers ISO weeks', () => {
    expect(isoWeek('2026-11-27')).toBe(48);
    expect(isoWeek('2027-01-01')).toBe(53);
    expect(isoWeek('2027-01-04')).toBe(1);
  });
});

describe('windows and ticks', () => {
  it('opens the month view one month before today, for five months', () => {
    const window = windowFor('month', '2026-11-27');
    expect(window.start).toBe('2026-10-01');
    expect(window.end).toBe('2027-03-01');
    const columns = ticks('month', window);
    expect(columns.map((t) => t.date)).toEqual(['2026-10-01', '2026-11-01', '2026-12-01', '2027-01-01', '2027-02-01']);
    expect(columns.reduce((sum, t) => sum + t.days, 0)).toBe(window.days);
  });

  it('widens to hold milestones outside the default window', () => {
    const window = windowFor('month', '2026-11-27', ['2026-06-15', '2027-05-02']);
    expect(window.start).toBe('2026-06-01');
    expect(window.end).toBe('2027-06-01');
  });

  it('cuts weeks in seven days', () => {
    const window = windowFor('week', '2026-11-27');
    expect(window.start).toBe('2026-11-09');
    expect(ticks('week', window).every((t) => t.days === 7)).toBe(true);
  });
});

describe('spans and drags', () => {
  it('reads a span from one or two dates', () => {
    expect(spanOf(null, null)).toBeNull();
    expect(spanOf('2026-11-01', null)).toEqual({ start: '2026-11-01', end: '2026-11-01' });
    expect(spanOf('2026-11-10', '2026-11-01')).toEqual({ start: '2026-11-01', end: '2026-11-10' });
  });

  it('places a span with its last day included', () => {
    const window = windowFor('month', '2026-11-27');
    expect(place(window, '2026-10-01', '2026-10-10')).toEqual({ offset: 0, length: 10 });
  });

  it('turns pixels into days and never inverts a span', () => {
    expect(dragDays(27, 'month')).toBe(3);
    const span = { start: '2026-11-01', end: '2026-11-10' };
    expect(dragSpan(span, 'move', 5)).toEqual({ start: '2026-11-06', end: '2026-11-15' });
    expect(dragSpan(span, 'start', 20)).toEqual({ start: '2026-11-10', end: '2026-11-10' });
    expect(dragSpan(span, 'end', -30)).toEqual({ start: '2026-11-01', end: '2026-11-01' });
  });
});

describe('packRows', () => {
  it('stacks overlapping spans and reuses a freed row', () => {
    const { rows, count } = packRows([
      { start: '2026-11-01', end: '2026-12-28' },
      { start: '2026-10-01', end: '2026-11-28' },
      { start: '2026-12-01', end: '2027-01-10' },
      { start: '2027-01-11', end: '2027-02-01' },
    ]);
    expect(rows).toEqual([1, 0, 0, 0]);
    expect(count).toBe(2);
  });

  it('keeps a span that starts the day after another on the same row, and one that shares a day apart', () => {
    expect(packRows([{ start: '2026-11-01', end: '2026-11-10' }, { start: '2026-11-11', end: '2026-11-20' }]).rows).toEqual([0, 0]);
    expect(packRows([{ start: '2026-11-01', end: '2026-11-10' }, { start: '2026-11-10', end: '2026-11-20' }]).rows).toEqual([0, 1]);
    expect(packRows([]).count).toBe(1);
  });
});
