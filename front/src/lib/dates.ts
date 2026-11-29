// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Dates as a person reads them, in the language of the interface. Calendar days stay in UTC so a
// `YYYY-MM-DD` never moves to the day before.

import type { TFunction } from 'i18next';

/** Midnight UTC of the calendar day an ISO date or timestamp starts with, in milliseconds. */
export function utcMidnight(iso: string): number {
  const [year, month, day] = iso.slice(0, 10).split('-').map(Number);
  return Date.UTC(year ?? 1970, (month ?? 1) - 1, day ?? 1);
}

/** A calendar day, formatted without letting the time zone of the machine shift it; empty for anything else. */
export function formatDay(iso: string, language: string, options: Intl.DateTimeFormatOptions): string {
  const time = utcMidnight(iso);
  // An unparsable or impossible day (2026-02-31) would throw or roll over to another one.
  if (Number.isNaN(time) || new Date(time).toISOString().slice(0, 10) !== iso.slice(0, 10)) return '';
  return new Intl.DateTimeFormat(language, { ...options, timeZone: 'UTC' }).format(time);
}

/** "27 Nov 2026": a moment far enough in the past to be read as a date. */
export function shortDate(iso: string, language: string): string {
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return '';
  return new Intl.DateTimeFormat(language, { day: 'numeric', month: 'short', year: 'numeric' }).format(time);
}

/** "just now", "12 min ago", "3 h ago", "2 days ago"; empty for a timestamp that does not parse. */
export function relativeTime(iso: string, t: TFunction, now: number = Date.now()): string {
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return '';
  const minutes = Math.floor((now - time) / 60_000);
  if (minutes < 1) return t('common.justNow');
  if (minutes < 60) return t('common.minutesAgo', { count: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t('common.hoursAgo', { count: hours });
  return t('common.daysAgo', { count: Math.floor(hours / 24) });
}

/** The local calendar day of a `YYYY-MM-DD`, for a date picker; undefined for anything else. */
export function parseDay(iso: string): Date | undefined {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!match) return undefined;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  // Date rolls an impossible day over to the next month: 2026-02-31 is no day, not March 3.
  return dayIso(date) === iso ? date : undefined;
}

/** A local calendar day as the `YYYY-MM-DD` the core stores, the format a date input sent. */
export function dayIso(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
