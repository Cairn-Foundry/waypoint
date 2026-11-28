// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The title of a ticket, edited in place: Enter or leaving the field saves, Escape restores.

import type { Ticket } from '@waypoint/client';
import { cn } from 'cn';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Input } from '@/components/ui/input';
import { useAction } from '@/lib/queries';

export function TitleEditor({ ticket, isLarge }: { ticket: Ticket; isLarge: boolean }) {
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
      className={cn('h-auto py-1', className, isLarge ? 'md:text-2xl' : 'md:text-[19px]')}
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
