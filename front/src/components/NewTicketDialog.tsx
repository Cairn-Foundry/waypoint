// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The form of a new ticket: the template of its type prefills the description; Cmd+Enter creates it
// and opens it in the panel.

import type { NewTicket, Priority } from '@waypoint/client';
import { cn } from 'cn';
import { X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { PriorityBars, TypeIcon } from '@/components/bits';
import { MarkdownField } from '@/components/ticket/DescriptionEditor';
import { OptionSelect } from '@/components/OptionSelect';
import { useChangeStatus } from '@/components/StatusGate';
import { PRIORITIES } from '@/components/ticket/pickers';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { activeStatuses } from '@/lib/config';
import { useSingleFlight } from '@/lib/hooks';
import { useAction, useConfiguration, useProject, useProjects } from '@/lib/queries';
import { useFormatShortcut } from '@/lib/keyboard';
import { useOpenTicket, type NewTicketDefaults } from '@/lib/ui';

/**
 * Whether a description is still the one the form proposed, so a change of type may replace it: empty,
 * or exactly the template of the type it was written under. Text of the person is never overwritten.
 */
export function isUntouchedDescription(description: string, previousTemplate: string | undefined): boolean {
  return description.trim() === '' || description === (previousTemplate ?? '');
}

function TicketForm({ defaults, onClose }: { defaults: NewTicketDefaults; onClose: () => void }) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { data: config } = useConfiguration();
  const { data: projects } = useProjects();
  const { open } = useOpenTicket();
  const [project, setProject] = useState(defaults.project ?? '');
  const { data: detail } = useProject(project);
  const types = config?.types.filter((type) => !type.archived_at) ?? [];
  const [typeId, setTypeId] = useState<string | null>(null);
  const [title, setTitle] = useState(defaults.title ?? '');
  const [description, setDescription] = useState<string | null>(null);
  const [priority, setPriority] = useState<Priority>('none');
  const [milestone, setMilestone] = useState(defaults.milestone ?? '');
  const [status, setStatus] = useState(defaults.status ?? '');
  const [labels, setLabels] = useState<string[]>([]);
  const [criteria, setCriteria] = useState<string[]>([]);
  const [criterion, setCriterion] = useState('');
  const [isAnother, setAnother] = useState(false);

  useEffect(() => {
    if (!project && projects?.[0]) setProject(projects[0].key);
  }, [project, projects]);

  const projectDefault = detail?.project.default_type_id;
  const type = types.find((x) => x.id === (typeId ?? projectDefault)) ?? types[0];
  // The description follows the template of the type until the person writes in it.
  const text = description ?? type?.template ?? '';
  const chooseType = (id: string) => {
    // The editor reports the template it was given as an edit: compare the text, not who wrote it.
    if (isUntouchedDescription(text, type?.template)) setDescription(null);
    setTypeId(id);
  };
  // A cancellation needs a reason a new ticket has not got: it is cancelled afterwards, if ever.
  const statuses = activeStatuses(config).filter((s) => s.category !== 'triage' && s.category !== 'cancelled');
  const draftDefault = statuses.find((s) => s.category === 'draft' && s.is_default);
  const chosen = statuses.find((s) => s.id === status);
  // Past draft the core checks the Definition of Ready and the blocks: the ticket is created in draft,
  // then moved through the gate, which explains a refusal and lets the person force it.
  const isGated = chosen !== undefined && chosen.category !== 'draft';
  const changeStatus = useChangeStatus();

  const reset = () => {
    setTitle('');
    setDescription(null);
    setPriority('none');
    setLabels([]);
    setCriteria([]);
    setCriterion('');
  };

  const create = useAction(
    (client) => {
      const input: NewTicket = { title: title.trim(), description: text, priority };
      if (type) input.type = type.id;
      if (milestone) input.milestone = milestone;
      if (chosen && !isGated) input.status = chosen.id;
      if (labels.length) input.labels = labels;
      const all = criterion.trim() ? [...criteria, criterion.trim()] : criteria;
      if (all.length) input.acceptance_criteria = all;
      return client.createTickets(project, [input]);
    },
    {
      onSuccess: (created) => {
        const key = created[0]?.key;
        if (key && chosen && isGated) void changeStatus({ key, status: chosen.id });
        if (isAnother) {
          reset();
          return;
        }
        onClose();
        if (key) open(key);
      },
    },
  );

  const canCreate = !!project && title.trim().length > 0 && !create.isPending;
  const runOnce = useSingleFlight();
  const submit = () => {
    if (canCreate) runOnce(() => create.run());
  };

  if (projects && projects.length === 0) {
    return <p className="text-sm text-muted-foreground">{t('ticket.new.noProject')}</p>;
  }

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
          event.preventDefault();
          submit();
        }
      }}
    >
      <div className="flex flex-wrap gap-4">
        <div className="flex min-w-0 flex-[999_1_420px] flex-col gap-4">
          <div role="radiogroup" aria-label={t('ticket.type')} className="flex flex-wrap gap-1.5">
            {types.map((candidate) => {
              const isOn = candidate.id === type?.id;
              return (
                <label
                  key={candidate.id}
                  className={cn(
                    'flex h-8 items-center gap-2 rounded-lg border pr-3 pl-1.5 text-[13px]',
                    isOn && 'border-ready font-medium shadow-[0_0_0_3px_var(--ready-soft)]',
                  )}
                >
                  <input type="radio" name="new-ticket-type" className="sr-only" checked={isOn} onChange={() => chooseType(candidate.id)} />
                  <TypeIcon type={candidate} />
                  {candidate.name}
                </label>
              );
            })}
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="new-ticket-title">{t('ticket.new.titleField')}</Label>
            <Input id="new-ticket-title" autoFocus maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} />
          </div>
          <div className="flex flex-col gap-1.5">
            <span className="text-sm font-medium">{t('ticket.description')}</span>
            {/* No onSubmit: Cmd+Enter bubbles up to the form, which would create the ticket a second time. */}
            <MarkdownField value={text} onChange={setDescription} label={t('ticket.description')} />
            {type?.template && text === type.template && (
              <span className="text-xs text-muted-foreground">{t('ticket.new.templateApplied', { name: type.name })}</span>
            )}
          </div>
          <section aria-labelledby="new-criteria" className="flex flex-col gap-2">
            <h3 id="new-criteria" className="m-0 text-xs font-semibold text-muted-foreground">
              {t('ticket.criteria')}
            </h3>
            <ul className="m-0 flex list-none flex-col gap-1 p-0">
              {criteria.map((item, index) => (
                <li key={`${item}-${index}`} className="flex items-center gap-2 text-[13px]">
                  <span aria-hidden="true" className="size-3.5 rounded border" />
                  <span className="flex-1">{item}</span>
                  <button
                    type="button"
                    aria-label={t('ticket.removeItem', { text: item })}
                    className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-muted"
                    onClick={() => setCriteria(criteria.filter((_, i) => i !== index))}
                  >
                    <X size={12} aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
            <Input
              aria-label={t('ticket.newCriterion')}
              placeholder={t('ticket.newCriterion')}
              className="h-8 border-dashed text-[13px]"
              maxLength={1000}
              value={criterion}
              onChange={(e) => setCriterion(e.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey) {
                  event.preventDefault();
                  if (criterion.trim()) {
                    setCriteria([...criteria, criterion.trim()]);
                    setCriterion('');
                  }
                }
              }}
            />
          </section>
        </div>
        <aside aria-label={t('ticket.customFields')} className="flex flex-[1_1_220px] flex-col gap-3.5">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="new-ticket-project">{t('ticket.new.project')}</Label>
            <OptionSelect
              id="new-ticket-project"
              className="w-full"
              value={project}
              onValueChange={(value) => {
                setProject(value);
                setMilestone('');
                setLabels([]);
              }}
              options={(projects ?? []).map((candidate) => ({ value: candidate.key, label: `${candidate.name} (${candidate.key})` }))}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <span className="text-sm font-medium">{t('ticket.priority')}</span>
            <div role="radiogroup" aria-label={t('ticket.priority')} className="flex gap-1">
              {[...PRIORITIES].reverse().map((value) => (
                <button
                  key={value}
                  type="button"
                  role="radio"
                  aria-checked={priority === value}
                  aria-label={t(`common.priorities.${value}`)}
                  title={t(`common.priorities.${value}`)}
                  onClick={() => setPriority(value)}
                  className={cn('grid h-8 w-10 place-items-center rounded-lg border', priority === value && 'border-ready shadow-[0_0_0_3px_var(--ready-soft)]')}
                >
                  <PriorityBars priority={value} />
                </button>
              ))}
            </div>
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="new-ticket-status">{t('ticket.new.status')}</Label>
            <OptionSelect
              id="new-ticket-status"
              className="w-full"
              value={chosen?.id ?? draftDefault?.id ?? ''}
              onValueChange={setStatus}
              options={statuses.map((candidate) => ({ value: candidate.id, label: candidate.name }))}
            />
          </div>
          {(detail?.milestones.filter((m) => !m.archived_at).length ?? 0) > 0 && (
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="new-ticket-milestone">{t('ticket.milestone')}</Label>
              <OptionSelect
                id="new-ticket-milestone"
                className="w-full"
                value={milestone}
                onValueChange={setMilestone}
                options={[
                  { value: '', label: t('ticket.none') },
                  ...(detail?.milestones ?? []).filter((m) => !m.archived_at).map((candidate) => ({ value: candidate.id, label: candidate.name })),
                ]}
              />
            </div>
          )}
          {(detail?.labels.length ?? 0) > 0 && (
            <fieldset className="m-0 flex flex-col gap-1.5 border-0 p-0">
              <legend className="mb-1.5 text-sm font-medium">{t('ticket.labels')}</legend>
              <div className="flex flex-wrap gap-1.5">
                {detail?.labels.map((label) => {
                  const isOn = labels.includes(label.id);
                  return (
                    <button
                      key={label.id}
                      type="button"
                      aria-pressed={isOn}
                      onClick={() => setLabels(isOn ? labels.filter((id) => id !== label.id) : [...labels, label.id])}
                      className={cn('inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs', isOn ? 'border-ready bg-ready-soft text-ready-text' : 'text-subtle')}
                    >
                      <span aria-hidden="true" className="size-1.5 rounded-full" style={{ background: label.color }} />
                      {label.name}
                    </button>
                  );
                })}
              </div>
            </fieldset>
          )}
        </aside>
      </div>
      <div className="flex flex-wrap items-center gap-3 border-t pt-3">
        <label className="flex items-center gap-2 text-[13px] text-subtle">
          <Checkbox checked={isAnother} onCheckedChange={(checked) => setAnother(checked === true)} />
          {t('ticket.new.createAnother')}
        </label>
        <Button type="button" variant="outline" className="ml-auto" onClick={onClose}>
          {t('common.actions.cancel')}
        </Button>
        <Button type="submit" disabled={!canCreate}>
          {t('ticket.new.create')} <span className="font-mono text-[11px]">{formatKeys('CommandOrControl+Enter')}</span>
        </Button>
      </div>
    </form>
  );
}

export function NewTicketDialog({ defaults, onClose }: { defaults: NewTicketDefaults | null; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <Dialog open={defaults !== null} onOpenChange={(isOpen) => !isOpen && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-4xl">
        <DialogHeader>
          <DialogTitle>{t('ticket.new.title')}</DialogTitle>
          <DialogDescription className="sr-only">{t('ticket.new.title')}</DialogDescription>
        </DialogHeader>
        {defaults && <TicketForm defaults={defaults} onClose={onClose} />}
      </DialogContent>
    </Dialog>
  );
}
