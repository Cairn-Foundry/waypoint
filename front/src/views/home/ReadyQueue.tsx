// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The ready queue: what anyone can take now, grouped by project, highest priority first.

import { useNavigate } from '@tanstack/react-router';
import type { OverviewProject, TicketSummary } from '@waypoint/client';
import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { TicketCard } from '@/components/TicketCard';
import { Button } from '@/components/ui/button';
import { useOpenTicket } from '@/lib/ui';

const RANK = { urgent: 4, high: 3, medium: 2, low: 1, none: 0 } as const;

export function groupReady(ready: TicketSummary[], projects: OverviewProject[]) {
  const groups = new Map<string, TicketSummary[]>();
  for (const ticket of ready) {
    const key = ticket.project_id ?? '';
    const list = groups.get(key) ?? [];
    list.push(ticket);
    groups.set(key, list);
  }
  return projects
    .filter((item) => groups.has(item.project.id))
    .map((item) => ({
      project: item.project,
      tickets: [...(groups.get(item.project.id) ?? [])].sort((a, b) => RANK[b.priority] - RANK[a.priority]),
    }));
}

export function ReadyQueue({ ready, projects }: { ready: TicketSummary[]; projects: OverviewProject[] }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { openKey, open } = useOpenTicket();
  const groups = useMemo(() => groupReady(ready, projects), [ready, projects]);
  const toRefine = projects.reduce((sum, item) => sum + item.project.counts.draft, 0);
  const firstWithDrafts = projects.find((item) => item.project.counts.draft > 0)?.project.key;

  return (
    <section aria-labelledby="ready-title" className="flex min-w-0 flex-[3_1_560px] flex-col gap-3">
      <div className="flex items-center gap-2">
        <span aria-hidden="true" className="size-2 rounded-full bg-ready" />
        <h2 id="ready-title" className="m-0 text-sm font-semibold">
          {t('home.readyQueue')}
        </h2>
        <span className="text-xs text-muted-foreground">{t('home.readyQueueHint')}</span>
      </div>
      {groups.length === 0 ? (
        <div className="flex flex-col items-start gap-2 rounded-[10px] border bg-card p-4">
          <p className="m-0 text-sm font-semibold">{t('home.readyEmptyTitle')}</p>
          <p className="m-0 text-xs text-muted-foreground">
            {toRefine > 0 ? t('home.readyEmptyBody', { count: toRefine }) : t('home.readyEmptyNone')}
          </p>
          {firstWithDrafts && (
            <Button
              size="sm"
              variant="outline"
              onClick={() => void navigate({ to: '/projects/$key/$tab', params: { key: firstWithDrafts, tab: 'board' } })}
            >
              {t('home.readyEmptyTitle')}
            </Button>
          )}
        </div>
      ) : (
        groups.map(({ project, tickets }) => (
          <div key={project.id} className="flex flex-col gap-2">
            <h3 className="m-0 flex items-center gap-2 text-xs font-medium text-subtle">
              <ProjectSquare color={project.color} size={8} />
              {project.name}
              <span className="text-muted-foreground">{tickets.length}</span>
            </h3>
            <div className="grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3">
              {tickets.map((ticket) => (
                <TicketCard key={ticket.id} ticket={ticket} showProject isSelected={ticket.key === openKey} onOpen={open} />
              ))}
            </div>
          </div>
        ))
      )}
    </section>
  );
}
