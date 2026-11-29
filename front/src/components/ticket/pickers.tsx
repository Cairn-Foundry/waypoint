// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The keyboard pickers of a ticket (S status, T type, P priority, A assignees, L labels, M milestone):
// a searchable list over the choices the configuration allows.

import type { Priority, Ticket, TicketPatch, TicketSummary } from '@waypoint/client';
import { Check, Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ActorAvatar, PriorityBars, StatusDot, TypeIcon } from '@/components/bits';
import { useChangeStatus } from '@/components/StatusGate';
import {
  CommandDialog,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from '@/components/ui/command';
import { activeStatuses } from '@/lib/config';
import { useAction, useActors, useConfiguration, useProject } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';

export type PickerKind = 'status' | 'type' | 'priority' | 'assignees' | 'labels' | 'milestone';

export const PICKER_KEYS: Record<string, PickerKind> = {
  s: 'status',
  t: 'type',
  p: 'priority',
  a: 'assignees',
  l: 'labels',
  m: 'milestone',
};

/** What a picker needs to know of a ticket: a summary or a full ticket both fit. */
export interface PickedTicket {
  key: string;
  project_key: string | null;
  status_id: string;
  type_id: string;
  priority: Priority;
  milestone_id: string | null;
  assigneeIds: string[];
  labelIds: string[];
}

export function pickedTicket(ticket: Ticket | TicketSummary): PickedTicket {
  return {
    key: ticket.key,
    project_key: ticket.project_key,
    status_id: ticket.status_id,
    type_id: ticket.type_id,
    priority: ticket.priority,
    milestone_id: ticket.milestone_id,
    assigneeIds: ticket.assignees.map((a) => a.id),
    labelIds: 'label_ids' in ticket ? ticket.label_ids : ticket.labels.map((l) => l.id),
  };
}

export const PRIORITIES: Priority[] = ['urgent', 'high', 'medium', 'low', 'none'];

export function TicketPicker({
  kind,
  ticket,
  onClose,
}: {
  kind: PickerKind | null;
  ticket: PickedTicket | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: actors } = useActors();
  const { data: project } = useProject(ticket?.project_key ?? '');
  const changeStatus = useChangeStatus();
  const { isConfigReadOnly } = useCapabilities();
  const [search, setSearch] = useState('');
  const update = useAction((client, key: string, patch: TicketPatch) => client.updateTicket(key, patch));

  if (!kind || !ticket) return null;
  const isMulti = kind === 'assignees' || kind === 'labels';
  const close = () => {
    setSearch('');
    onClose();
    // Opened from the keyboard, the picker had no opener to give the focus back to: the dialog would
    // leave it on the page body. The ticket it changed takes it instead, so J / K and Tab carry on.
    const key = ticket.key;
    window.requestAnimationFrame(() => {
      if (document.activeElement && document.activeElement !== document.body) return;
      document.querySelector<HTMLElement>(`[data-ticket-key="${key}"] button, button[data-ticket-key="${key}"]`)?.focus();
    });
  };
  const pick = (run: () => unknown) => {
    void run();
    if (!isMulti) close();
  };

  // A ticket of the inbox has no project to read labels from: the core gives it the global ones.
  const labels = ticket.project_key ? (project?.labels ?? []) : (config?.labels ?? []).filter((label) => label.project_id === null);
  const items: Array<{ id: string; label: string; icon: React.ReactNode; isSelected: boolean; onSelect: () => void }> = [];
  if (kind === 'status') {
    for (const status of activeStatuses(config)) {
      items.push({
        id: status.id,
        label: status.name,
        icon: <StatusDot color={status.color} />,
        isSelected: status.id === ticket.status_id,
        onSelect: () => pick(() => changeStatus({ key: ticket.key, status: status.id })),
      });
    }
  } else if (kind === 'type') {
    for (const type of config?.types.filter((x) => !x.archived_at) ?? []) {
      items.push({
        id: type.id,
        label: type.name,
        icon: <TypeIcon type={type} size={18} />,
        isSelected: type.id === ticket.type_id,
        onSelect: () => pick(() => update.run(ticket.key, { type: type.id })),
      });
    }
  } else if (kind === 'priority') {
    for (const priority of PRIORITIES) {
      items.push({
        id: priority,
        label: t(`common.priorities.${priority}`),
        icon: <PriorityBars priority={priority} />,
        isSelected: priority === ticket.priority,
        onSelect: () => pick(() => update.run(ticket.key, { priority })),
      });
    }
  } else if (kind === 'assignees') {
    for (const actor of actors ?? []) {
      const isSelected = ticket.assigneeIds.includes(actor.id);
      items.push({
        id: actor.id,
        label: actor.display_name,
        icon: <ActorAvatar actor={actor} size={18} />,
        isSelected,
        onSelect: () =>
          pick(() =>
            update.run(ticket.key, isSelected ? { remove_assignees: [actor.handle] } : { add_assignees: [actor.handle] }),
          ),
      });
    }
  } else if (kind === 'labels') {
    for (const label of labels) {
      const isSelected = ticket.labelIds.includes(label.id);
      items.push({
        id: label.id,
        label: label.name,
        icon: <span aria-hidden="true" className="size-2 rounded-full" style={{ background: label.color }} />,
        isSelected,
        onSelect: () => pick(() => update.run(ticket.key, isSelected ? { remove_labels: [label.id] } : { add_labels: [label.id] })),
      });
    }
  } else {
    items.push({
      id: 'none',
      label: t('ticket.none'),
      icon: null,
      isSelected: ticket.milestone_id === null,
      onSelect: () => pick(() => update.run(ticket.key, { milestone: null })),
    });
    for (const milestone of project?.milestones.filter((m) => !m.archived_at) ?? []) {
      items.push({
        id: milestone.id,
        label: milestone.name,
        icon: null,
        isSelected: milestone.id === ticket.milestone_id,
        onSelect: () => pick(() => update.run(ticket.key, { milestone: milestone.id })),
      });
    }
  }

  // Naming a new label creates it, which the core keeps to an administrator.
  const canCreateLabel =
    kind === 'labels' &&
    !isConfigReadOnly &&
    !!ticket.project_key &&
    search.trim().length > 0 &&
    !labels.some((l) => l.name.toLowerCase() === search.trim().toLowerCase());

  return (
    <CommandDialog open onOpenChange={(open) => !open && close()} title={t(`ticket.pickers.${kind}`)} description={ticket.key}>
      <CommandInput placeholder={t('ticket.pickers.search')} value={search} onValueChange={setSearch} />
      <CommandList>
        <CommandEmpty>{t('ticket.pickers.empty')}</CommandEmpty>
        <CommandGroup heading={`${ticket.key} - ${t(`ticket.pickers.${kind}`)}`}>
          {items.map((item) => (
            <CommandItem key={item.id} value={`${item.label} ${item.id}`} onSelect={item.onSelect}>
              <span className="flex w-5 justify-center">{item.icon}</span>
              <span className="flex-1">{item.label}</span>
              {item.isSelected && <Check size={14} aria-hidden="true" />}
            </CommandItem>
          ))}
          {canCreateLabel && (
            <CommandItem
              value={`create ${search}`}
              onSelect={() => {
                void update.run(ticket.key, { add_labels: [search.trim()] });
                setSearch('');
              }}
            >
              <Plus size={14} aria-hidden="true" />
              {t('ticket.createLabel', { name: search.trim() })}
            </CommandItem>
          )}
        </CommandGroup>
      </CommandList>
    </CommandDialog>
  );
}
