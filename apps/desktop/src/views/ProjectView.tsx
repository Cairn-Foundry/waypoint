// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The project screen: its header, then the board, the list, the milestones or its settings.

import { Navigate, useParams } from '@tanstack/react-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { EmptyState } from '@/components/EmptyState';
import { useProject } from '@/lib/queries';
import { PROJECT_TABS, type ProjectTab } from '@/router';
import { BoardTab } from '@/views/project/BoardTab';
import { emptyFilters, type Filters } from '@/views/project/filters';
import { ListTab } from '@/views/project/ListTab';
import { LotsTab } from '@/views/project/LotsTab';
import { ProjectHeader } from '@/views/project/ProjectHeader';
import { SettingsTab } from '@/views/project/SettingsTab';

export function ProjectView() {
  const { t } = useTranslation();
  const { key, tab } = useParams({ from: '/projects/$key/$tab' });
  const { data: detail, isError } = useProject(key);
  const [filters, setFilters] = useState<Filters>(emptyFilters);

  if (!PROJECT_TABS.includes(tab as ProjectTab)) {
    return <Navigate to="/projects/$key/$tab" params={{ key, tab: 'board' }} replace />;
  }
  if (isError) return <EmptyState title={t('project.notFound')} />;
  if (!detail) return <p className="p-8 text-sm text-muted-foreground">{t('common.loading')}</p>;

  return (
    <div className="flex min-h-full flex-col gap-4 px-6 pt-6 pb-8">
      <ProjectHeader detail={detail} tab={tab as ProjectTab} />
      {detail.project.archived_at && (
        <p role="status" className="m-0 rounded-lg border bg-muted px-3 py-2 text-[13px] text-subtle">
          {t('project.archivedBanner')}
        </p>
      )}
      {tab === 'board' && <BoardTab detail={detail} filters={filters} onFilters={setFilters} />}
      {tab === 'list' && <ListTab detail={detail} filters={filters} onFilters={setFilters} />}
      {tab === 'lots' && <LotsTab detail={detail} />}
      {tab === 'settings' && <SettingsTab detail={detail} />}
    </div>
  );
}
