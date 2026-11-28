// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The filters of the project toolbar, turned into the filter the core applies.

import type { Priority, TicketFilter } from '@waypoint/client';

export interface Filters {
  type: string | null;
  priority: Priority | null;
  label: string | null;
  assignee: string | null;
  milestone: string | null;
  blocked: boolean | null;
  text: string;
}

export const emptyFilters: Filters = {
  type: null,
  priority: null,
  label: null,
  assignee: null,
  milestone: null,
  blocked: null,
  text: '',
};

export function toTicketFilter(project: string, filters: Filters): TicketFilter {
  const out: TicketFilter = { project };
  if (filters.type) out.type = filters.type;
  if (filters.priority) out.priority = filters.priority;
  if (filters.label) out.label = filters.label;
  if (filters.assignee) out.assignee = filters.assignee;
  if (filters.milestone) out.milestone = filters.milestone;
  if (filters.blocked !== null) out.blocked = filters.blocked;
  if (filters.text.trim()) out.query = filters.text.trim();
  return out;
}

export function hasFilters(filters: Filters): boolean {
  return Object.entries(filters).some(([key, value]) => (key === 'text' ? String(value).trim() !== '' : value !== null));
}
