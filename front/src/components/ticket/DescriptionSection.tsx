// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The description of a ticket: markdown as it reads, the editor on a click or a double click.

import type { Ticket } from '@waypoint/client';
import { Pencil } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Markdown } from '@/components/Markdown';
import { Button } from '@/components/ui/button';
import { useAction } from '@/lib/queries';
import { useFormatShortcut } from '@/lib/keyboard';

import { MarkdownField } from './DescriptionEditor';

export function DescriptionSection({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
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
              {t('common.actions.save')} <span className="font-mono text-[11px]">{formatKeys('CommandOrControl+Enter')}</span>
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
