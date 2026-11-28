// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The tickets the search of the palette found: Enter opens the side panel, Cmd+Enter the full page.

import { useNavigate } from '@tanstack/react-router';
import type { TicketSummary } from '@waypoint/client';
import { Command as CommandPrimitive } from 'cmdk';
import { useTranslation } from 'react-i18next';

import { StatusDot, TypeIcon } from '@/components/bits';
import { statusOf, typeOf } from '@/lib/config';
import { useConfiguration } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

export function TicketResults({ tickets, go }: { tickets: TicketSummary[]; go: (work: () => void) => () => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { open: openTicket } = useOpenTicket();
  const { data: config } = useConfiguration();
  if (tickets.length === 0) return null;
  return (
    <CommandPrimitive.Group heading={t('palette.groups.tickets')}>
      {tickets.map((ticket) => {
        const status = statusOf(config, ticket.status_id);
        return (
          <CommandPrimitive.Item
            key={ticket.id}
            value={`ticket-${ticket.key}`}
            onSelect={go(() => openTicket(ticket.key))}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
                event.preventDefault();
                go(() => void navigate({ to: '/tickets/$key', params: { key: ticket.key } }))();
              }
            }}
            className="flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-[13px] data-[selected=true]:bg-muted"
          >
            <TypeIcon type={typeOf(config, ticket.type_id)} size={20} />
            <span className="font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
            <span className="flex-1 truncate">{ticket.title}</span>
            {status && (
              <span className="flex items-center gap-1.5 text-xs text-subtle">
                <StatusDot color={status.color} />
                {status.name}
              </span>
            )}
          </CommandPrimitive.Item>
        );
      })}
    </CommandPrimitive.Group>
  );
}
