// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The head of a ticket: its type, key and status, the claim or the release, the delete menu and, in
// the side panel, the full page and close buttons.

import { Link, useNavigate } from '@tanstack/react-router';
import type { Ticket } from '@waypoint/client';
import { ChevronDown, Maximize2, MoreHorizontal, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { BlockedMark, StatusDot, TypeIcon } from '@/components/bits';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { statusOf, typeOf } from '@/lib/config';
import { useAction, useConfiguration, useCurrentActor } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

import type { PickerKind } from './pickers';

export function TicketHeader({
  ticket,
  variant,
  onClose,
  onPick,
}: {
  ticket: Ticket;
  variant: 'panel' | 'page';
  onClose: (() => void) | undefined;
  onPick: (kind: PickerKind) => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: human } = useCurrentActor();
  const { open } = useOpenTicket();
  const navigate = useNavigate();
  const [isDeleting, setDeleting] = useState(false);
  const status = statusOf(config, ticket.status_id);
  const type = typeOf(config, ticket.type_id);
  const isMine = !!human && ticket.assignees.some((a) => a.id === human.id);
  const claim = useAction((client) => client.claimTicket(ticket.key), { onSuccess: () => toast.success(t('ticket.claimed', { key: ticket.key })) });
  const release = useAction((client) => client.releaseTicket(ticket.key), { onSuccess: () => toast.success(t('ticket.released', { key: ticket.key })) });
  const remove = useAction((client) => client.deleteTicket(ticket.key), {
    onSuccess: () => {
      toast.success(t('ticket.deleted', { key: ticket.key }));
      if (onClose) onClose();
      // The full page of a deleted ticket has nothing left to show: back to where the ticket lived.
      else if (variant === 'page')
        void navigate(
          ticket.project_key ? { to: '/projects/$key/$tab', params: { key: ticket.project_key, tab: 'board' } } : { to: '/inbox' },
        );
      else open(null);
    },
  });

  return (
    <div className="flex flex-wrap items-center gap-2">
      <TypeIcon type={type} size={24} />
      <span className="font-mono text-xs text-muted-foreground">{ticket.key}</span>
      <button
        type="button"
        onClick={() => onPick('status')}
        className="inline-flex items-center gap-1.5 rounded-full bg-muted px-2.5 py-1 text-xs font-medium"
        aria-label={`${t('ticket.status')}: ${status?.name ?? ''}`}
      >
        <StatusDot color={status?.color ?? '#71717A'} className="size-1.5" />
        {status?.name}
        <ChevronDown size={12} aria-hidden="true" />
      </button>
      {ticket.is_blocked && <BlockedMark />}
      <span className="flex-1" />
      {ticket.category === 'ready' && !ticket.is_blocked && (
        <Button size="sm" onClick={() => void claim.run()} disabled={claim.isPending}>
          {t('common.actions.claim')}
        </Button>
      )}
      {ticket.category === 'in_progress' && isMine && (
        <Button size="sm" variant="outline" onClick={() => void release.run()} disabled={release.isPending}>
          {t('common.actions.release')}
        </Button>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="icon-sm" variant="outline" aria-label={t('ticket.delete')}>
            <MoreHorizontal size={14} aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem variant="destructive" onSelect={() => setDeleting(true)}>
            <Trash2 size={14} aria-hidden="true" />
            {t('ticket.delete')}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {variant === 'panel' && (
        <>
          <Button size="icon-sm" variant="outline" asChild>
            <Link to="/tickets/$key" params={{ key: ticket.key }} aria-label={t('common.actions.openFullPage')} title={t('common.actions.openFullPage')}>
              <Maximize2 size={14} aria-hidden="true" />
            </Link>
          </Button>
          <Button size="icon-sm" variant="outline" onClick={onClose} aria-label={t('common.actions.closePanel')} title={t('common.actions.closePanel')}>
            <X size={14} aria-hidden="true" />
          </Button>
        </>
      )}
      <ConfirmDialog
        open={isDeleting}
        onOpenChange={setDeleting}
        title={t('ticket.deleteTitle', { key: ticket.key })}
        description={t('ticket.deleteBody')}
        confirmLabel={t('common.actions.delete')}
        onConfirm={() => void remove.run()}
      />
    </div>
  );
}
