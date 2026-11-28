// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The detail of a milestone: its goal, its dates and state, its progress and its tickets.

import type { Milestone, MilestonePatch, MilestoneState, Project } from '@waypoint/client';
import { useTranslation } from 'react-i18next';

import { PriorityBars, ProjectSquare, StatusDot } from '@/components/bits';
import { Markdown } from '@/components/Markdown';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { statusOf } from '@/lib/config';
import { useAction, useConfiguration, useTickets } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

const STATES: MilestoneState[] = ['planned', 'active', 'done', 'cancelled'];

export function MilestoneDialog({
  milestone,
  project,
  onClose,
}: {
  milestone: Milestone | null;
  project: Project | undefined;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { open } = useOpenTicket();
  const filter = { project: milestone?.project_key ?? '', milestone: milestone?.id ?? '' };
  const { data: tickets = [] } = useTickets(filter, milestone !== null);
  const update = useAction((client, id: string, patch: MilestonePatch) => client.updateMilestone(id, patch));

  const save = (patch: MilestonePatch) => {
    if (milestone) void update.run(milestone.id, patch);
  };
  const { done, total } = milestone?.progress ?? { done: 0, total: 0 };

  return (
    <Dialog open={milestone !== null} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-xl">
        {milestone && (
          <>
            <DialogHeader>
              <DialogDescription className="flex items-center gap-2">
                {project && <ProjectSquare color={project.color} />}
                {project?.name}
              </DialogDescription>
              <DialogTitle>{milestone.name}</DialogTitle>
            </DialogHeader>
            <section className="flex flex-col gap-1.5">
              <h3 className="m-0 text-xs font-semibold text-muted-foreground">{t('roadmap.detail.goal')}</h3>
              {milestone.goal.trim() ? (
                <Markdown text={milestone.goal} />
              ) : (
                <p className="m-0 text-[13px] text-faint">{t('roadmap.detail.noGoal')}</p>
              )}
            </section>
            <section className="flex flex-wrap items-end gap-3">
              <label className="flex flex-col gap-1 text-xs text-muted-foreground">
                {t('roadmap.detail.start')}
                <Input
                  type="date"
                  value={milestone.start_date ?? ''}
                  max={milestone.target_date ?? undefined}
                  onChange={(event) => save({ start_date: event.target.value || null })}
                  className="w-40"
                />
              </label>
              <label className="flex flex-col gap-1 text-xs text-muted-foreground">
                {t('roadmap.detail.target')}
                <Input
                  type="date"
                  value={milestone.target_date ?? ''}
                  min={milestone.start_date ?? undefined}
                  onChange={(event) => save({ target_date: event.target.value || null })}
                  className="w-40"
                />
              </label>
              <label className="flex flex-col gap-1 text-xs text-muted-foreground">
                {t('roadmap.detail.state')}
                <select
                  value={milestone.state}
                  onChange={(event) => save({ state: event.target.value as MilestoneState })}
                  className="h-9 rounded-md border bg-card px-2 text-sm text-foreground"
                >
                  {STATES.map((state) => (
                    <option key={state} value={state}>
                      {t(`roadmap.detail.states.${state}`)}
                    </option>
                  ))}
                </select>
              </label>
              {(milestone.start_date || milestone.target_date) && (
                <Button variant="ghost" size="sm" onClick={() => save({ start_date: null, target_date: null })}>
                  {t('roadmap.detail.clearDates')}
                </Button>
              )}
            </section>
            <section className="flex flex-col gap-1.5">
              <h3 className="m-0 text-xs font-semibold text-muted-foreground">{t('roadmap.detail.progress')}</h3>
              <div className="flex items-center gap-3">
                <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-border">
                  <span
                    className="block h-1.5"
                    style={{ width: `${total === 0 ? 0 : (done / total) * 100}%`, background: project?.color ?? 'var(--done)' }}
                  />
                </span>
                <span className="text-xs text-subtle">{t('roadmap.detail.progressValue', { done, total })}</span>
              </div>
            </section>
            <section className="flex flex-col gap-1.5">
              <h3 className="m-0 text-xs font-semibold text-muted-foreground">{t('roadmap.detail.tickets')}</h3>
              {tickets.length === 0 ? (
                <p className="m-0 text-[13px] text-faint">{t('roadmap.detail.noTickets')}</p>
              ) : (
                <ul className="m-0 flex list-none flex-col divide-y divide-line rounded-lg border p-0">
                  {tickets.map((ticket) => {
                    const status = statusOf(config, ticket.status_id);
                    return (
                      <li key={ticket.id}>
                        <button
                          type="button"
                          onClick={() => {
                            onClose();
                            open(ticket.key);
                          }}
                          className="flex w-full items-center gap-2.5 px-3 py-2 text-left hover:bg-muted/50"
                        >
                          <StatusDot color={status?.color ?? '#71717A'} />
                          <span className="w-20 shrink-0 font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
                          <span className="min-w-0 flex-1 truncate text-[13px]">{ticket.title}</span>
                          <PriorityBars priority={ticket.priority} />
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
