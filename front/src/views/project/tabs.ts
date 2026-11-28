// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The views of a project, in the order of its header; the palette offers each one.

export const PROJECT_TABS = ['board', 'list', 'lots', 'settings'] as const;

export type ProjectTab = (typeof PROJECT_TABS)[number];

export function isProjectTab(value: string): value is ProjectTab {
  return (PROJECT_TABS as readonly string[]).includes(value);
}
