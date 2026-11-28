// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The header of a project: its mark, name and key, its active milestone, and the four views.

import { Link } from '@tanstack/react-router';
import type { ProjectDetail } from '@waypoint/client';
import { cn } from 'cn';
import { Flag } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { PROJECT_TABS, type ProjectTab } from '@/router';

export function ProjectHeader({ detail, tab }: { detail: ProjectDetail; tab: ProjectTab }) {
  const { t } = useTranslation();
  const { project } = detail;
  const active =
    detail.milestones.find((m) => !m.archived_at && m.state === 'active') ??
    detail.milestones.find((m) => !m.archived_at && m.state === 'planned');
  const percent = active && active.progress.total > 0 ? (active.progress.done / active.progress.total) * 100 : 0;
  return (
    <header className="flex flex-col gap-3.5">
      <div className="flex flex-wrap items-center gap-3">
        <span aria-hidden="true" className="grid size-8 place-items-center rounded-lg text-sm font-semibold text-white ring-1 ring-foreground/15 ring-inset" style={{ background: project.color }}>
          {project.name.slice(0, 1).toUpperCase()}
        </span>
        <h1 className="m-0 text-[22px] font-semibold tracking-tight">{project.name}</h1>
        <span className="rounded-md bg-muted px-1.5 font-mono text-xs text-muted-foreground">{project.key}</span>
        {active && (
          <span className="ml-auto flex items-center gap-2 text-xs text-subtle">
            <Flag size={13} aria-hidden="true" />
            {active.name}
            <span className="h-1.5 w-20 overflow-hidden rounded-full bg-border" role="img" aria-label={`${active.progress.done} / ${active.progress.total}`}>
              <span className="block h-full rounded-full" style={{ width: `${percent}%`, background: project.color }} />
            </span>
            {active.progress.done} / {active.progress.total}
          </span>
        )}
      </div>
      <nav aria-label={t('project.tabs.label')} className="flex gap-1 border-b">
        {PROJECT_TABS.map((name) => (
          <Link
            key={name}
            to="/projects/$key/$tab"
            params={{ key: project.key, tab: name }}
            aria-current={tab === name ? 'page' : undefined}
            className={cn(
              '-mb-px border-b-2 px-3 pb-2 text-[13px] font-medium',
              tab === name ? 'border-foreground text-foreground' : 'border-transparent text-muted-foreground hover:text-foreground',
            )}
          >
            {t(`project.tabs.${name}`)}
          </Link>
        ))}
      </nav>
    </header>
  );
}
