// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The navigation: inbox with its count, overview, roadmap, projects (favorites first, archived folded), settings.

import { Link, useLocation } from '@tanstack/react-router';
import { cn } from 'cn';
import { ChevronRight, Home, Inbox, Map, Plus, Search, Settings, Star } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { Logo } from '@/components/Logo';
import { NewProjectDialog } from '@/components/NewProjectDialog';
import { useActors, useOverview, useProjects } from '@/lib/queries';
import { useUi } from '@/lib/ui';

const item = 'flex h-[34px] items-center gap-2.5 rounded-lg px-2.5 text-[13.5px] text-foreground hover:bg-card/70';
const active = 'bg-card font-medium shadow-[0_0_0_1px_var(--border)]';

export function Sidebar() {
  const { t } = useTranslation();
  const location = useLocation();
  const { openPalette } = useUi();
  const { data: overview } = useOverview();
  const { data: projects } = useProjects(true);
  const { data: actors } = useActors();
  const [isArchivedOpen, setArchivedOpen] = useState(false);
  const [isCreating, setCreating] = useState(false);
  const human = actors?.find((a) => a.kind === 'human');
  const live = (projects ?? []).filter((p) => !p.archived_at);
  const archived = (projects ?? []).filter((p) => p.archived_at);
  const path = location.pathname;

  return (
    <nav
      aria-label={t('sidebar.label')}
      className="flex h-full w-60 shrink-0 flex-col gap-4 overflow-y-auto border-r bg-sidebar px-3 py-4"
    >
      <div className="flex items-center gap-2.5 px-2">
        <Logo size={22} />
        <span className="text-[15px] font-semibold tracking-tight">Waypoint</span>
      </div>

      <button
        type="button"
        onClick={openPalette}
        className="flex h-9 items-center gap-2 rounded-lg border bg-card px-2.5 text-[13px] text-subtle"
      >
        <Search size={15} aria-hidden="true" />
        <span className="flex-1 text-left">{t('common.search')}</span>
        <span className="font-mono text-[11px] text-muted-foreground">⌘K</span>
      </button>

      <div className="flex flex-col gap-0.5">
        <Link to="/" className={cn(item, path === '/' && active)}>
          <Home size={16} aria-hidden="true" />
          <span className="flex-1">{t('common.nav.home')}</span>
        </Link>
        <Link to="/inbox" className={cn(item, path === '/inbox' && active)}>
          <Inbox size={16} aria-hidden="true" />
          <span className="flex-1">{t('common.nav.inbox')}</span>
          {(overview?.inbox_count ?? 0) > 0 && (
            <span className="rounded-full bg-foreground px-1.5 text-[11px] font-semibold text-background">
              {overview?.inbox_count}
            </span>
          )}
        </Link>
        <Link to="/roadmap" className={cn(item, path === '/roadmap' && active)}>
          <Map size={16} aria-hidden="true" />
          <span className="flex-1">{t('common.nav.roadmap')}</span>
        </Link>
      </div>

      <div className="flex flex-col gap-0.5">
        <div className="flex items-center px-2.5 pb-1.5 text-xs font-medium text-muted-foreground">
          <span className="flex-1">{t('common.nav.projects')}</span>
          <button
            type="button"
            aria-label={t('common.nav.newProject')}
            title={t('common.nav.newProject')}
            onClick={() => setCreating(true)}
            className="grid size-6 place-items-center rounded-md hover:bg-card"
          >
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        {live.length === 0 && <span className="px-2.5 py-1 text-xs text-faint">{t('sidebar.noProjects')}</span>}
        {live.map((project) => {
          const isActive = path.startsWith(`/projects/${project.key}/`);
          return (
            <Link
              key={project.id}
              to="/projects/$key/$tab"
              params={{ key: project.key, tab: 'board' }}
              className={cn(item, 'h-8', isActive && active)}
            >
              <ProjectSquare color={project.color} />
              <span className="flex-1 truncate text-[13px]">{project.name}</span>
              {project.is_favorite && <Star size={11} className="text-muted-foreground" aria-label={t('sidebar.favorite')} />}
              <span className="font-mono text-[11px] text-muted-foreground">{project.key}</span>
            </Link>
          );
        })}
        {archived.length > 0 && (
          <>
            <button
              type="button"
              aria-expanded={isArchivedOpen}
              onClick={() => setArchivedOpen((open) => !open)}
              className="mt-1 flex items-center gap-1.5 px-2.5 py-1 text-xs text-muted-foreground"
            >
              <ChevronRight size={12} className={cn('transition-transform', isArchivedOpen && 'rotate-90')} aria-hidden="true" />
              {t('common.nav.archived')} · {archived.length}
            </button>
            {isArchivedOpen &&
              archived.map((project) => (
                <Link
                  key={project.id}
                  to="/projects/$key/$tab"
                  params={{ key: project.key, tab: 'board' }}
                  className={cn(item, 'h-8 text-muted-foreground')}
                >
                  <ProjectSquare color={project.color} />
                  <span className="flex-1 truncate text-[13px]">{project.name}</span>
                </Link>
              ))}
          </>
        )}
      </div>

      <div className="mt-auto flex items-center gap-2.5 border-t px-2.5 pt-3">
        <span className="grid size-[26px] place-items-center rounded-full bg-foreground text-xs font-semibold text-background">
          {(human?.display_name ?? '?').slice(0, 1).toUpperCase()}
        </span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-[13px] font-medium">{human?.display_name}</span>
          <span className="text-[11px] text-muted-foreground">{t('sidebar.localProfile')}</span>
        </span>
        <Link
          to="/settings/$section"
          params={{ section: 'statuses' }}
          aria-label={t('common.nav.settings')}
          title={t('common.nav.settings')}
          className={cn('grid size-[30px] place-items-center rounded-lg hover:bg-card', path.startsWith('/settings') && active)}
        >
          <Settings size={16} aria-hidden="true" />
        </Link>
      </div>
      <NewProjectDialog open={isCreating} onOpenChange={setCreating} />
    </nav>
  );
}
