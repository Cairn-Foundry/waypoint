// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The inbox: raw captures, with or without project, sorted from the keyboard.

import type { TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { Search, Zap } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Kbd, ProjectSquare, ShortcutHint } from '@/components/bits';
import { EmptyState } from '@/components/EmptyState';
import { useChangeStatus } from '@/components/StatusGate';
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
import { isTyping, moveCursor } from '@/lib/keyboard';
import { useAction, useProjects, useTickets } from '@/lib/queries';
import { useOpenTicket } from '@/lib/ui';
import { relativeTime } from '@/views/home/dates';
import { CaptureDialog, useCaptureShortcut } from '@/views/inbox/CaptureDialog';
import { groupCaptures } from '@/views/inbox/grouping';
import { TriagePane, type TriageHandle } from '@/views/inbox/TriagePane';

const FILTER = { category: ['triage' as const] };

export function InboxView() {
  const { t } = useTranslation();
  const { data: tickets = [], isPending } = useTickets(FILTER);
  const { data: projects = [] } = useProjects();
  const { open } = useOpenTicket();
  const changeStatus = useChangeStatus();
  const shortcut = useCaptureShortcut();
  const [query, setQuery] = useState('');
  const [cursor, setCursor] = useState<string | null>(null);
  const [toDelete, setToDelete] = useState<TicketSummary | null>(null);
  const [isCapturing, setCapturing] = useState(false);
  const search = useRef<HTMLInputElement>(null);
  const pane = useRef<TriageHandle>(null);

  const groups = useMemo(() => groupCaptures(tickets, query, new Date()), [tickets, query]);
  const ordered = useMemo(() => groups.flatMap((g) => g.items), [groups]);
  const keys = useMemo(() => ordered.map((ticket) => ticket.key), [ordered]);
  const current = ordered.find((ticket) => ticket.key === cursor) ?? ordered[0];
  const oldest = ordered[ordered.length - 1];

  const remove = useAction((client, key: string) => client.deleteTicket(key));

  /** After a capture leaves the inbox, the cursor lands on the next one. */
  const leave = (key: string) => {
    const index = keys.indexOf(key);
    setCursor(keys[index + 1] ?? keys[index - 1] ?? null);
  };

  const toDraft = async (ticket: TicketSummary) => {
    if (!ticket.project_id) return;
    if (await changeStatus({ key: ticket.key, status: 'draft' })) leave(ticket.key);
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === '/' && !isTyping(event)) {
        event.preventDefault();
        search.current?.focus();
        return;
      }
      if (isTyping(event) || event.altKey || document.querySelector('[role="dialog"], [role="alertdialog"]') || !current) return;
      const key = event.key;
      if ((event.metaKey || event.ctrlKey) && key === 'Enter') {
        event.preventDefault();
        open(current.key);
        return;
      }
      if (event.metaKey || event.ctrlKey) return;
      if (key === 'j' || key === 'k') {
        event.preventDefault();
        setCursor(moveCursor(keys, current.key, key === 'j' ? 1 : -1));
      } else if (key === 'd' || (key === 'Enter' && !(event.target as HTMLElement).closest('button, a, select'))) {
        event.preventDefault();
        void toDraft(current);
      } else if (key === 'p') {
        event.preventDefault();
        pane.current?.focusProjects();
      } else if (key === 't') {
        event.preventDefault();
        pane.current?.nextType();
      } else if (key === 'm') {
        event.preventDefault();
        pane.current?.focusMilestone();
      } else if (key === 'e') {
        event.preventDefault();
        pane.current?.rename();
      } else if (/^[1-9]$/.test(key)) {
        event.preventDefault();
        pane.current?.pickProject(Number(key) - 1);
      } else if (key === 'Backspace' || key === 'Delete') {
        event.preventDefault();
        setToDelete(current);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  return (
    <div className="flex flex-col gap-5 px-8 pt-7 pb-8">
      <header className="flex flex-wrap items-end gap-3">
        <div className="min-w-60 flex-1">
          <h1 className="m-0 text-[22px] font-semibold tracking-tight">{t('inbox.title')}</h1>
          <p className="mt-1 mb-0 text-[13px] text-muted-foreground">
            {t('inbox.subtitle', { count: tickets.length })}
            {oldest && ` - ${t('inbox.oldest', { when: relativeTime(oldest.created_at, t) })}`}
          </p>
        </div>
        <Button variant="outline" onClick={() => setCapturing(true)}>
          <Zap aria-hidden="true" />
          {t('common.actions.capture')}
          <ShortcutHint keys={shortcut} />
        </Button>
      </header>

      {!isPending && tickets.length === 0 ? (
        <EmptyState title={t('inbox.emptyTitle')}>
          {t('inbox.emptyBody', { shortcut })} <Kbd>{shortcut}</Kbd>
        </EmptyState>
      ) : (
        <div className="flex flex-wrap items-start gap-5">
          <section aria-label={t('inbox.captures')} className="flex max-w-[440px] min-w-0 flex-[1_1_340px] flex-col rounded-xl border bg-card p-2">
            <label className="mb-1.5 flex h-9 items-center gap-2 rounded-lg border px-2.5">
              <Search size={14} className="text-muted-foreground" aria-hidden="true" />
              <span className="sr-only">{t('inbox.search')}</span>
              <input
                ref={search}
                type="search"
                value={query}
                placeholder={t('inbox.search')}
                onChange={(event) => setQuery(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Escape' || event.key === 'Enter') (event.target as HTMLInputElement).blur();
                }}
                className="min-w-0 flex-1 border-0 bg-transparent text-[13px] outline-none"
              />
              <Kbd>/</Kbd>
            </label>
            {ordered.length === 0 && <p className="m-0 p-3 text-xs text-muted-foreground">{t('inbox.noMatch')}</p>}
            {groups.map(({ group, items }) => (
              <div key={group} role="list" aria-label={t(`inbox.group${group === 'today' ? 'Today' : group === 'week' ? 'Week' : 'Older'}`)}>
                <div className="flex items-center gap-2 px-2.5 pt-2.5 pb-1 text-[11px] font-medium text-faint">
                  <span>{t(`inbox.group${group === 'today' ? 'Today' : group === 'week' ? 'Week' : 'Older'}`)}</span>
                  <span aria-hidden="true" className="h-px flex-1 bg-line" />
                  <span>{items.length}</span>
                </div>
                {items.map((ticket) => {
                  const project = projects.find((p) => p.id === ticket.project_id);
                  const isCurrent = ticket.key === current?.key;
                  return (
                    <button
                      key={ticket.id}
                      type="button"
                      role="listitem"
                      aria-current={isCurrent || undefined}
                      onClick={() => setCursor(ticket.key)}
                      onDoubleClick={() => open(ticket.key)}
                      className={cn(
                        'grid w-full grid-cols-[minmax(0,1fr)_auto] gap-x-2.5 gap-y-1.5 rounded-lg px-2.5 py-2 text-left',
                        isCurrent ? 'bg-ready-soft' : 'hover:bg-muted/60',
                      )}
                    >
                      <span className={cn('text-[13.5px] leading-snug', isCurrent && 'font-medium')}>{ticket.title}</span>
                      <span className="mt-px text-[11.5px] whitespace-nowrap text-faint">{relativeTime(ticket.created_at, t)}</span>
                      <span className="col-span-2 flex items-center gap-2 text-[11.5px] text-muted-foreground">
                        {project ? (
                          <span className="flex items-center gap-1.5 rounded-md bg-muted px-1.5 py-0.5 text-subtle">
                            <ProjectSquare color={project.color} size={7} />
                            {project.name}
                          </span>
                        ) : (
                          <span className="rounded-md border border-dashed px-1.5 py-px text-faint">{t('inbox.noProject')}</span>
                        )}
                        <span className="ml-auto font-mono text-faint">{ticket.key}</span>
                      </span>
                    </button>
                  );
                })}
              </div>
            ))}
          </section>
          {current && (
            <TriagePane
              ref={pane}
              ticket={current}
              projects={projects}
              onDraft={() => void toDraft(current)}
              onOpen={() => open(current.key)}
              onDelete={() => setToDelete(current)}
            />
          )}
        </div>
      )}

      <AlertDialog open={toDelete !== null} onOpenChange={(isOpen) => !isOpen && setToDelete(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('inbox.deleteConfirmTitle')}</AlertDialogTitle>
            <AlertDialogDescription>{t('inbox.deleteConfirmBody', { key: toDelete?.key })}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                if (toDelete) {
                  leave(toDelete.key);
                  void remove.run(toDelete.key);
                }
                setToDelete(null);
              }}
            >
              {t('common.actions.delete')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <CaptureDialog open={isCapturing} onOpenChange={setCapturing} />
    </div>
  );
}
