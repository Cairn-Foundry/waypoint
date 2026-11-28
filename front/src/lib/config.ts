// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Lookups over the global configuration, shared by every view.

import type { Category, Configuration, CustomField, JsonValue, Status } from '@waypoint/client';

export const CATEGORY_ORDER: Category[] = ['triage', 'draft', 'ready', 'in_progress', 'done', 'cancelled'];

/** Done and cancelled: the work is over, whatever the status is called. */
export function isClosedCategory(category: Category): boolean {
  return category === 'done' || category === 'cancelled';
}

export function activeStatuses(config: Configuration | undefined): Status[] {
  if (!config) return [];
  return config.statuses
    .filter((status) => !status.archived_at)
    .sort((a, b) => CATEGORY_ORDER.indexOf(a.category) - CATEGORY_ORDER.indexOf(b.category) || (a.position < b.position ? -1 : 1));
}

export function statusOf(config: Configuration | undefined, id: string) {
  return config?.statuses.find((status) => status.id === id);
}

export function typeOf(config: Configuration | undefined, id: string) {
  return config?.types.find((type) => type.id === id);
}

export function labelOf(config: Configuration | undefined, id: string) {
  return config?.labels.find((label) => label.id === id);
}

/** A custom field value as a person reads it: option names, not ids. */
export function fieldText(field: CustomField, value: JsonValue | undefined): string {
  if (value === null || value === undefined) return '';
  const optionName = (id: JsonValue) => field.options.find((option) => option.id === id)?.name ?? String(id);
  if (field.field_type === 'select') return optionName(value);
  if (field.field_type === 'multi_select' && Array.isArray(value)) return value.map(optionName).join(', ');
  if (field.field_type === 'checkbox') return value ? 'Yes' : 'No';
  return String(value);
}
