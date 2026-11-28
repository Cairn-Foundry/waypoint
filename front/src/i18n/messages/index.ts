// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The registry of the message files. Every area exports { en, fr } with the same keys.

import common from './common';
import shell from './shell';
import project from './project';
import ticket from './ticket';
import home from './home';
import roadmap from './roadmap';
import inbox from './inbox';
import settings from './settings';
import palette from './palette';

/** An area file may hold several top-level groups; each becomes its own namespace. */
function flatten<T extends { en: Record<string, object>; fr: Record<string, object> }>(area: T) {
  return Object.fromEntries(Object.keys(area.en).map((key) => [key, { en: area.en[key], fr: area.fr[key] }])) as {
    [K in keyof T['en']]: { en: T['en'][K]; fr: T['fr'][K] };
  };
}

export const areas = {
  common,
  ...flatten(shell),
  project,
  ticket,
  home,
  roadmap,
  inbox,
  settings,
  palette,
};
