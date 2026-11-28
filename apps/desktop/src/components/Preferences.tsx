// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Applies the theme and the language of the settings, and follows the system when they say so.

import { useEffect } from 'react';
import { Toaster } from 'sonner';

import i18n, { resolveLanguage } from '@/i18n';
import { useMediaQuery } from '@/lib/hooks';
import { useConfiguration } from '@/lib/queries';

export function useIsDark() {
  const { data } = useConfiguration();
  const theme = data?.settings.theme ?? 'system';
  const isSystemDark = useMediaQuery('(prefers-color-scheme: dark)');
  return theme === 'dark' || (theme === 'system' && isSystemDark);
}

export function Preferences() {
  const { data } = useConfiguration();
  const isDark = useIsDark();
  const language = resolveLanguage(data?.settings.language);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', isDark);
    document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
  }, [isDark]);

  useEffect(() => {
    if (i18n.language !== language) void i18n.changeLanguage(language);
    document.documentElement.lang = language;
  }, [language]);

  return <Toaster theme={isDark ? 'dark' : 'light'} position="bottom-right" richColors closeButton />;
}
