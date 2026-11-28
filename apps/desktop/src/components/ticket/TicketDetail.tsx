// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The detail of one ticket, shared by the side panel and the full page.

import { Link } from '@tanstack/react-router';
import type { Ticket } from '@waypoint/client';
import { cn } from 'cn';
import { ChevronDown, Maximize2, MoreHorizontal, Pencil, Trash2, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { BlockedMark, PriorityBars, StatusDot, TypeIcon } from '@/components/bits';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Markdown } from '@/components/Markdown';
import { statusOf, typeOf } from '@/lib/config';
import { isTyping } from '@/lib/keyboard';
import { useAction, useActors, useConfiguration } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';

import { ActivityFeed } from './ActivityFeed';
import { Checklist } from './Checklist';
import { MarkdownField } from './DescriptionEditor';
import { DorBox } from './DorBox';
import { shortDate } from './format';
import { PICKER_KEYS, TicketPicker, type PickedTicket, type PickerKind } from './pickers';
import { Properties } from './Properties';

export function pickedFromTicket(ticket: Ticket): PickedTicket {
  return {
    key: ticket.key,
    project_key: ticket.project_key,
    status_id: ticket.status_id,
    type_id: ticket.type_id,
    priority: ticket.priority,
    milestone_id: ticket.milestone_id,
    assigneeIds: ticket.assignees.map((a) => a.id),
    labelIds: ticket.labels.map((l) => l.id),
  };
}

function TitleEditor({ ticket, isLarge }: { ticket: Ticket; isLarge: boolean }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<string | null>(null);
  const save = useAction((client, title: string) => client.updateTicket(ticket.key, { title }));
  const className = isLarge ? 'text-2xl font-semibold tracking-tight' : 'text-[19px] leading-snug font-semibold tracking-tight';
  if (draft === null) {
    // The full page is the ticket itself: its title is the h1; in the side panel it ranks under the view.
    const Heading = isLarge ? 'h1' : 'h2';
    return (
      <Heading className={cn('m-0', className)}>
        <button type="button" title={t('ticket.editTitle')} className="w-full rounded-md text-left hover:bg-muted/60" onClick={() => setDraft(ticket.title)}>
          {ticket.title}
        </button>
      </Heading>
    );
  }
  const commit = () => {
    const title = draft.trim();
    if (title && title !== ticket.title) void save.run(title);
    setDraft(null);
  };
  return (
    <Input
      autoFocus
      aria-label={t('ticket.title')}
      maxLength={200}
      className={cn('h-auto py-1', className)}
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        if (event.key === 'Escape') {
          event.stopPropagation();
          setDraft(null);
        }
      }}
    />
  );
}

function Description({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<string | null>(null);
  const save = useAction((client, description: string) => client.updateTicket(ticket.key, { description }), {
    onSuccess: () => setDraft(null),
  });
  return (
    <section aria-labelledby="description-heading" className="flex flex-col gap-1.5">
      <div className="flex items-center gap-2">
        <h3 id="description-heading" className="m-0 text-xs font-semibold text-muted-foreground">
          {t('ticket.description')}
        </h3>
        {draft === null && (
          <button
            type="button"
            aria-label={t('ticket.editDescription')}
            title={t('ticket.editDescription')}
            className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-muted"
            onClick={() => setDraft(ticket.description)}
          >
            <Pencil size={12} aria-hidden="true" />
          </button>
        )}
      </div>
      {draft === null ? (
        ticket.description.trim() ? (
          <div onDoubleClick={() => setDraft(ticket.description)}>
            <Markdown text={ticket.description} />
          </div>
        ) : (
          <button type="button" className="rounded-md px-1 py-2 text-left text-[13px] text-muted-foreground hover:bg-muted/60" onClick={() => setDraft('')}>
            {t('ticket.noDescription')}
          </button>
        )
      ) : (
        <div className="flex flex-col gap-2">
          <MarkdownField value={draft} onChange={setDraft} onSubmit={() => void save.run(draft)} label={t('ticket.description')} autoFocus />
          <div className="flex gap-1.5">
            <Button size="sm" onClick={() => void save.run(draft)} disabled={save.isPending}>
              {t('common.actions.save')} <span className="font-mono text-[11px]">⌘↵</span>
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setDraft(null)}>
              {t('common.actions.cancel')}
            </Button>
          </div>
        </div>
      )}
    </section>
  );
}

export function TicketDetail({
  ticket,
  variant,
  onClose,
}: {
  ticket: Ticket;
  variant: 'panel' | 'page';
  onClose?: () => void;
}) {
  const { t, i18n } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: actors } = useActors();
  const { open } = useOpenTicket();
  const [picker, setPicker] = useState<PickerKind | null>(null);
  const [isDeleting, setDeleting] = useState(false);
  const human = actors?.find((a) => a.kind === 'human');
  const status = statusOf(config, ticket.status_id);
  const type = typeOf(config, ticket.type_id);
  const isClosed = ticket.category === 'done' || ticket.category === 'cancelled';
  const isMine = !!human && ticket.assignees.some((a) => a.id === human.id);
  const claim = useAction((client) => client.claimTicket(ticket.key), { onSuccess: () => toast.success(t('ticket.claimed', { key: ticket.key })) });
  const release = useAction((client) => client.releaseTicket(ticket.key), { onSuccess: () => toast.success(t('ticket.released', { key: ticket.key })) });
  const remove = useAction((client) => client.deleteTicket(ticket.key), {
    onSuccess: () => {
      toast.success(t('ticket.deleted', { key: ticket.key }));
      if (onClose) onClose();
      else open(null);
    },
  });
  const criteria = ticket.checklist.filter((item) => item.kind === 'criterion');
  const criteriaDone = criteria.filter((item) => item.checked).length;

  // S T P A L M act on this ticket, unless a board or list behind holds a cursor of its own.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey) return;
      if (document.querySelector('[data-ticket-cursor], [role="dialog"], [role="alertdialog"]')) return;
      const kind = PICKER_KEYS[event.key.toLowerCase()];
      if (kind) {
        event.preventDefault();
        setPicker(kind);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const header = (
    <div className="flex flex-wrap items-center gap-2">
      <TypeIcon type={type} size={24} />
      <span className="font-mono text-xs text-muted-foreground">{ticket.key}</span>
      <button
        type="button"
        onClick={() => setPicker('status')}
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
    </div>
  );

  const tiles = (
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
            strokeDasharray={`${criteria.length ? (criteriaDone / criteria.length) * 56.5 : 0} 57`}
            transform="rotate(-90 12 12)"
          />
        </svg>
        <span className="text-[13px] font-semibold">
          {criteriaDone} / {criteria.length}
        </span>
      </div>
    </div>
  );

  const facts = [
    t('ticket.created', { date: shortDate(ticket.created_at, i18n.language), name: ticket.created_by.display_name }),
    ticket.started_at ? t('ticket.started', { date: shortDate(ticket.started_at, i18n.language) }) : null,
    ticket.completed_at ? t('ticket.completed', { date: shortDate(ticket.completed_at, i18n.language) }) : null,
    ticket.aliases.length > 0 ? t('ticket.aliases', { keys: ticket.aliases.join(', ') }) : null,
  ].filter(Boolean);

  const body = (
    <>
      <Description ticket={ticket} />
      <Checklist ticketKey={ticket.key} kind="criterion" items={ticket.checklist} />
      <Checklist ticketKey={ticket.key} kind="subtask" items={ticket.checklist} />
      <ActivityFeed ticket={ticket} humanId={human?.id} />
    </>
  );

  const side = (
    <>
      {tiles}
      <Properties ticket={ticket} onPick={setPicker} />
      {!isClosed && <DorBox report={ticket.dor} />}
      <ul className="m-0 flex list-none flex-col gap-0.5 p-0 text-[11px] text-muted-foreground">
        {facts.map((fact) => (
          <li key={fact}>{fact}</li>
        ))}
      </ul>
    </>
  );

  return (
    <>
      {variant === 'panel' ? (
        <div className="flex flex-col gap-[18px]">
          {header}
          <TitleEditor ticket={ticket} isLarge={false} />
          {side}
          {body}
        </div>
      ) : (
        <div className="flex flex-wrap gap-8">
          <article className="flex min-w-0 flex-[999_1_520px] flex-col gap-6">
            {header}
            <TitleEditor ticket={ticket} isLarge />
            {body}
          </article>
          <aside aria-label={t('ticket.customFields')} className="flex flex-[1_1_300px] flex-col gap-4 self-start rounded-xl border bg-card p-4 lg:max-w-[360px]">
            {side}
          </aside>
        </div>
      )}
      <TicketPicker kind={picker} ticket={picker ? pickedFromTicket(ticket) : null} onClose={() => setPicker(null)} />
      <AlertDialog open={isDeleting} onOpenChange={setDeleting}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('ticket.deleteTitle', { key: ticket.key })}</AlertDialogTitle>
            <AlertDialogDescription>{t('ticket.deleteBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction onClick={() => void remove.run()}>{t('common.actions.delete')}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
