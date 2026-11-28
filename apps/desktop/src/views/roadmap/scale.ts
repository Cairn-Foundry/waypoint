// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The arithmetic of the timelines: days in UTC, a window per zoom level, positions and ticks.
// Dates are `YYYY-MM-DD` strings, as the core stores them; no time zone ever shifts a day.

export type Zoom = 'week' | 'month' | 'quarter';

const DAY_MS = 86_400_000;

/** Pixels per day at each zoom level. */
export const PX_PER_DAY: Record<Zoom, number> = { week: 28, month: 9, quarter: 3 };

/** How far one arrow key moves a milestone at each zoom level, in days. */
export const STEP_DAYS: Record<Zoom, number> = { week: 1, month: 7, quarter: 30 };

/** Length given to a milestone dropped from "Unplanned", in days, end included. */
export const DROP_LENGTH: Record<Zoom, number> = { week: 7, month: 14, quarter: 30 };

export function toDay(iso: string): number {
  const [year, month, day] = iso.slice(0, 10).split('-').map(Number);
  return Math.floor(Date.UTC(year ?? 1970, (month ?? 1) - 1, day ?? 1) / DAY_MS);
}

export function fromDay(day: number): string {
  return new Date(day * DAY_MS).toISOString().slice(0, 10);
}

export function todayIso(now: Date = new Date()): string {
  const local = new Date(now.getTime() - now.getTimezoneOffset() * 60_000);
  return local.toISOString().slice(0, 10);
}

export function addDays(iso: string, days: number): string {
  return fromDay(toDay(iso) + days);
}

/** Days from `from` to `to`; positive when `to` comes later. */
export function daysBetween(from: string, to: string): number {
  return toDay(to) - toDay(from);
}

function parts(iso: string) {
  const [year, month, day] = iso.split('-').map(Number);
  return { year: year ?? 1970, month: month ?? 1, day: day ?? 1 };
}

export function startOfMonth(iso: string): string {
  const { year, month } = parts(iso);
  return fromDay(Math.floor(Date.UTC(year, month - 1, 1) / DAY_MS));
}

export function addMonths(iso: string, count: number): string {
  const { year, month } = parts(iso);
  return fromDay(Math.floor(Date.UTC(year, month - 1 + count, 1) / DAY_MS));
}

/** Monday of the week of `iso`. */
export function startOfWeek(iso: string): string {
  const day = toDay(iso);
  // 1970-01-01 was a Thursday: day 0 is weekday 3 when Monday is 0.
  const weekday = (((day + 3) % 7) + 7) % 7;
  return fromDay(day - weekday);
}

export function startOfQuarter(iso: string): string {
  const { year, month } = parts(iso);
  return fromDay(Math.floor(Date.UTC(year, Math.floor((month - 1) / 3) * 3, 1) / DAY_MS));
}

/** ISO 8601 week number. */
export function isoWeek(iso: string): number {
  const day = toDay(iso);
  const weekday = (((day + 3) % 7) + 7) % 7;
  const thursday = day - weekday + 3;
  const yearStart = toDay(`${fromDay(thursday).slice(0, 4)}-01-01`);
  return Math.floor((thursday - yearStart) / 7) + 1;
}

export interface Window {
  start: string;
  /** First day after the window. */
  end: string;
  days: number;
}

/** The default window of each zoom around today, widened to hold every dated milestone. */
export function windowFor(zoom: Zoom, today: string, dates: string[] = []): Window {
  let start: string;
  let end: string;
  if (zoom === 'week') {
    start = addDays(startOfWeek(today), -14);
    end = addDays(start, 7 * 10);
  } else if (zoom === 'month') {
    start = addMonths(startOfMonth(today), -1);
    end = addMonths(start, 5);
  } else {
    start = addMonths(startOfQuarter(today), -3);
    end = addMonths(start, 15);
  }
  const sorted = dates.filter(Boolean).sort();
  const first = sorted[0];
  const last = sorted[sorted.length - 1];
  if (first && first < start) {
    start = zoom === 'week' ? startOfWeek(first) : zoom === 'month' ? startOfMonth(first) : startOfQuarter(first);
  }
  if (last && last >= end) {
    const after = addDays(last, 1);
    end = zoom === 'week' ? addDays(startOfWeek(after), 7) : zoom === 'month' ? addMonths(startOfMonth(after), 1) : addMonths(startOfQuarter(after), 3);
  }
  return { start, end, days: daysBetween(start, end) };
}

export interface Tick {
  date: string;
  days: number;
  kind: 'week' | 'month' | 'quarter';
}

/** The columns of the header: weeks, months or quarters, each with its length in days. */
export function ticks(zoom: Zoom, window: Window): Tick[] {
  const out: Tick[] = [];
  let cursor = window.start;
  while (cursor < window.end) {
    const next =
      zoom === 'week' ? addDays(cursor, 7) : zoom === 'month' ? addMonths(cursor, 1) : addMonths(startOfQuarter(cursor), 3);
    const clipped = next > window.end ? window.end : next;
    out.push({ date: cursor, days: daysBetween(cursor, clipped), kind: zoom });
    cursor = clipped;
  }
  return out;
}

/** The span of a milestone, its end day included; a single date gives a one-day span. */
export function spanOf(start: string | null, target: string | null): { start: string; end: string } | null {
  if (!start && !target) return null;
  const from = start ?? target ?? '';
  const to = target ?? start ?? '';
  return from <= to ? { start: from, end: to } : { start: to, end: from };
}

/** Position of a span in a window, in days from its start; the end day is included in the width. */
export function place(window: Window, start: string, end: string): { offset: number; length: number } {
  return { offset: daysBetween(window.start, start), length: daysBetween(start, end) + 1 };
}

/** A drag of `dx` pixels in whole days. */
export function dragDays(dx: number, zoom: Zoom): number {
  return Math.round(dx / PX_PER_DAY[zoom]);
}

/** New dates of a span after a drag: the whole bar moves, or only one of its ends. */
export function dragSpan(
  span: { start: string; end: string },
  mode: 'move' | 'start' | 'end',
  days: number,
): { start: string; end: string } {
  if (mode === 'move') return { start: addDays(span.start, days), end: addDays(span.end, days) };
  if (mode === 'start') {
    const start = addDays(span.start, days);
    return { start: start > span.end ? span.end : start, end: span.end };
  }
  const end = addDays(span.end, days);
  return { start: span.start, end: end < span.start ? span.start : end };
}

/**
 * Stacks overlapping spans in sub-rows, greedily: by start date, each span takes the first row whose
 * last span ended before it starts. Returns the row of each span, in input order, and the row count.
 */
export function packRows(spans: { start: string; end: string }[]): { rows: number[]; count: number } {
  const order = spans.map((span, index) => ({ span, index })).sort((a, b) => (a.span.start < b.span.start ? -1 : a.span.start > b.span.start ? 1 : a.index - b.index));
  const lastEnd: string[] = [];
  const rows: number[] = new Array<number>(spans.length).fill(0);
  for (const { span, index } of order) {
    let row = lastEnd.findIndex((end) => end < span.start);
    if (row === -1) {
      row = lastEnd.length;
      lastEnd.push(span.end);
    } else {
      lastEnd[row] = span.end;
    }
    rows[index] = row;
  }
  return { rows, count: Math.max(1, lastEnd.length) };
}
