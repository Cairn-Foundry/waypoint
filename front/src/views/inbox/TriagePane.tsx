// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Sorting one capture: its project, its type, its milestone, then into draft, open or delete.

import type { Project, TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Kbd, ProjectSquare, TypeIcon } from '@/components/bits';
import { Markdown } from '@/components/Markdown';
import { OptionSelect } from '@/components/OptionSelect';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useAction, useConfiguration, useProject, useTicket } from '@/lib/queries';
import { useFormatShortcut } from '@/lib/keyboard';
import { relativeTime } from '@/lib/dates';
import { taggedKey } from '@/views/inbox/CaptureForm';

export interface TriageHandle {
  rename: () => void;
  focusProjects: () => void;
  nextType: () => void;
  focusMilestone: () => void;
  pickProject: (index: number) => void;
}

export const TriagePane = forwardRef<
  TriageHandle,
  {
    ticket: TicketSummary;
    projects: Project[];
    onDraft: () => void;
    onOpen: () => void;
    onDelete: () => void;
  }
>(function TriagePane({ ticket, projects, onDraft, onOpen, onDelete }, ref) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { data: config } = useConfiguration();
  const { data: full } = useTicket(ticket.key);
  const project = projects.find((p) => p.id === ticket.project_id);
  const { data: detail } = useProject(project?.key ?? '');
  const [isRenaming, setRenaming] = useState(false);
  const [title, setTitle] = useState(ticket.title);
  const projectList = useRef<HTMLDivElement>(null);
  const milestoneSelect = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    setTitle(ticket.title);
    setRenaming(false);
  }, [ticket.key, ticket.title]);

  const update = useAction((client, patch: Parameters<typeof client.updateTicket>[1]) => client.updateTicket(ticket.key, patch));
  const types = (config?.types ?? []).filter((type) => !type.archived_at);
  const milestones = (detail?.milestones ?? []).filter((m) => !m.archived_at && m.state !== 'done' && m.state !== 'cancelled');
  const tag = taggedKey(ticket.title);

  const pickProject = (target: Project | undefined) => {
    if (target && target.id !== ticket.project_id) void update.run({ project: target.key });
  };

  useImperativeHandle(ref, () => ({
    rename: () => setRenaming(true),
    focusProjects: () => projectList.current?.querySelector<HTMLButtonElement>('button')?.focus(),
    nextType: () => {
      if (types.length < 2) return;
      const index = types.findIndex((item) => item.id === ticket.type_id);
      const next = types[(index + 1) % types.length];
      if (next) void update.run({ type: next.id });
    },
    focusMilestone: () => milestoneSelect.current?.focus(),
    pickProject: (index) => pickProject(projects[index]),
  }));

  const saveTitle = () => {
    setRenaming(false);
    const next = title.trim();
    if (next && next !== ticket.title) void update.run({ title: next });
    else setTitle(ticket.title);
  };

  return (
    <section aria-labelledby="triage-title" className="flex min-w-0 flex-[999_1_420px] flex-col rounded-[14px] border bg-card">
      <div className="flex flex-col gap-1.5 px-[22px] pt-5">
        <span className="text-xs text-muted-foreground">
          {t('inbox.captured', { when: relativeTime(ticket.created_at, t) })} - <span className="font-mono">{ticket.key}</span>
        </span>
        {isRenaming ? (
          <Input
            autoFocus
            aria-label={t('inbox.rename')}
            value={title}
            maxLength={200}
            onChange={(event) => setTitle(event.target.value)}
            onBlur={saveTitle}
            onKeyDown={(event) => {
              if (event.key === 'Enter') saveTitle();
              if (event.key === 'Escape') {
                event.stopPropagation();
                setTitle(ticket.title);
                setRenaming(false);
              }
            }}
            className="h-auto px-2 py-1 text-xl font-semibold md:text-xl"
          />
        ) : (
          <h2 id="triage-title" className="m-0 text-xl leading-snug font-semibold tracking-tight">
            {ticket.title}
          </h2>
        )}
        {full?.description && (
          <div className="mt-1 max-h-40 overflow-auto rounded-lg bg-background px-3 py-1 text-subtle">
            <Markdown text={full.description} />
          </div>
        )}
      </div>

      <div className="flex flex-col gap-5 px-[22px] py-5">
        <div className="flex flex-col gap-2">
          <span className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
            {t('inbox.project')} <Kbd>P</Kbd>
            {tag && project?.key === tag && <span className="font-normal">{t('inbox.detected', { key: tag })}</span>}
          </span>
          <div ref={projectList} role="group" aria-label={t('inbox.project')} className="flex flex-wrap gap-1.5">
            {projects.map((item, index) => {
              const isCurrent = item.id === ticket.project_id;
              return (
                <button
                  key={item.id}
                  type="button"
                  aria-pressed={isCurrent}
                  onClick={() => pickProject(item)}
                  className={cn(
                    'flex h-8 items-center gap-2 rounded-lg border px-2.5 text-[13px]',
                    isCurrent ? 'border-ready font-medium shadow-[0_0_0_3px_var(--ready-soft)]' : 'hover:bg-muted',
                  )}
                >
                  <ProjectSquare color={item.color} />
                  {item.name}
                  {index < 9 && <span className="font-mono text-[11px] text-muted-foreground">{index + 1}</span>}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex flex-wrap gap-5">
          <div className="flex flex-col gap-2">
            <span className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
              {t('inbox.type')} <Kbd>T</Kbd>
            </span>
            <div role="group" aria-label={t('inbox.type')} className="flex flex-wrap gap-1.5">
              {types.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  aria-pressed={item.id === ticket.type_id}
                  onClick={() => item.id !== ticket.type_id && void update.run({ type: item.id })}
                  className={cn(
                    'flex h-8 items-center gap-2 rounded-lg border pr-2.5 pl-1.5 text-[13px]',
                    item.id === ticket.type_id ? 'border-ready font-medium shadow-[0_0_0_3px_var(--ready-soft)]' : 'hover:bg-muted',
                  )}
                >
                  <TypeIcon type={item} />
                  {item.name}
                </button>
              ))}
            </div>
          </div>

          <div className="flex min-w-52 flex-col gap-2">
            <label htmlFor="triage-milestone" className="flex items-center gap-2 text-xs font-medium text-muted-foreground">
              {t('inbox.milestone')} <Kbd>M</Kbd>
            </label>
            <OptionSelect
              id="triage-milestone"
              ref={milestoneSelect}
              size="sm"
              disabled={!project}
              value={ticket.milestone_id ?? ''}
              onValueChange={(next) => void update.run({ milestone: next || null })}
              className="w-full rounded-lg text-[13px]"
              options={[
                { value: '', label: project ? t('inbox.noMilestone') : t('inbox.chooseProject') },
                ...milestones.map((milestone) => ({ value: milestone.id, label: milestone.name })),
              ]}
            />
          </div>
        </div>

        <p className="m-0 text-[12.5px] leading-relaxed text-muted-foreground">{t('inbox.draftHint')}</p>

        <div className="flex flex-wrap items-center gap-2">
          <Button onClick={onDraft} disabled={!project} title={project ? undefined : t('inbox.chooseProject')}>
            {t('inbox.toDraft')} <Kbd className="border-transparent bg-transparent text-current opacity-70">Enter</Kbd>
          </Button>
          <Button variant="outline" onClick={onOpen}>
            {t('inbox.openDetail')} <Kbd>{formatKeys('CommandOrControl+Enter')}</Kbd>
          </Button>
          <Button variant="ghost" onClick={() => setRenaming(true)}>
            {t('inbox.rename')} <Kbd>E</Kbd>
          </Button>
          <Button variant="ghost" className="text-late-text" onClick={onDelete}>
            {t('common.actions.delete')} <Kbd>{formatKeys('Delete')}</Kbd>
          </Button>
        </div>
      </div>

      <div className="mt-auto flex flex-wrap gap-4 border-t border-line bg-background px-[22px] py-3 text-xs text-muted-foreground">
        <span>
          <Kbd>J</Kbd> <Kbd>K</Kbd> {t('inbox.keys.next')}
        </span>
        <span>
          <Kbd>1</Kbd> ... <Kbd>9</Kbd> {t('inbox.keys.pick')}
        </span>
        <span>
          <Kbd>E</Kbd> {t('inbox.keys.rename')}
        </span>
      </div>
    </section>
  );
});
