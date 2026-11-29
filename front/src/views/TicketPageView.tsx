// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A ticket in full page, with its project and milestone as a breadcrumb.

import { Link, useParams } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';

import { EmptyState } from '@/components/EmptyState';
import { TicketDetail } from '@/components/ticket/TicketDetail';
import { isNotFound } from '@/lib/errors';
import { useProject, useTicket } from '@/lib/queries';

export function TicketPageView() {
  const { t } = useTranslation();
  const { key } = useParams({ from: '/tickets/$key' });
  const { data: ticket, error, isError } = useTicket(key);
  const { data: project } = useProject(ticket?.project_key ?? '');
  const milestone = project?.milestones.find((m) => m.id === ticket?.milestone_id);

  // A refetch that fails keeps the ticket already shown, unless the core says it is gone (deleted, by
  // anyone): only then, or for a ticket never read, is it not found.
  if (isNotFound(error) || (!ticket && isError)) return <EmptyState title={t('ticket.notFound')} />;
  if (!ticket) return <p className="p-8 text-sm text-muted-foreground">{t('common.loading')}</p>;

  return (
    <div className="mx-auto flex max-w-[1200px] flex-col gap-5 px-8 py-6">
      <nav aria-label={t('ticket.breadcrumb')} className="flex items-center gap-2 text-[13px] text-muted-foreground">
        {project ? (
          <Link to="/projects/$key/$tab" params={{ key: project.project.key, tab: 'board' }} className="inline-flex min-h-6 items-center hover:text-foreground">
            {project.project.name}
          </Link>
        ) : (
          <Link to="/inbox" className="inline-flex min-h-6 items-center hover:text-foreground">
            {t('common.nav.inbox')}
          </Link>
        )}
        {milestone && project && (
          <>
            <span aria-hidden="true">/</span>
            <Link to="/projects/$key/$tab" params={{ key: project.project.key, tab: 'lots' }} className="inline-flex min-h-6 items-center hover:text-foreground">
              {milestone.name}
            </Link>
          </>
        )}
        <span aria-hidden="true">/</span>
        <span className="font-mono text-xs text-foreground">{ticket.key}</span>
      </nav>
      {/* Keyed by ticket so a draft of one ticket never carries over to the next. */}
      <TicketDetail key={ticket.id} ticket={ticket} variant="page" />
    </div>
  );
}
