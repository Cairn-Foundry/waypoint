// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import type { Milestone } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { heatLevel, lotBars, percentOf, trajectoryAxis } from './timeline';

function milestone(name: string, start: string | null, target: string | null, done = 0, total = 0): Milestone {
  return {
    id: name,
    project_id: 'p-1',
    project_key: 'DEMO',
    name,
    goal: '',
    start_date: start,
    target_date: target,
    state: 'planned',
    position: 'V',
    archived_at: null,
    progress: { done, total },
    is_late: false,
  };
}

describe('trajectoryAxis', () => {
  it('spans the current month and the next two', () => {
    const axis = trajectoryAxis('2026-11-27');
    expect(axis.start).toBe('2026-11-01');
    expect(axis.end).toBe('2027-02-01');
    expect(axis.months.map((m) => m.days)).toEqual([30, 31, 31]);
    expect(percentOf(axis, '2026-11-01')).toBe(0);
  });
});

describe('lotBars', () => {
  it('keeps the milestones that cross the axis and clips them', () => {
    const axis = trajectoryAxis('2026-11-27');
    const { bars, rows } = lotBars(axis, [
      milestone('Before', '2026-09-01', '2026-10-01'),
      milestone('Inside', '2026-11-01', '2026-11-30', 1, 4),
      milestone('Across', '2027-01-20', '2027-03-01'),
      milestone('Undated', null, null),
    ]);
    expect(bars.map((b) => b.milestone.name)).toEqual(['Inside', 'Across']);
    expect(rows).toBe(1);
    expect(bars[0]?.left).toBe(0);
    expect(bars[0]?.percent).toBe(25);
    expect((bars[1]?.left ?? 0) + (bars[1]?.width ?? 0)).toBeCloseTo(100);
  });
});

describe('lotBars of a cancelled milestone', () => {
  it('leaves it out, as the roadmap does', () => {
    const axis = trajectoryAxis('2026-11-27');
    const cancelled = { ...milestone('Dropped', '2026-11-01', '2026-11-30'), state: 'cancelled' as const };
    const { bars } = lotBars(axis, [cancelled, milestone('Kept', '2026-11-01', '2026-11-30')]);
    expect(bars.map((b) => b.milestone.name)).toEqual(['Kept']);
  });
});

describe('lotBars stacking', () => {
  it('puts overlapping milestones of a project on two rows', () => {
    const axis = trajectoryAxis('2026-11-27');
    const { bars, rows } = lotBars(axis, [milestone('Foundation', '2026-10-01', '2026-11-28'), milestone('First release', '2026-11-01', '2026-12-28')]);
    expect(rows).toBe(2);
    expect(bars.map((b) => b.row)).toEqual([0, 1]);
  });
});

describe('heatLevel', () => {
  it('grades a day against the busiest one', () => {
    expect(heatLevel(0, 5)).toBe(0);
    expect(heatLevel(1, 9)).toBe(1);
    expect(heatLevel(5, 9)).toBe(2);
    expect(heatLevel(9, 9)).toBe(3);
  });
});
