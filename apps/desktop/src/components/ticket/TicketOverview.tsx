// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// What a ticket says at a glance: its priority and criteria tiles, and the dates of its life.

import type { Ticket } from '@waypoint/client';
import { useTranslation } from 'react-i18next';

import { PriorityBars } from '@/components/bits';
import { shortDate } from '@/lib/dates';

/** The circumference of the criteria ring (r = 9), so the done share draws as a stroke length. */
const RING = 56.5;

export function TicketTiles({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const criteria = ticket.checklist.filter((item) => item.kind === 'criterion');
  const criteriaDone = criteria.filter((item) => item.checked).length;
  return (
    <div className="grid grid-cols-2 gap-2">
      <div className="flex h-[104px] flex-col gap-2 rounded-[10px] border p-3">
        <span className="truncate text-[11px] text-muted-foreground">{t('ticket.priority')}</span>
        <PriorityBars priority={ticket.priority} size="lg" />
        <span className="text-[13px] font-semibold">{t(`common.priorities.${ticket.priority}`)}</span>
      </div>
      <div className="flex h-[104px] flex-col gap-2 rounded-[10px] border p-3">
        <span className="truncate text-[11px] text-muted-foreground" title={t('ticket.criteria')}>
          {t('ticket.criteria')}
        </span>
        <svg width="24" height="24" viewBox="0 0 24 24" role="img" aria-label={`${criteriaDone} / ${criteria.length}`}>
          <circle cx="12" cy="12" r="9" fill="none" stroke="var(--border)" strokeWidth="4" />
          <circle
            cx="12"
            cy="12"
            r="9"
            fill="none"
            stroke="var(--done)"
            strokeWidth="4"
            strokeDasharray={`${criteria.length ? (criteriaDone / criteria.length) * RING : 0} 57`}
            transform="rotate(-90 12 12)"
          />
        </svg>
        <span className="text-[13px] font-semibold">
          {criteriaDone} / {criteria.length}
        </span>
      </div>
    </div>
  );
}

export function TicketFacts({ ticket }: { ticket: Ticket }) {
  const { t, i18n } = useTranslation();
  const facts = [
    t('ticket.created', { date: shortDate(ticket.created_at, i18n.language), name: ticket.created_by.display_name }),
    ticket.started_at ? t('ticket.started', { date: shortDate(ticket.started_at, i18n.language) }) : null,
    ticket.completed_at ? t('ticket.completed', { date: shortDate(ticket.completed_at, i18n.language) }) : null,
    ticket.aliases.length > 0 ? t('ticket.aliases', { keys: ticket.aliases.join(', ') }) : null,
  ].filter(Boolean);
  return (
    <ul className="m-0 flex list-none flex-col gap-0.5 p-0 text-[11px] text-muted-foreground">
      {facts.map((fact) => (
        <li key={fact}>{fact}</li>
      ))}
    </ul>
  );
}
