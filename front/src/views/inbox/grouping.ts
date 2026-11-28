// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The inbox lists its captures newest first, in three groups: today, this week, older.

import type { TicketSummary } from '@waypoint/client';

export type InboxGroup = 'today' | 'week' | 'older';

export function groupOf(createdAt: string, now: Date): InboxGroup {
  const created = new Date(createdAt);
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (created.getTime() >= startOfToday) return 'today';
  if (created.getTime() >= startOfToday - 6 * 86_400_000) return 'week';
  return 'older';
}

export function groupCaptures(tickets: TicketSummary[], query: string, now: Date) {
  const needle = query.trim().toLowerCase();
  const sorted = tickets
    .filter((ticket) => !needle || ticket.title.toLowerCase().includes(needle) || ticket.key.toLowerCase().includes(needle))
    .sort((a, b) => (a.created_at < b.created_at ? 1 : -1));
  const groups: { group: InboxGroup; items: TicketSummary[] }[] = [];
  for (const ticket of sorted) {
    const group = groupOf(ticket.created_at, now);
    const last = groups[groups.length - 1];
    if (last?.group === group) last.items.push(ticket);
    else groups.push({ group, items: [ticket] });
  }
  return groups;
}
