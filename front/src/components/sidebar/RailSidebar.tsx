// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The navigation folded into a column of icons; every icon carries its name for screen readers.

import { Link } from '@tanstack/react-router';
import { cn } from 'cn';
import { LogOut, Plus, Search, Settings } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { Logo } from '@/components/Logo';
import { ProfileSwitcher } from '@/components/ProfileSwitcher';
import { useCapabilities } from '@/lib/session';
import { useFormatShortcut } from '@/lib/keyboard';

import { activeItem, NAV_LINKS, type SidebarShapeProps } from './use-sidebar';

const railItem = 'relative grid size-9 place-items-center rounded-lg text-foreground hover:bg-card/70';

export function RailSidebar({ data, toggleButton, onSearch, onNewProject, children }: SidebarShapeProps) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { canSwitchProfile, signOut } = useCapabilities();
  const { path, inboxCount } = data;
  const searchLabel = `${t('common.search')} (${formatKeys('CommandOrControl+K', { isSpoken: true })})`;
  return (
    <nav
      aria-label={t('sidebar.label')}
      className="flex h-full w-14 shrink-0 flex-col items-center gap-3 overflow-y-auto border-r bg-sidebar py-4"
    >
      <Logo size={22} title="Waypoint" />
      <button
        type="button"
        onClick={onSearch}
        aria-label={searchLabel}
        title={searchLabel}
        className="grid size-9 place-items-center rounded-lg border bg-card text-subtle"
      >
        <Search size={15} aria-hidden="true" />
      </button>
      <div className="flex flex-col items-center gap-0.5">
        {NAV_LINKS.map((link) => {
          const hasCount = link.to === '/inbox' && inboxCount > 0;
          const label = hasCount ? `${t(link.labelKey)} (${inboxCount})` : t(link.labelKey);
          return (
            <Link key={link.to} to={link.to} aria-label={label} title={label} className={cn(railItem, path === link.to && activeItem)}>
              <link.icon size={16} aria-hidden="true" />
              {hasCount && (
                <span
                  aria-hidden="true"
                  className="absolute -top-0.5 -right-0.5 min-w-4 rounded-full bg-foreground px-1 text-center text-[10px] leading-4 font-semibold text-background"
                >
                  {inboxCount > 99 ? '99+' : inboxCount}
                </span>
              )}
            </Link>
          );
        })}
      </div>
      <div className="flex flex-col items-center gap-0.5">
        {data.live.map((project) => (
          <Link
            key={project.id}
            to="/projects/$key/$tab"
            params={{ key: project.key, tab: 'board' }}
            data-context-project={project.key}
            aria-label={`${project.name} (${project.key})`}
            title={`${project.name} (${project.key})`}
            className={cn(railItem, data.isProjectActive(project.key) && activeItem)}
          >
            <ProjectSquare color={project.color} size={12} />
          </Link>
        ))}
        <button
          type="button"
          aria-label={t('common.nav.newProject')}
          title={t('common.nav.newProject')}
          onClick={onNewProject}
          className={cn(railItem, 'text-muted-foreground')}
        >
          <Plus size={14} aria-hidden="true" />
        </button>
      </div>
      <div className="mt-auto flex flex-col items-center gap-2">
        <Link
          to="/settings/$section"
          params={{ section: 'statuses' }}
          aria-label={t('common.nav.settings')}
          title={t('common.nav.settings')}
          className={cn(railItem, data.isSettingsActive && activeItem)}
        >
          <Settings size={16} aria-hidden="true" />
        </Link>
        {canSwitchProfile && <ProfileSwitcher className={railItem} />}
        {signOut && (
          <button type="button" onClick={() => void signOut()} aria-label={t('sidebar.signOut')} title={t('sidebar.signOut')} className={railItem}>
            <LogOut size={16} aria-hidden="true" />
          </button>
        )}
        {toggleButton}
      </div>
      {children}
    </nav>
  );
}
