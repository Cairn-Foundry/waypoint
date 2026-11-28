// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Dates as a person reads them, in the language of the interface. Calendar days stay in UTC so a
// `YYYY-MM-DD` never moves to the day before.

import type { TFunction } from 'i18next';

import { toDay } from '@/views/roadmap/scale';

export function formatDay(iso: string, language: string, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(language, { ...options, timeZone: 'UTC' }).format(toDay(iso) * 86_400_000);
}

/** "just now", "12 min ago", "3 h ago", "2 days ago". */
export function relativeTime(timestamp: string, t: TFunction, now: Date = new Date()): string {
  const elapsed = Math.max(0, now.getTime() - Date.parse(timestamp));
  const minutes = Math.floor(elapsed / 60_000);
  if (minutes < 1) return t('common.justNow');
  if (minutes < 60) return t('common.minutesAgo', { count: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t('common.hoursAgo', { count: hours });
  return t('common.daysAgo', { count: Math.floor(hours / 24) });
}

export function isMac(): boolean {
  return typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);
}

/** `CommandOrControl+Shift+Space` as the keyboard shows it: `⌘⇧Space` on a Mac, `Ctrl+Shift+Space` elsewhere. */
export function formatShortcut(accelerator: string, spaceWord: string, onMac: boolean = isMac()): string {
  const names: Record<string, [string, string]> = {
    commandorcontrol: ['⌘', 'Ctrl'],
    cmdorctrl: ['⌘', 'Ctrl'],
    command: ['⌘', 'Cmd'],
    cmd: ['⌘', 'Cmd'],
    control: ['⌃', 'Ctrl'],
    ctrl: ['⌃', 'Ctrl'],
    shift: ['⇧', 'Shift'],
    alt: ['⌥', 'Alt'],
    option: ['⌥', 'Alt'],
    space: [spaceWord, spaceWord],
  };
  const parts = accelerator
    .split('+')
    .filter(Boolean)
    .map((part) => {
      const known = names[part.toLowerCase()];
      return known ? known[onMac ? 0 : 1] : part.length === 1 ? part.toUpperCase() : part;
    });
  return onMac ? parts.join('') : parts.join('+');
}
