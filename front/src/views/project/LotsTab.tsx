// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The milestones of a project, in their order: goal, dates, progress by category, their tickets.

import { Link } from '@tanstack/react-router';
import type { Category, Milestone, MilestonePatch, MilestoneState, NewMilestone, ProjectDetail, TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { ArrowDown, ArrowUp, Archive, Calendar, Pencil } from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '@/components/ConfirmDialog';
import { DatePicker } from '@/components/DatePicker';
import { EmptyState } from '@/components/EmptyState';
import { OptionSelect } from '@/components/OptionSelect';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { formatDay } from '@/lib/dates';
import { useAction, useConfiguration, useTickets } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

const STATES: MilestoneState[] = ['planned', 'active', 'done', 'cancelled'];
const SEGMENTS: Category[] = ['done', 'in_progress', 'ready', 'draft', 'triage'];

function MilestoneDialog({
  project,
  milestone,
  onClose,
}: {
  project: string;
  milestone: Milestone | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState(milestone?.name ?? '');
  const [goal, setGoal] = useState(milestone?.goal ?? '');
  const [start, setStart] = useState(milestone?.start_date ?? '');
  const [target, setTarget] = useState(milestone?.target_date ?? '');
  const [state, setState] = useState<MilestoneState>(milestone?.state ?? 'planned');
  const save = useAction(
    async (client) => {
      if (milestone) {
        const patch: MilestonePatch = { name: name.trim(), goal, start_date: start || null, target_date: target || null, state };
        return client.updateMilestone(milestone.id, patch);
      }
      const input: NewMilestone = { project, name: name.trim(), goal };
      if (start) input.start_date = start;
      if (target) input.target_date = target;
      return client.createMilestone(input);
    },
    { onSuccess: onClose },
  );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{milestone ? t('project.lots.edit') : t('project.lots.create')}</DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            if (name.trim()) void save.run();
          }}
        >
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="milestone-name">{t('project.lots.name')}</Label>
            <Input id="milestone-name" autoFocus maxLength={80} value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="milestone-goal">{t('project.lots.goal')}</Label>
            <Textarea id="milestone-goal" rows={3} value={goal} onChange={(e) => setGoal(e.target.value)} />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="milestone-start">{t('project.lots.start')}</Label>
              <DatePicker id="milestone-start" value={start} max={target || undefined} onChange={setStart} />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="milestone-target">{t('project.lots.target')}</Label>
              <DatePicker id="milestone-target" value={target} min={start || undefined} onChange={setTarget} />
            </div>
          </div>
          {milestone && (
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="milestone-state">{t('project.lots.state')}</Label>
              <OptionSelect
                id="milestone-state"
                className="w-full"
                value={state}
                onValueChange={(value) => setState(value as MilestoneState)}
                options={STATES.map((value) => ({ value, label: t(`project.lots.states.${value}`) }))}
              />
            </div>
          )}
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              {t('common.actions.cancel')}
            </Button>
            <Button type="submit" disabled={!name.trim() || save.isPending}>
              {milestone ? t('common.actions.save') : t('common.actions.create')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function MilestoneItem({
  milestone,
  tickets,
  upAfter,
  downAfter,
  color,
  onEdit,
}: {
  milestone: Milestone;
  tickets: TicketSummary[];
  /** Where the milestone lands when moved up or down: the id it follows, `null` for first, `undefined` when it cannot move. */
  upAfter: string | null | undefined;
  downAfter: string | undefined;
  color: string;
  onEdit: () => void;
}) {
  const { t, i18n } = useTranslation();
  const { open } = useOpenTicket();
  const { data: config } = useConfiguration();
  const colorOf = (category: Category) =>
    config?.statuses.find((s) => s.category === category && s.is_default)?.color ?? 'var(--border)';
  const move = useAction((client, after: string | null) => client.moveMilestone(milestone.id, after));
  const archive = useAction((client) => client.archiveMilestone(milestone.id, true));
  const [isConfirmingArchive, setConfirmingArchive] = useState(false);
  const live = tickets.filter((ticket) => ticket.category !== 'cancelled');
  const percent = milestone.progress.total > 0 ? Math.round((milestone.progress.done / milestone.progress.total) * 100) : 0;
  const format = (date: string) => formatDay(date, i18n.language, { day: 'numeric', month: 'short' });
  const dates =
    milestone.start_date || milestone.target_date
      ? `${milestone.start_date ? format(milestone.start_date) : '...'} - ${milestone.target_date ? format(milestone.target_date) : '...'}`
      : t('project.lots.noDates');
  const isDone = milestone.state === 'done';
  const isActive = milestone.state === 'active';
  const shown = tickets.slice(0, 8);

  return (
    <li className="flex gap-4">
      <div aria-hidden="true" className="flex w-5 flex-col items-center pt-5">
        <span
          className={cn('size-3.5 rounded-full border-2', isDone ? 'border-done bg-done' : isActive ? 'border-foreground bg-card' : 'border-border bg-card')}
          style={isActive ? { borderColor: color } : undefined}
        />
        <span className="w-px flex-1 bg-border" />
      </div>
      <article className="mb-3 flex min-w-0 flex-1 flex-col gap-3 rounded-xl border bg-card p-4">
        <div className="flex flex-wrap items-center gap-2.5">
          <h2 className="m-0 text-[15px] font-semibold">{milestone.name}</h2>
          <span className={cn('rounded-full px-2 py-px text-[11px] font-medium', isActive ? 'bg-ready-soft text-ready-text' : 'bg-muted text-subtle')}>
            {t(`project.lots.states.${milestone.state}`)}
          </span>
          <span className={cn('flex items-center gap-1 text-xs', milestone.is_late ? 'font-medium text-late-text' : 'text-muted-foreground')}>
            <Calendar size={12} aria-hidden="true" />
            {dates}
            {milestone.is_late && ` - ${t('project.lots.late')}`}
          </span>
          <span className="ml-auto text-xs font-medium text-subtle">{t('project.lots.progress', { done: milestone.progress.done, total: milestone.progress.total })}</span>
          <span className="flex gap-0.5">
            <Button size="icon-xs" variant="ghost" disabled={upAfter === undefined} aria-label={t('project.lots.moveUp', { name: milestone.name })} onClick={() => upAfter !== undefined && void move.run(upAfter)}>
              <ArrowUp aria-hidden="true" />
            </Button>
            <Button size="icon-xs" variant="ghost" disabled={downAfter === undefined} aria-label={t('project.lots.moveDown', { name: milestone.name })} onClick={() => downAfter !== undefined && void move.run(downAfter)}>
              <ArrowDown aria-hidden="true" />
            </Button>
            <Button size="icon-xs" variant="ghost" aria-label={t('project.lots.edit')} onClick={onEdit}>
              <Pencil aria-hidden="true" />
            </Button>
            <Button size="icon-xs" variant="ghost" aria-label={t('project.lots.archive')} onClick={() => setConfirmingArchive(true)}>
              <Archive aria-hidden="true" />
            </Button>
          </span>
        </div>
        {milestone.goal && <p className="m-0 text-[13px] leading-relaxed text-subtle">{milestone.goal}</p>}
        {live.length > 0 ? (
          <>
            <div className="flex h-2 overflow-hidden rounded-full bg-border" role="img" aria-label={`${percent} %`}>
              {SEGMENTS.map((category) => {
                const count = live.filter((ticket) => ticket.category === category).length;
                return count > 0 ? <span key={category} style={{ width: `${(count / live.length) * 100}%`, background: colorOf(category) }} /> : null;
              })}
            </div>
            <div className="flex flex-wrap gap-3 text-[11px] text-muted-foreground">
              {SEGMENTS.map((category) => {
                const count = live.filter((ticket) => ticket.category === category).length;
                return count > 0 ? (
                  <span key={category} className="flex items-center gap-1.5">
                    <span aria-hidden="true" className="size-2 rounded-full" style={{ background: colorOf(category) }} />
                    {count} {t(`common.categories.${category}`)}
                  </span>
                ) : null;
              })}
            </div>
            <div className="flex flex-wrap gap-1.5">
              {shown.map((ticket) => (
                <button
                  key={ticket.key}
                  type="button"
                  data-ticket-key={ticket.key}
                  title={ticket.title}
                  onClick={() => open(ticket.key)}
                  className="flex items-center gap-1.5 rounded-md border px-2 py-0.5 font-mono text-[11px] hover:bg-muted"
                >
                  {ticket.key}
                </button>
              ))}
              {tickets.length > shown.length && (
                <span className="px-1 text-[11px] text-muted-foreground">{t('project.lots.more', { count: tickets.length - shown.length })}</span>
              )}
            </div>
          </>
        ) : (
          <p className="m-0 rounded-lg border border-dashed px-3 py-2 text-xs text-muted-foreground">{t('project.lots.empty')}</p>
        )}
      </article>
      <ConfirmDialog
        open={isConfirmingArchive}
        onOpenChange={setConfirmingArchive}
        title={t('project.lots.archiveTitle', { name: milestone.name })}
        description={t('project.lots.archiveBody')}
        confirmLabel={t('project.lots.archive')}
        onConfirm={() => void archive.run()}
      />
    </li>
  );
}

export function LotsTab({ detail }: { detail: ProjectDetail }) {
  const { t } = useTranslation();
  const { data: tickets } = useTickets({ project: detail.project.key });
  const [editing, setEditing] = useState<Milestone | 'new' | null>(null);
  const milestones = detail.milestones.filter((m) => !m.archived_at);
  const byMilestone = useMemo(() => {
    const map = new Map<string, TicketSummary[]>();
    for (const ticket of tickets ?? []) {
      if (!ticket.milestone_id) continue;
      const list = map.get(ticket.milestone_id);
      if (list) list.push(ticket);
      else map.set(ticket.milestone_id, [ticket]);
    }
    return map;
  }, [tickets]);

  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-center gap-3">
        <span className="text-[13px] text-muted-foreground">{t('project.lots.summary', { count: milestones.length })}</span>
        <Link to="/roadmap" className="text-[13px] font-medium text-ready-text hover:underline">
          {t('project.lots.roadmap')}
        </Link>
        <Button size="sm" className="ml-auto" onClick={() => setEditing('new')}>
          {t('project.lots.create')}
        </Button>
      </div>
      {milestones.length === 0 ? (
        <EmptyState title={t('project.lots.noMilestones')}>{t('project.lots.noMilestonesBody')}</EmptyState>
      ) : (
        <ol aria-label={t('project.tabs.lots')} className="m-0 list-none p-0">
          {milestones.map((milestone, index) => (
            <MilestoneItem
              key={milestone.id}
              milestone={milestone}
              tickets={byMilestone.get(milestone.id) ?? []}
              upAfter={index === 0 ? undefined : (milestones[index - 2]?.id ?? null)}
              downAfter={milestones[index + 1]?.id}
              color={detail.project.color}
              onEdit={() => setEditing(milestone)}
            />
          ))}
        </ol>
      )}
      {editing && <MilestoneDialog project={detail.project.key} milestone={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />}
    </div>
  );
}
