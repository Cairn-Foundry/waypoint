// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// What the palette offers besides tickets: places, actions, project views and settings sections,
// and how the typed query narrows them (`>` commands only, `#` projects only).

import { useNavigate } from '@tanstack/react-router';
import { FolderKanban, Home, Inbox, ListFilter, Map, Moon, Plus, Settings, Sun, Trash2, Zap, type LucideIcon } from 'lucide-react';
import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';

import { useIsDark } from '@/components/Preferences';
import { useCaptureShortcut, useFormatShortcut } from '@/lib/keyboard';
import { useAction, useProjects } from '@/lib/queries';
import { isDesktop, shell } from '@/lib/shell';
import { useUi } from '@/lib/ui';
import { PROJECT_TABS } from '@/views/project/tabs';
import { SETTINGS_SECTIONS } from '@/views/settings/sections';

export const ENTRY_GROUPS = ['navigation', 'projects', 'actions', 'settings'] as const;

export interface Entry {
  id: string;
  group: (typeof ENTRY_GROUPS)[number];
  label: string;
  icon: LucideIcon | null;
  color?: string;
  hint?: string | undefined;
  run: () => void;
}

export type PaletteMode = 'all' | 'commands' | 'projects';

/** The mode a leading `>` or `#` picks, and the text left to match. */
export function parseQuery(query: string): { mode: PaletteMode; text: string } {
  const mode = query.startsWith('>') ? 'commands' : query.startsWith('#') ? 'projects' : 'all';
  return { mode, text: (mode === 'all' ? query : query.slice(1)).trim() };
}

/** The entries that match, by group in their order; projects stay short until the person types. */
export function groupEntries(entries: Entry[], mode: PaletteMode, text: string) {
  const needle = text.toLowerCase();
  const visible = entries.filter((entry) => {
    if (mode === 'commands' && entry.group === 'projects') return false;
    if (mode === 'projects' && entry.group !== 'projects') return false;
    return !needle || entry.label.toLowerCase().includes(needle) || entry.hint?.toLowerCase().includes(needle);
  });
  return ENTRY_GROUPS.map((group) => ({
    group,
    items: visible.filter((entry) => entry.group === group).slice(0, group === 'projects' && !needle ? 8 : 40),
  })).filter((group) => group.items.length > 0);
}

export function usePaletteEntries({
  go,
  isIncludingClosed,
  toggleClosed,
  onNewProject,
}: {
  /** Closes the palette, then runs the work. */
  go: (work: () => void) => () => void;
  isIncludingClosed: boolean;
  toggleClosed: () => void;
  onNewProject: () => void;
}): Entry[] {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { openNewTicket } = useUi();
  const isDark = useIsDark();
  const formatKeys = useFormatShortcut();
  const captureShortcut = useCaptureShortcut();
  const { data: projects } = useProjects();
  const setTheme = useAction((client, theme: string) => client.updateMyPreferences({ theme }));

  return useMemo<Entry[]>(() => {
    const list: Entry[] = [
      { id: 'home', group: 'navigation', label: t('palette.goHome'), icon: Home, hint: 'G O', run: go(() => void navigate({ to: '/' })) },
      { id: 'inbox', group: 'navigation', label: t('palette.goInbox'), icon: Inbox, hint: 'G I', run: go(() => void navigate({ to: '/inbox' })) },
      { id: 'roadmap', group: 'navigation', label: t('palette.goRoadmap'), icon: Map, hint: 'G R', run: go(() => void navigate({ to: '/roadmap' })) },
      { id: 'trash', group: 'navigation', label: t('palette.goTrash'), icon: Trash2, run: go(() => void navigate({ to: '/trash' })) },
      { id: 'new-ticket', group: 'actions', label: t('palette.newTicket'), icon: Plus, hint: 'C', run: go(() => openNewTicket()) },
      ...(isDesktop()
        ? [{ id: 'capture', group: 'actions' as const, label: t('palette.capture'), icon: Zap, hint: captureShortcut, run: go(() => void shell.showCapture()) }]
        : []),
      { id: 'new-project', group: 'actions', label: t('palette.newProject'), icon: FolderKanban, run: go(onNewProject) },
      {
        id: 'theme',
        group: 'actions',
        label: t('palette.toggleTheme', { theme: t(`palette.themes.${isDark ? 'light' : 'dark'}`) }),
        icon: isDark ? Sun : Moon,
        run: go(() => void setTheme.run(isDark ? 'light' : 'dark')),
      },
      {
        id: 'closed',
        group: 'actions',
        label: isIncludingClosed ? t('palette.excludeClosed') : t('palette.includeClosed'),
        icon: ListFilter,
        hint: formatKeys('Alt+T'),
        run: toggleClosed,
      },
    ];
    for (const project of projects ?? []) {
      for (const tab of PROJECT_TABS) {
        list.push({
          id: `project-${project.key}-${tab}`,
          group: 'projects',
          label: t('palette.projectTab', { project: project.name, tab: t(`palette.tabs.${tab}`) }),
          icon: null,
          color: project.color,
          hint: tab === 'board' ? project.key : undefined,
          run: go(() => void navigate({ to: '/projects/$key/$tab', params: { key: project.key, tab } })),
        });
      }
    }
    for (const section of SETTINGS_SECTIONS) {
      list.push({
        id: `settings-${section}`,
        group: 'settings',
        label: t(`settings.sections.${section}`),
        icon: Settings,
        run: go(() => void navigate({ to: '/settings/$section', params: { section } })),
      });
    }
    return list;
    // The entries change with what they show; the callbacks they hold only close the palette and act.
  }, [t, projects, isDark, isIncludingClosed, navigate, openNewTicket, formatKeys, captureShortcut]);
}
