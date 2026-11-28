// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The interface speaks English or French: the language picked in the settings, else the system's.
// Each area of the application keeps its texts in its own file under messages/, in both languages.

import i18next from 'i18next';
import { initReactI18next } from 'react-i18next';

import { areas } from './messages';

type Tree = { [key: string]: string | Tree };

function merge(language: 'en' | 'fr'): Tree {
  const out: Tree = {};
  for (const [name, area] of Object.entries(areas)) out[name] = area[language] as Tree;
  return out;
}

export function systemLanguage(): 'en' | 'fr' {
  return typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en';
}

export function resolveLanguage(setting: string | undefined): 'en' | 'fr' {
  return setting === 'fr' || setting === 'en' ? setting : systemLanguage();
}

void i18next.use(initReactI18next).init({
  resources: { en: { translation: merge('en') }, fr: { translation: merge('fr') } },
  lng: systemLanguage(),
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
  returnNull: false,
});

export default i18next;
