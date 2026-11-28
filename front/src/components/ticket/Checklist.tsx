// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// One checklist of a ticket: acceptance criteria or subtasks, each its own list.

import type { ChecklistItem, ChecklistKind } from '@waypoint/client';
import { ArrowUp, Pencil, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { useAction } from '@/lib/queries';

export function Checklist({
  ticketKey,
  kind,
  items,
  isReadOnly = false,
}: {
  ticketKey: string;
  kind: ChecklistKind;
  items: ChecklistItem[];
  isReadOnly?: boolean;
}) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState('');
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);
  const add = useAction((client, text: string) => client.addChecklistItem(ticketKey, kind, text));
  const change = useAction(
    (client, itemId: string, patch: { text?: string; checked?: boolean; after?: string | null }) =>
      client.updateChecklistItem(ticketKey, itemId, patch),
  );
  const remove = useAction((client, itemId: string) => client.removeChecklistItem(ticketKey, itemId));
  const mine = items.filter((item) => item.kind === kind);
  const done = mine.filter((item) => item.checked).length;
  const title = kind === 'criterion' ? t('ticket.criteria') : t('ticket.subtasks');
  const headingId = `checklist-${kind}`;

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <h3 id={headingId} className="m-0 text-xs font-semibold text-muted-foreground">
          {title}
        </h3>
        {mine.length > 0 && (
          <span className="text-xs text-muted-foreground">
            {done} / {mine.length}
          </span>
        )}
      </div>
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {mine.map((item, index) => (
          <li key={item.id} className="group flex items-start gap-2 rounded-md px-1 py-0.5 hover:bg-muted/60">
            <Checkbox
              id={`item-${item.id}`}
              className="mt-0.5"
              checked={item.checked}
              disabled={isReadOnly}
              onCheckedChange={(checked) => void change.run(item.id, { checked: checked === true })}
            />
            {editing?.id === item.id ? (
              <Input
                autoFocus
                aria-label={t('ticket.editItem', { text: item.text })}
                className="h-7 flex-1"
                value={editing.text}
                onChange={(event) => setEditing({ id: item.id, text: event.target.value })}
                onBlur={() => setEditing(null)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter' && editing.text.trim()) {
                    void change.run(item.id, { text: editing.text.trim() });
                    setEditing(null);
                  }
                  if (event.key === 'Escape') {
                    event.stopPropagation();
                    setEditing(null);
                  }
                }}
              />
            ) : (
              <label htmlFor={`item-${item.id}`} className={item.checked ? 'flex-1 text-[13px] text-muted-foreground line-through' : 'flex-1 text-[13px]'}>
                {item.text}
              </label>
            )}
            {!isReadOnly && (
              <span className="flex gap-0.5 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
                {index > 0 && (
                  <button
                    type="button"
                    aria-label={t('ticket.moveItemUp', { text: item.text })}
                    className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-card"
                    onClick={() => void change.run(item.id, { after: mine[index - 2]?.id ?? null })}
                  >
                    <ArrowUp size={13} aria-hidden="true" />
                  </button>
                )}
                <button
                  type="button"
                  aria-label={t('ticket.editItem', { text: item.text })}
                  className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-card"
                  onClick={() => setEditing({ id: item.id, text: item.text })}
                >
                  <Pencil size={13} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  aria-label={t('ticket.removeItem', { text: item.text })}
                  className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-card"
                  onClick={() => void remove.run(item.id)}
                >
                  <X size={13} aria-hidden="true" />
                </button>
              </span>
            )}
          </li>
        ))}
      </ul>
      {!isReadOnly && (
        <Input
          aria-label={kind === 'criterion' ? t('ticket.newCriterion') : t('ticket.newSubtask')}
          placeholder={kind === 'criterion' ? t('ticket.newCriterion') : t('ticket.newSubtask')}
          className="h-8 border-dashed text-[13px]"
          value={draft}
          maxLength={1000}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && draft.trim()) {
              void add.run(draft.trim());
              setDraft('');
            }
          }}
        />
      )}
    </section>
  );
}
