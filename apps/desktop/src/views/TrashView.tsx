// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The trash: deleted tickets wait here, to be restored or removed for good.

import { RotateCcw, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { ProjectSquare, TypeIcon } from '@/components/bits';
import { EmptyState } from '@/components/EmptyState';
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
import { typeOf } from '@/lib/config';
import { useAction, useConfiguration, useProjects, useTickets } from '@/lib/queries';
import { relativeTime } from '@/views/home/dates';

const FILTER = { in_trash: true };

export function TrashView() {
  const { t } = useTranslation();
  const { data: tickets = [], isPending } = useTickets(FILTER);
  const { data: projects = [] } = useProjects(true);
  const { data: config } = useConfiguration();
  const [isConfirming, setConfirming] = useState(false);

  const restore = useAction((client, key: string) => client.restoreTicket(key), {
    onSuccess: (ticket) => toast.success(t('inbox.trash.restored', { key: ticket.key })),
  });
  const empty = useAction((client) => client.emptyTrash(), {
    onSuccess: (count) => toast.success(t('inbox.trash.emptied', { count })),
  });

  return (
    <div className="flex flex-col gap-5 px-8 pt-7 pb-8">
      <header className="flex flex-wrap items-end gap-3">
        <div className="min-w-60 flex-1">
          <h1 className="m-0 text-[22px] font-semibold tracking-tight">{t('inbox.trash.title')}</h1>
          <p className="mt-1 mb-0 text-[13px] text-muted-foreground">{t('inbox.trash.subtitle', { count: tickets.length })}</p>
        </div>
        <Button variant="outline" disabled={tickets.length === 0 || empty.isPending} onClick={() => setConfirming(true)}>
          <Trash2 aria-hidden="true" />
          {t('inbox.trash.empty')}
        </Button>
      </header>

      {!isPending && tickets.length === 0 ? (
        <EmptyState title={t('inbox.trash.emptyStateTitle')}>{t('inbox.trash.emptyStateBody')}</EmptyState>
      ) : (
        <ul className="m-0 flex list-none flex-col divide-y divide-line overflow-hidden rounded-xl border bg-card p-0">
          {tickets.map((ticket) => {
            const project = projects.find((p) => p.id === ticket.project_id);
            return (
              <li key={ticket.id} className="flex items-center gap-3 px-4 py-2.5">
                <TypeIcon type={typeOf(config, ticket.type_id)} />
                <span className="w-24 shrink-0 font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
                <span className="min-w-0 flex-1 truncate text-[13px]">{ticket.title}</span>
                {project && (
                  <span className="flex items-center gap-1.5 text-xs text-subtle">
                    <ProjectSquare color={project.color} size={8} />
                    {project.name}
                  </span>
                )}
                <span className="text-xs text-faint">{relativeTime(ticket.updated_at, t)}</span>
                <Button size="sm" variant="outline" disabled={restore.isPending} onClick={() => void restore.run(ticket.key)}>
                  <RotateCcw aria-hidden="true" />
                  {t('inbox.trash.restore')}
                </Button>
              </li>
            );
          })}
        </ul>
      )}

      <AlertDialog open={isConfirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('inbox.trash.emptyConfirmTitle')}</AlertDialogTitle>
            <AlertDialogDescription>{t('inbox.trash.emptyConfirmBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction onClick={() => void empty.run()}>{t('inbox.trash.empty')}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
