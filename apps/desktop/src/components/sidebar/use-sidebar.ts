// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// What both shapes of the navigation show: the main links, the projects, where the person is, and
// whether the navigation folds into a rail.

import { useLocation } from '@tanstack/react-router';
import { Home, Inbox, Map } from 'lucide-react';
import { useState } from 'react';

import { useMediaQuery } from '@/lib/hooks';
import { useOverview, useProjects } from '@/lib/queries';
import { readStored, writeStored } from '@/lib/storage';

export const NAV_LINKS = [
  { to: '/', labelKey: 'common.nav.home', icon: Home },
  { to: '/inbox', labelKey: 'common.nav.inbox', icon: Inbox },
  { to: '/roadmap', labelKey: 'common.nav.roadmap', icon: Map },
] as const;

const STORAGE_KEY = 'waypoint.sidebar';
const NARROW = '(max-width: 1100px)';

type Choice = 'full' | 'rail' | null;

function readChoice(): Choice {
  const value = readStored(STORAGE_KEY);
  return value === 'full' || value === 'rail' ? value : null;
}

/** Rail when the person chose it, or when the window is narrow and nothing was chosen. */
export function useRail() {
  const [choice, setChoice] = useState<Choice>(readChoice);
  const isNarrow = useMediaQuery(NARROW);
  const isRail = choice ? choice === 'rail' : isNarrow;
  const toggle = () => {
    const next = isRail ? 'full' : 'rail';
    setChoice(next);
    writeStored(STORAGE_KEY, next);
  };
  return { isRail, toggle };
}

export function useSidebarData() {
  const path = useLocation().pathname;
  const { data: overview } = useOverview();
  const { data: projects = [] } = useProjects(true);
  // Kept here, above both shapes, so the archived projects stay open across a fold of the rail.
  const [isArchivedOpen, setArchivedOpen] = useState(false);
  return {
    path,
    inboxCount: overview?.inbox_count ?? 0,
    live: projects.filter((project) => !project.archived_at),
    archived: projects.filter((project) => project.archived_at),
    isProjectActive: (key: string) => path.startsWith(`/projects/${key}/`),
    isSettingsActive: path.startsWith('/settings'),
    isArchivedOpen,
    toggleArchived: () => setArchivedOpen((open) => !open),
  };
}

export type SidebarData = ReturnType<typeof useSidebarData>;

/** The highlight of the place the person is at, in both shapes. */
export const activeItem = 'bg-card font-medium shadow-[0_0_0_1px_var(--border)]';

/** What the full sidebar and the rail both receive from the Sidebar that picks between them. */
export interface SidebarShapeProps {
  data: SidebarData;
  toggleButton: React.ReactNode;
  onSearch: () => void;
  onNewProject: () => void;
  /** The dialogs the navigation opens. */
  children: React.ReactNode;
}
