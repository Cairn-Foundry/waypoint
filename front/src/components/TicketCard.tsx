// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A ticket as a card: board columns, the ready queue of the overview, the inbox.

import type { TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { AlertTriangle, Clock } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { ActorStack, BlockedMark, LabelChip, PriorityBars, ProjectSquare, TypeIcon } from '@/components/bits';
import { labelOf, typeOf, useFieldText } from '@/lib/config';
import { useConfiguration, useProjects } from '@/lib/queries';

export function TicketCard({
  ticket,
  isSelected = false,
  showProject = false,
  onOpen,
}: {
  ticket: TicketSummary;
  isSelected?: boolean;
  showProject?: boolean;
  onOpen?: (key: string) => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: projects } = useProjects();
  const fieldText = useFieldText();
  const project = projects?.find((p) => p.id === ticket.project_id);
  const checks = ticket.criteria_total + ticket.subtasks_total;
  const done = ticket.criteria_done + ticket.subtasks_done;
  const label = ticket.label_ids.map((id) => labelOf(config, id)).find(Boolean);
  const cardFields = (config?.custom_fields ?? []).filter((f) => f.show_on_card && ticket.card_fields[f.key] !== undefined);

  return (
    <button
      type="button"
      data-ticket-key={ticket.key}
      onClick={() => onOpen?.(ticket.key)}
      className={cn(
        'flex w-full flex-col gap-2.5 rounded-[10px] border bg-card p-3 text-left transition-shadow hover:shadow-sm',
        isSelected && 'border-ready shadow-[0_0_0_3px_var(--ready-soft)]',
      )}
    >
      <span className="flex w-full items-center gap-2">
        <TypeIcon type={typeOf(config, ticket.type_id)} />
        <span className="font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
        {showProject && project && (
          <span className="flex min-w-0 items-center gap-1.5 text-[11px] text-subtle">
            <ProjectSquare color={project.color} size={7} />
            <span className="truncate">{project.name}</span>
          </span>
        )}
        <span className="flex-1" />
        {ticket.is_blocked && <BlockedMark />}
        {ticket.is_stale && (
          <span title={t('common.stale')} className="text-warn-text">
            <Clock size={13} aria-label={t('common.stale')} />
          </span>
        )}
        {ticket.category === 'ready' && !ticket.is_dor_met && (
          <span title={t('common.dorWarning')} className="text-warn-text">
            <AlertTriangle size={13} aria-label={t('common.dorWarning')} />
          </span>
        )}
        <PriorityBars priority={ticket.priority} />
      </span>
      <span className="line-clamp-2 min-h-[2.7em] w-full text-[13.5px] leading-snug font-medium">{ticket.title}</span>
      <span className="flex w-full items-center gap-2.5 text-[11px] text-subtle">
        {checks > 0 && (
          <span className="flex items-center gap-1.5" title={`${done} / ${checks}`}>
            <span className="h-1 w-[22px] overflow-hidden rounded-full bg-border">
              <span className="block h-1 bg-done" style={{ width: `${(done / checks) * 100}%` }} />
            </span>
            {done}/{checks}
          </span>
        )}
        {cardFields.map((field) => (
          <span key={field.id} className="truncate" title={field.name}>
            {fieldText(field, ticket.card_fields[field.key])}
          </span>
        ))}
        {label && <LabelChip label={label} />}
        <span className="flex-1" />
        <ActorStack actors={ticket.assignees} />
      </span>
    </button>
  );
}
