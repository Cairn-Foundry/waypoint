// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The three-month axis of the trajectory: the current month and the next two.

import type { Milestone } from '@waypoint/client';

import { addMonths, daysBetween, packRows, spanOf, startOfMonth } from '@/views/roadmap/scale';

export interface Axis {
  start: string;
  end: string;
  days: number;
  months: { date: string; days: number }[];
}

export function trajectoryAxis(today: string): Axis {
  const start = startOfMonth(today);
  const end = addMonths(start, 3);
  const months = [0, 1, 2].map((index) => {
    const date = addMonths(start, index);
    return { date, days: daysBetween(date, addMonths(start, index + 1)) };
  });
  return { start, end, days: daysBetween(start, end), months };
}

export function percentOf(axis: Axis, date: string): number {
  return (Math.min(Math.max(daysBetween(axis.start, date), 0), axis.days) / axis.days) * 100;
}

export interface LotBar {
  milestone: Milestone;
  left: number;
  width: number;
  percent: number;
  /** Sub-row of the bar, so overlapping milestones of one project never hide each other. */
  row: number;
}

/**
 * The dated milestones of a project that cross the axis, as percentages of its width, stacked when
 * they overlap. A cancelled milestone is left out, as on the roadmap.
 */
export function lotBars(axis: Axis, milestones: Milestone[]): { bars: LotBar[]; rows: number } {
  const bars: LotBar[] = [];
  const spans: { start: string; end: string }[] = [];
  for (const milestone of milestones) {
    const span = spanOf(milestone.start_date, milestone.target_date);
    if (milestone.state === 'cancelled' || !span || span.end < axis.start || span.start >= axis.end) continue;
    const left = percentOf(axis, span.start);
    const right = span.end >= axis.end ? 100 : percentOf(axis, span.end) + 100 / axis.days;
    const { done, total } = milestone.progress;
    spans.push(span);
    bars.push({ milestone, left, width: Math.max(right - left, 1.5), percent: total === 0 ? 0 : Math.round((done / total) * 100), row: 0 });
  }
  const packed = packRows(spans);
  packed.rows.forEach((row, index) => {
    const bar = bars[index];
    if (bar) bar.row = row;
  });
  return { bars, rows: packed.count };
}

/** Opacity steps of a heatmap cell: none, low, middle, high, relative to the busiest day. */
export function heatLevel(count: number, max: number): number {
  if (count <= 0 || max <= 0) return 0;
  const ratio = count / max;
  return ratio > 0.66 ? 3 : ratio > 0.33 ? 2 : 1;
}
