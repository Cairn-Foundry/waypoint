// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The tickets being worked on, with who works on them: an agent is drawn apart from a human.

import type { OverviewProject, TicketSummary } from '@waypoint/client';
import { useTranslation } from 'react-i18next';

import { ActorAvatar, BlockedMark, ProjectSquare, StatusDot } from '@/components/bits';
import { useConfiguration } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

export function InProgress({ tickets, projects }: { tickets: TicketSummary[]; projects: OverviewProject[] }) {
  const { t } = useTranslation();
  const { open } = useOpenTicket();
  const { data: config } = useConfiguration();
  const color = config?.statuses.find((s) => s.category === 'in_progress' && s.is_default)?.color ?? '#71717A';
  const colors = new Map(projects.map((item) => [item.project.id, item.project.color]));

  return (
    <section aria-labelledby="progress-title" className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <StatusDot color={color} />
        <h2 id="progress-title" className="m-0 text-sm font-semibold">
          {t('home.inProgress')}
        </h2>
        <span className="text-xs text-muted-foreground">{tickets.length}</span>
      </div>
      {tickets.length === 0 ? (
        <p className="m-0 rounded-[10px] border bg-card p-3 text-xs text-muted-foreground">{t('home.inProgressEmpty')}</p>
      ) : (
        <ul className="m-0 flex list-none flex-col divide-y divide-line overflow-hidden rounded-[10px] border bg-card p-0">
          {tickets.map((ticket) => (
            <li key={ticket.id}>
              <button type="button" data-ticket-key={ticket.key} onClick={() => open(ticket.key)} className="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-muted/50">
                <ProjectSquare color={colors.get(ticket.project_id ?? '') ?? '#71717A'} size={8} />
                <span className="w-20 shrink-0 font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
                <span className="min-w-0 flex-1 truncate text-[13px]">{ticket.title}</span>
                {ticket.is_blocked && <BlockedMark />}
                <span className="flex shrink-0 items-center gap-1.5">
                  {ticket.assignees.length === 0 ? (
                    <span className="text-[11px] text-faint">{t('home.unassigned')}</span>
                  ) : (
                    ticket.assignees.map((actor) => (
                      <span key={actor.id} className="flex items-center gap-1 text-[11px] text-subtle">
                        <ActorAvatar actor={actor} size={18} />
                        {actor.handle}
                      </span>
                    ))
                  )}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
