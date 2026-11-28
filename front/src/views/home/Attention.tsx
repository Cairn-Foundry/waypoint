// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The points of attention: stalled tickets and projects, blocked tickets, late milestones. Each one
// leads where it can be dealt with.

import { useNavigate } from '@tanstack/react-router';
import type { OverviewProject, WatchItem } from '@waypoint/client';
import { Clock, Flag, Lock, type LucideIcon } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { useOpenTicket } from '@/lib/ui';

const LOOK: Record<string, { icon: LucideIcon; tone: string }> = {
  stale_ticket: { icon: Clock, tone: 'bg-warn-soft text-warn-text' },
  stale_project: { icon: Clock, tone: 'bg-warn-soft text-warn-text' },
  blocked_ticket: { icon: Lock, tone: 'bg-late-soft text-late-text' },
  late_milestone: { icon: Flag, tone: 'bg-late-soft text-late-text' },
};

function texts(item: WatchItem, projectName: string, t: ReturnType<typeof useTranslation>['t']) {
  switch (item.kind) {
    case 'stale_ticket':
      return { title: t('home.watch.stale_ticket', { key: item.ticket_key }), meta: `${item.title} - ${t('home.watch.stale_ticket_meta', { count: item.days })}` };
    case 'blocked_ticket':
      return { title: t('home.watch.blocked_ticket', { key: item.ticket_key }), meta: item.title };
    case 'stale_project':
      return { title: t('home.watch.stale_project', { name: item.title }), meta: t('home.watch.stale_project_meta', { count: item.days }) };
    default:
      return {
        title: t('home.watch.late_milestone', { name: item.title }),
        meta: t('home.watch.late_milestone_meta', { project: projectName, count: item.days }),
      };
  }
}

export function Attention({ items, projects }: { items: WatchItem[]; projects: OverviewProject[] }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { open } = useOpenTicket();

  const go = (item: WatchItem) => {
    if (item.ticket_key) open(item.ticket_key);
    else if (item.kind === 'late_milestone') void navigate({ to: '/roadmap' });
    else if (item.project_key) void navigate({ to: '/projects/$key/$tab', params: { key: item.project_key, tab: 'board' } });
  };

  return (
    <section aria-labelledby="attention-title" className="flex min-w-0 flex-[1_1_280px] flex-col gap-3">
      <div className="flex items-center gap-2">
        <span aria-hidden="true" className="size-2 rounded-full bg-warn" />
        <h2 id="attention-title" className="m-0 text-sm font-semibold">
          {t('home.attention')}
        </h2>
      </div>
      {items.length === 0 && <p className="m-0 rounded-[10px] border bg-card p-3 text-xs text-muted-foreground">{t('home.attentionEmpty')}</p>}
      {items.map((item, index) => {
        const look = LOOK[item.kind] ?? LOOK.stale_ticket!;
        const Icon = look.icon;
        const projectName = projects.find((p) => p.project.key === item.project_key)?.project.name ?? item.project_key ?? '';
        const { title, meta } = texts(item, projectName, t);
        return (
          <button
            key={`${item.kind}-${item.ticket_key ?? item.milestone_id ?? item.project_key}-${index}`}
            type="button"
            onClick={() => go(item)}
            className="flex gap-3 rounded-[10px] border bg-card p-3 text-left hover:shadow-sm"
          >
            <span className={`grid size-[30px] shrink-0 place-items-center rounded-lg ${look.tone}`}>
              <Icon size={15} strokeWidth={2.2} aria-hidden="true" />
            </span>
            <span className="flex min-w-0 flex-col gap-0.5">
              <span className="text-[13px] font-medium">{title}</span>
              <span className="truncate text-xs text-muted-foreground">{meta}</span>
            </span>
          </button>
        );
      })}
    </section>
  );
}
