// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The properties of a ticket: type, priority, milestone, repository, assignees, labels, custom fields,
// manual block. Each value opens its picker or edits in place.

import type { CustomField, JsonValue, Ticket, TicketPatch } from '@waypoint/client';
import { Flag, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ActorAvatar, LabelChip, PriorityBars, TypeIcon } from '@/components/bits';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { fieldText, typeOf } from '@/lib/config';
import { useAction, useActors, useConfiguration, useProject } from '@/lib/queries';

import type { PickerKind } from './pickers';
import { Dependencies, Links } from './Relations';

const valueButton = 'inline-flex min-h-7 max-w-full items-center gap-1.5 rounded-md px-1.5 text-left text-[13px] hover:bg-muted';

function FieldEditor({ ticket, field }: { ticket: Ticket; field: CustomField }) {
  const { t } = useTranslation();
  const { data: actors } = useActors();
  const value = ticket.custom_fields[field.key];
  const [draft, setDraft] = useState<string | null>(null);
  const save = useAction((client, next: JsonValue) => client.updateTicket(ticket.key, { custom_fields: { [field.key]: next } }));
  const id = `field-${field.key}`;
  const commitText = (raw: string) => {
    setDraft(null);
    const trimmed = raw.trim();
    if (field.field_type === 'number') {
      const number = Number(trimmed);
      void save.run(trimmed === '' ? null : Number.isFinite(number) ? number : (value ?? null));
    } else {
      void save.run(trimmed === '' ? null : trimmed);
    }
  };

  switch (field.field_type) {
    case 'checkbox':
      return <Switch id={id} aria-label={field.name} checked={value === true} onCheckedChange={(checked) => void save.run(checked)} />;
    case 'select':
      return (
        <select
          id={id}
          aria-label={field.name}
          className="h-7 max-w-full rounded-md border bg-card px-1.5 text-[13px]"
          value={typeof value === 'string' ? value : ''}
          onChange={(event) => void save.run(event.target.value || null)}
        >
          <option value="">{t('ticket.none')}</option>
          {field.options.map((option) => (
            <option key={option.id} value={option.id}>
              {option.name}
            </option>
          ))}
        </select>
      );
    case 'multi_select': {
      const selected = Array.isArray(value) ? value : [];
      return (
        <span className="flex flex-wrap gap-1">
          {field.options.map((option) => {
            const isOn = selected.includes(option.id);
            return (
              <button
                key={option.id}
                type="button"
                aria-pressed={isOn}
                className={isOn ? 'rounded-full border border-ready bg-ready-soft px-2 text-xs text-ready-text' : 'rounded-full border px-2 text-xs text-muted-foreground'}
                onClick={() => void save.run(isOn ? selected.filter((v) => v !== option.id) : [...selected, option.id])}
              >
                {option.name}
              </button>
            );
          })}
        </span>
      );
    }
    case 'actor':
      return (
        <select
          id={id}
          aria-label={field.name}
          className="h-7 max-w-full rounded-md border bg-card px-1.5 text-[13px]"
          value={typeof value === 'string' ? value : ''}
          onChange={(event) => {
            const actor = actors?.find((a) => a.id === event.target.value);
            void save.run(actor ? actor.handle : null);
          }}
        >
          <option value="">{t('ticket.none')}</option>
          {(actors ?? []).map((actor) => (
            <option key={actor.id} value={actor.id}>
              {actor.display_name}
            </option>
          ))}
        </select>
      );
    case 'long_text':
    case 'text':
    case 'number':
    case 'date':
    case 'url':
      return (
        <Input
          id={id}
          aria-label={field.name}
          type={field.field_type === 'date' ? 'date' : field.field_type === 'number' ? 'number' : field.field_type === 'url' ? 'url' : 'text'}
          className="h-7 text-[13px]"
          value={draft ?? fieldText(field, value)}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={(event) => draft !== null && commitText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') (event.target as HTMLInputElement).blur();
          }}
        />
      );
  }
}

export function Properties({ ticket, onPick }: { ticket: Ticket; onPick: (kind: PickerKind) => void }) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: project } = useProject(ticket.project_key ?? '');
  const update = useAction((client, patch: TicketPatch) => client.updateTicket(ticket.key, patch));
  const [reason, setReason] = useState<string | null>(null);
  const type = typeOf(config, ticket.type_id);
  const milestone = project?.milestones.find((m) => m.id === ticket.milestone_id);
  const fields = (config?.custom_fields ?? []).filter(
    (field) => !field.archived_at && (field.type_ids.length === 0 || field.type_ids.includes(ticket.type_id)),
  );
  const repositories = project?.project.repositories ?? [];

  return (
    <dl className="m-0 grid grid-cols-[96px_minmax(0,1fr)] items-center gap-x-2 gap-y-1.5 text-[13px]">
      <dt className="text-muted-foreground">{t('ticket.type')}</dt>
      <dd className="m-0">
        <button type="button" className={valueButton} onClick={() => onPick('type')}>
          <TypeIcon type={type} size={18} />
          {type?.name}
        </button>
      </dd>
      <dt className="text-muted-foreground">{t('ticket.priority')}</dt>
      <dd className="m-0">
        <button type="button" className={valueButton} onClick={() => onPick('priority')}>
          <PriorityBars priority={ticket.priority} />
          {t(`common.priorities.${ticket.priority}`)}
        </button>
      </dd>
      {ticket.project_key && (
        <>
          <dt className="text-muted-foreground">{t('ticket.milestone')}</dt>
          <dd className="m-0">
            <button type="button" className={valueButton} onClick={() => onPick('milestone')}>
              <Flag size={13} aria-hidden="true" className="text-subtle" />
              {milestone?.name ?? <span className="text-muted-foreground">{t('ticket.none')}</span>}
            </button>
          </dd>
          {repositories.length > 0 && (
            <>
              <dt className="text-muted-foreground">{t('ticket.repository')}</dt>
              <dd className="m-0">
                <select
                  aria-label={t('ticket.repository')}
                  className="h-7 max-w-full rounded-md border bg-card px-1.5 font-mono text-xs"
                  value={ticket.repository?.id ?? ''}
                  onChange={(event) => void update.run({ repository: event.target.value || null })}
                >
                  <option value="">{t('ticket.none')}</option>
                  {repositories.map((repository) => (
                    <option key={repository.id} value={repository.id}>
                      {repository.name}
                    </option>
                  ))}
                </select>
              </dd>
            </>
          )}
        </>
      )}
      <dt className="text-muted-foreground">{t('ticket.assignees')}</dt>
      <dd className="m-0 flex flex-wrap items-center gap-1.5">
        {ticket.assignees.map((actor) => (
          <span key={actor.id} className="group inline-flex items-center gap-1 rounded-full border py-0.5 pr-1 pl-0.5 text-xs">
            <ActorAvatar actor={actor} size={18} />
            {actor.display_name}
            <button
              type="button"
              aria-label={t('ticket.unassign', { name: actor.display_name })}
              className="-my-1 grid size-6 place-items-center rounded-full hover:bg-muted"
              onClick={() => void update.run({ remove_assignees: [actor.handle] })}
            >
              <X size={10} aria-hidden="true" />
            </button>
          </span>
        ))}
        <button
          type="button"
          className="inline-flex min-h-6 items-center rounded-full border border-dashed px-2.5 text-xs text-subtle hover:bg-muted"
          onClick={() => onPick('assignees')}
        >
          + {t('ticket.assign')}
        </button>
      </dd>
      <dt className="text-muted-foreground">{t('ticket.labels')}</dt>
      <dd className="m-0 flex flex-wrap items-center gap-1.5">
        {ticket.labels.map((label) => (
          <LabelChip key={label.id} label={label} />
        ))}
        <button
          type="button"
          aria-label={t('ticket.addLabel')}
          title={t('ticket.addLabel')}
          className="grid size-6 place-items-center rounded-md border border-dashed text-muted-foreground hover:bg-muted"
          onClick={() => onPick('labels')}
        >
          <Plus size={12} aria-hidden="true" />
        </button>
      </dd>
      {fields.map((field) => (
        <FieldRow key={field.id} ticket={ticket} field={field} />
      ))}
      <Dependencies ticket={ticket} />
      <Links ticket={ticket} />
      <dt className="text-muted-foreground">
        <label htmlFor={`blocked-${ticket.key}`}>{t('ticket.blockedManual')}</label>
      </dt>
      <dd className="m-0 flex flex-col gap-1.5">
        <Switch
          id={`blocked-${ticket.key}`}
          checked={ticket.blocked_manual}
          onCheckedChange={(checked) => void update.run({ blocked_manual: checked })}
        />
        {ticket.blocked_manual && (
          <Input
            aria-label={t('ticket.blockedReason')}
            placeholder={t('ticket.blockedReason')}
            className="h-7 text-[13px]"
            maxLength={500}
            value={reason ?? ticket.blocked_reason ?? ''}
            onChange={(event) => setReason(event.target.value)}
            onBlur={() => {
              if (reason !== null) void update.run({ blocked_reason: reason.trim() || null });
              setReason(null);
            }}
          />
        )}
      </dd>
    </dl>
  );
}

function FieldRow({ ticket, field }: { ticket: Ticket; field: CustomField }) {
  return (
    <>
      <dt className="truncate text-muted-foreground">
        <label htmlFor={`field-${field.key}`}>{field.name}</label>
      </dt>
      <dd className="m-0 min-w-0">
        <FieldEditor ticket={ticket} field={field} />
      </dd>
    </>
  );
}
