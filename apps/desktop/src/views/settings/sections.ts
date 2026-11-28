// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The sections of the settings, in their order; the palette lists them too.

export const SETTINGS_SECTIONS = [
  'statuses',
  'types',
  'fields',
  'labels',
  'dor',
  'signals',
  'integrations',
  'data',
  'general',
  'personal',
] as const;

export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number];

export function isSettingsSection(value: string): value is SettingsSectionId {
  return (SETTINGS_SECTIONS as readonly string[]).includes(value);
}
