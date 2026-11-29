// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The list of a project: a table grouped and sorted at will, with the status and the priority
// edited in place.

import type { Configuration, Priority, ProjectDetail, TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { ChevronDown, Lock } from 'lucide-react';
import { memo, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ActorStack, LabelChip, PriorityBars, TypeIcon } from '@/components/bits';
import { OptionSelect } from '@/components/OptionSelect';
import { useChangeStatus } from '@/components/StatusGate';
import { PRIORITIES } from '@/components/ticket/pickers';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { activeStatuses, labelOf, statusOf, typeOf, useFieldText } from '@/lib/config';
import { relativeTime } from '@/lib/dates';
import { useAction, useConfiguration, useTickets } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

import { TicketCursorHints, useTicketCursor } from './cursor';
import { toTicketFilter, type Filters } from './filters';
import { ProjectToolbar, toolbarChip } from './ProjectToolbar';

type GroupBy = 'status' | 'milestone' | 'type' | 'priority' | 'none' | `field:${string}`;
type SortBy = 'position' | 'priority' | 'updated' | 'key' | 'title';
const SORTS: SortBy[] = ['position', 'priority', 'updated', 'key', 'title'];
const RANK: Record<Priority, number> = { urgent: 4, high: 3, medium: 2, low: 1, none: 0 };

interface Group {
  id: string;
  name: string;
  color: string | null;
  tickets: TicketSummary[];
}

function sortTickets(tickets: TicketSummary[], sortBy: SortBy): TicketSummary[] {
  if (sortBy === 'position') return tickets;
  const copy = [...tickets];
  const number = (key: string) => Number(key.split('-').pop());
  copy.sort((a, b) => {
    if (sortBy === 'priority') return RANK[b.priority] - RANK[a.priority];
    if (sortBy === 'updated') return a.updated_at < b.updated_at ? 1 : -1;
    if (sortBy === 'key') return number(a.key) - number(b.key);
    return a.title.localeCompare(b.title);
  });
  return copy;
}

export function groupTickets(
  tickets: TicketSummary[],
  groupBy: GroupBy,
  config: Configuration | undefined,
  detail: ProjectDetail,
  labels: { none: string; priority: (p: Priority) => string },
): Group[] {
  if (groupBy === 'none') return [{ id: 'all', name: '', color: null, tickets }];
  const groups = new Map<string, Group>();
  const order: string[] = [];
  const add = (id: string, name: string, color: string | null) => {
    if (!groups.has(id)) {
      groups.set(id, { id, name, color, tickets: [] });
      order.push(id);
    }
  };
  if (groupBy === 'status') activeStatuses(config).forEach((s) => add(s.id, s.name, s.color));
  if (groupBy === 'milestone') detail.milestones.filter((m) => !m.archived_at).forEach((m) => add(m.id, m.name, null));
  if (groupBy === 'type') config?.types.forEach((x) => add(x.id, x.name, x.color));
  if (groupBy === 'priority') PRIORITIES.forEach((p) => add(p, labels.priority(p), null));
  const field = groupBy.startsWith('field:') ? config?.custom_fields.find((f) => f.id === groupBy.slice(6)) : undefined;
  field?.options.forEach((o) => add(o.id, o.name, o.color));
  for (const ticket of tickets) {
    let id: string;
    if (groupBy === 'status') id = ticket.status_id;
    else if (groupBy === 'milestone') id = ticket.milestone_id ?? '';
    else if (groupBy === 'type') id = ticket.type_id;
    else if (groupBy === 'priority') id = ticket.priority;
    else {
      const value = field ? ticket.card_fields[field.key] : undefined;
      id = typeof value === 'string' ? value : '';
    }
    add(id, labels.none, null);
    groups.get(id)?.tickets.push(ticket);
  }
  return order.map((id) => groups.get(id)!).filter((group) => group.tickets.length > 0);
}

const Row = memo(function Row({
  ticket,
  config,
  isSelected,
  onOpen,
}: {
  ticket: TicketSummary;
  config: Configuration | undefined;
  isSelected: boolean;
  onOpen: (key: string) => void;
}) {
  const { t } = useTranslation();
  const fieldText = useFieldText();
  const changeStatus = useChangeStatus();
  const update = useAction((client, priority: Priority) => client.updateTicket(ticket.key, { priority }));
  const status = statusOf(config, ticket.status_id);
  const labels = ticket.label_ids.map((id) => labelOf(config, id)).filter((l) => l !== undefined);
  const cardFields = (config?.custom_fields ?? []).filter((f) => f.show_on_card && ticket.card_fields[f.key] !== undefined);
  return (
    <tr
      data-ticket-key={ticket.key}
      aria-selected={isSelected}
      className={cn('h-10 border-b border-line text-[13px] hover:bg-muted/50', isSelected && 'bg-ready-soft')}
    >
      <td className="pl-3">
        <TypeIcon type={typeOf(config, ticket.type_id)} size={18} />
      </td>
      <td className="min-w-16 font-mono text-xs whitespace-nowrap text-muted-foreground">{ticket.key}</td>
      <td className="max-w-0 w-full">
        <button type="button" className="flex w-full min-w-0 items-center gap-2 text-left" onClick={() => onOpen(ticket.key)}>
          <span className="truncate font-medium">{ticket.title}</span>
          {ticket.is_blocked && <Lock size={12} className="shrink-0 text-late-text" aria-label={t('common.blocked')} />}
        </button>
      </td>
      <td>
        <label className="sr-only" htmlFor={`status-${ticket.key}`}>
          {t('project.list.status')}
        </label>
        <OptionSelect
          id={`status-${ticket.key}`}
          size="sm"
          className="h-7 max-w-36 px-2 text-xs"
          style={{ boxShadow: `inset 3px 0 0 ${status?.color ?? 'transparent'}` }}
          value={ticket.status_id}
          onValueChange={(next) => void changeStatus({ key: ticket.key, status: next })}
          options={activeStatuses(config).map((s) => ({ value: s.id, label: s.name }))}
        />
      </td>
      <td>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className="flex h-7 items-center gap-1 rounded-md px-1.5 hover:bg-muted" aria-label={t('common.priorityLabel', { value: t(`common.priorities.${ticket.priority}`) })}>
              <PriorityBars priority={ticket.priority} />
              <ChevronDown size={11} aria-hidden="true" className="text-muted-foreground" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuRadioGroup value={ticket.priority} onValueChange={(value) => void update.run(value as Priority)}>
              {PRIORITIES.map((priority) => (
                <DropdownMenuRadioItem key={priority} value={priority}>
                  {t(`common.priorities.${priority}`)}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </td>
      {cardFields.length > 0 ? (
        <td className="text-xs whitespace-nowrap text-subtle">{cardFields.map((f) => fieldText(f, ticket.card_fields[f.key])).join(' - ')}</td>
      ) : (
        <td />
      )}
      <td className="max-[1100px]:hidden">
        <ActorStack actors={ticket.assignees} />
      </td>
      <td>
        <span className="flex gap-1">
          {labels.slice(0, 2).map((label) => (
            <LabelChip key={label.id} label={label} />
          ))}
        </span>
      </td>
      <td className="pr-3 text-xs whitespace-nowrap text-muted-foreground">{relativeTime(ticket.updated_at, t)}</td>
    </tr>
  );
});

export function ListTab({
  detail,
  filters,
  onFilters,
}: {
  detail: ProjectDetail;
  filters: Filters;
  onFilters: (filters: Filters) => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const filter = useMemo(() => toTicketFilter(detail.project.key, filters), [detail.project.key, filters]);
  const { data: tickets } = useTickets(filter);
  const { openKey, open } = useOpenTicket();
  const [groupBy, setGroupBy] = useState<GroupBy>('status');
  const [sortBy, setSortBy] = useState<SortBy>('position');
  // A list reads the values its cards carry: a field kept off the cards would put every ticket under "no value".
  const selectFields = (config?.custom_fields ?? []).filter(
    (f) => !f.archived_at && f.field_type === 'select' && f.show_on_card,
  );

  const groups = useMemo(
    () =>
      groupTickets(sortTickets(tickets ?? [], sortBy), groupBy, config, detail, {
        none: t('project.list.noValue'),
        priority: (p) => t(`common.priorities.${p}`),
      }),
    [tickets, sortBy, groupBy, config, detail, t],
  );
  const flat = useMemo(() => groups.flatMap((g) => g.tickets), [groups]);
  const { cursor, pickerElement } = useTicketCursor(flat);
  const groupName = groupBy.startsWith('field:')
    ? (selectFields.find((f) => `field:${f.id}` === groupBy)?.name ?? '')
    : t(`project.list.groupBy.${groupBy}`);
  const columns = ['type', 'key', 'title', 'status', 'priority', 'fields', 'assignees', 'labels', 'updated'];

  return (
    <div className="flex flex-col gap-4" data-ticket-cursor="">
      <ProjectToolbar detail={detail} filters={filters} onFilters={onFilters}>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className={toolbarChip}>
              {t('project.toolbar.group', { value: groupName })}
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuRadioGroup value={groupBy} onValueChange={(value) => setGroupBy(value as GroupBy)}>
              {(['status', 'milestone', 'type', 'priority', 'none'] as const).map((value) => (
                <DropdownMenuRadioItem key={value} value={value}>
                  {t(`project.list.groupBy.${value}`)}
                </DropdownMenuRadioItem>
              ))}
              {selectFields.map((field) => (
                <DropdownMenuRadioItem key={field.id} value={`field:${field.id}`}>
                  {field.name}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className={toolbarChip}>
              {t('project.toolbar.sort', { value: t(`project.list.sortBy.${sortBy}`) })}
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuRadioGroup value={sortBy} onValueChange={(value) => setSortBy(value as SortBy)}>
              {SORTS.map((value) => (
                <DropdownMenuRadioItem key={value} value={value}>
                  {t(`project.list.sortBy.${value}`)}
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </ProjectToolbar>
      <div className="overflow-x-auto rounded-xl border bg-card">
        <table aria-label={t('project.list.label')} className="w-full min-w-[760px] border-collapse [&_td]:px-2 [&_th]:px-2">
          <thead>
            <tr className="h-9 border-b text-left text-[11px] font-medium text-muted-foreground">
              {columns.map((column, index) => (
                <th
                  key={column}
                  scope="col"
                  className={cn(
                    'font-medium whitespace-nowrap',
                    index === 0 && 'pl-3',
                    index === columns.length - 1 && 'pr-3',
                    column === 'key' && 'min-w-16',
                    column === 'assignees' && 'max-[1100px]:hidden',
                  )}
                >
                  {column === 'fields' ? '' : t(`project.list.${column}`)}
                </th>
              ))}
            </tr>
          </thead>
          {groups.map((group) => {
            const done = group.tickets.filter((ticket) => ticket.category === 'done').length;
            return (
              <tbody key={group.id}>
                {groupBy !== 'none' && (
                  <tr className="h-9 border-b bg-muted/40">
                    <th colSpan={columns.length} scope="rowgroup" className="pl-3 text-left text-xs font-semibold">
                      <span className="flex items-center gap-2">
                        {group.color && <span aria-hidden="true" className="size-2 rounded-full" style={{ background: group.color }} />}
                        {group.name}
                        <span className="font-normal text-muted-foreground">{t('project.list.count', { count: group.tickets.length })}</span>
                        {groupBy === 'milestone' && (
                          <span className="font-normal text-muted-foreground">
                            - {done} / {group.tickets.length} {t(`common.categories.done`).toLowerCase()}
                          </span>
                        )}
                      </span>
                    </th>
                  </tr>
                )}
                {group.tickets.map((ticket) => (
                  <Row key={ticket.key} ticket={ticket} config={config} isSelected={(cursor ?? openKey) === ticket.key} onOpen={open} />
                ))}
              </tbody>
            );
          })}
        </table>
      </div>
      <TicketCursorHints />
      {pickerElement}
    </div>
  );
}
