// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Applies the theme and the language the person chose for themselves, and follows the system when
// they say so or before anyone is signed in.

import { useEffect } from 'react';
import { Toaster } from 'sonner';

import i18n, { resolveLanguage } from '@/i18n';
import { useMediaQuery } from '@/lib/hooks';
import { useMyPreferences } from '@/lib/queries';

function useResolvedDark(theme: string | undefined) {
  const isSystemDark = useMediaQuery('(prefers-color-scheme: dark)');
  return theme === 'dark' || (theme !== 'light' && isSystemDark);
}

/** Puts a theme and a language on the page; `system`, or nothing chosen yet, follows the system. */
export function useAppearance(theme: string | undefined, language: string | undefined) {
  const isDark = useResolvedDark(theme);
  const resolved = resolveLanguage(language);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', isDark);
    document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
  }, [isDark]);

  useEffect(() => {
    if (i18n.language !== resolved) void i18n.changeLanguage(resolved);
    document.documentElement.lang = resolved;
  }, [resolved]);

  return isDark;
}

export function useIsDark() {
  const { data } = useMyPreferences();
  return useResolvedDark(data?.theme);
}

export function Preferences() {
  const { data } = useMyPreferences();
  const isDark = useAppearance(data?.theme, data?.language);
  return <Toaster theme={isDark ? 'dark' : 'light'} position="bottom-right" richColors closeButton />;
}
