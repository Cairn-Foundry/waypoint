// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The facts only the desktop shell knows (paths, backups), read once and refreshed after a backup.

import { useQuery } from '@tanstack/react-query';

import { isDesktop, shell } from '@/lib/shell';

export const appInfoKey = ['app-info'] as const;

export function useAppInfo() {
  return useQuery({ queryKey: appInfoKey, queryFn: () => shell.appInfo(), enabled: isDesktop() });
}
