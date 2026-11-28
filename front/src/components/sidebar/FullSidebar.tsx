// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The navigation at full width: names next to the icons, favorites marked, archived projects folded,
// and the person with the workspace they act in at the bottom.

import { Link } from '@tanstack/react-router';
import { cn } from 'cn';
import { ChevronRight, LogOut, Plus, Search, Settings, Star } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { Logo } from '@/components/Logo';
import { ProfileSwitcher } from '@/components/ProfileSwitcher';
import { useCurrentActor } from '@/lib/queries';
import { useFormatShortcut } from '@/lib/keyboard';
import { useCapabilities, useSession } from '@/lib/session';

import { activeItem, NAV_LINKS, type SidebarShapeProps } from './use-sidebar';

const item = 'flex h-[34px] items-center gap-2.5 rounded-lg px-2.5 text-[13.5px] text-foreground hover:bg-card/70';

/** Where the person works: the server, a remote profile, or this machine. */
function useWorkspaceLabel() {
  const { t } = useTranslation();
  const session = useSession();
  if (session.mode === 'web') return t('sidebar.serverProfile');
  if (session.mode === 'remote') return t('sidebar.remoteProfile', { name: session.profile });
  return t('sidebar.localProfile');
}

function Person() {
  const { t } = useTranslation();
  const { data: human } = useCurrentActor();
  const { canSwitchProfile, signOut } = useCapabilities();
  const workspace = useWorkspaceLabel();
  return (
    <>
      <span className="grid size-[26px] place-items-center rounded-full bg-foreground text-xs font-semibold text-background">
        {(human?.display_name ?? '?').slice(0, 1).toUpperCase()}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-[13px] font-medium">{human?.display_name}</span>
        <span className="text-[11px] text-muted-foreground">{workspace}</span>
      </span>
      {signOut && (
        <button
          type="button"
          onClick={() => void signOut()}
          aria-label={t('sidebar.signOut')}
          title={t('sidebar.signOut')}
          className="grid size-[30px] place-items-center rounded-lg hover:bg-card"
        >
          <LogOut size={16} aria-hidden="true" />
        </button>
      )}
      {canSwitchProfile && <ProfileSwitcher />}
    </>
  );
}

export function FullSidebar({ data, toggleButton, onSearch, onNewProject, children }: SidebarShapeProps) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { path, inboxCount, live, archived, isArchivedOpen } = data;

  return (
    <nav
      aria-label={t('sidebar.label')}
      className="flex h-full w-60 shrink-0 flex-col gap-4 overflow-y-auto border-r bg-sidebar px-3 py-4"
    >
      <div className="flex items-center gap-2.5 px-2">
        <Logo size={22} />
        <span className="flex-1 text-[15px] font-semibold tracking-tight">Waypoint</span>
        {toggleButton}
      </div>

      <button
        type="button"
        onClick={onSearch}
        className="flex h-9 items-center gap-2 rounded-lg border bg-card px-2.5 text-[13px] text-subtle"
      >
        <Search size={15} aria-hidden="true" />
        <span className="flex-1 text-left">{t('common.search')}</span>
        <span className="font-mono text-[11px] text-muted-foreground">{formatKeys('CommandOrControl+K')}</span>
      </button>

      <div className="flex flex-col gap-0.5">
        {NAV_LINKS.map((link) => (
          <Link key={link.to} to={link.to} className={cn(item, path === link.to && activeItem)}>
            <link.icon size={16} aria-hidden="true" />
            <span className="flex-1">{t(link.labelKey)}</span>
            {link.to === '/inbox' && inboxCount > 0 && (
              <span className="rounded-full bg-foreground px-1.5 text-[11px] font-semibold text-background">{inboxCount}</span>
            )}
          </Link>
        ))}
      </div>

      <div className="flex flex-col gap-0.5">
        <div className="flex items-center px-2.5 pb-1.5 text-xs font-medium text-muted-foreground">
          <span className="flex-1">{t('common.nav.projects')}</span>
          <button
            type="button"
            aria-label={t('common.nav.newProject')}
            title={t('common.nav.newProject')}
            onClick={onNewProject}
            className="grid size-6 place-items-center rounded-md hover:bg-card"
          >
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        {live.length === 0 && <span className="px-2.5 py-1 text-xs text-faint">{t('sidebar.noProjects')}</span>}
        {live.map((project) => (
          <Link
            key={project.id}
            to="/projects/$key/$tab"
            params={{ key: project.key, tab: 'board' }}
            data-context-project={project.key}
            className={cn(item, 'h-8', data.isProjectActive(project.key) && activeItem)}
          >
            <ProjectSquare color={project.color} />
            <span className="flex-1 truncate text-[13px]">{project.name}</span>
            {project.is_favorite && <Star size={11} className="text-muted-foreground" aria-label={t('sidebar.favorite')} />}
            <span className="font-mono text-[11px] text-muted-foreground">{project.key}</span>
          </Link>
        ))}
        {archived.length > 0 && (
          <>
            <button
              type="button"
              aria-expanded={isArchivedOpen}
              onClick={data.toggleArchived}
              className="mt-1 flex items-center gap-1.5 px-2.5 py-1 text-xs text-muted-foreground"
            >
              <ChevronRight size={12} className={cn('transition-transform', isArchivedOpen && 'rotate-90')} aria-hidden="true" />
              {t('common.nav.archived')} - {archived.length}
            </button>
            {isArchivedOpen &&
              archived.map((project) => (
                <Link
                  key={project.id}
                  to="/projects/$key/$tab"
                  params={{ key: project.key, tab: 'board' }}
                  data-context-project={project.key}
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
        <Person />
        <Link
          to="/settings/$section"
          params={{ section: 'statuses' }}
          aria-label={t('common.nav.settings')}
          title={t('common.nav.settings')}
          className={cn('grid size-[30px] place-items-center rounded-lg hover:bg-card', data.isSettingsActive && activeItem)}
        >
          <Settings size={16} aria-hidden="true" />
        </Link>
      </div>
      {children}
    </nav>
  );
}
