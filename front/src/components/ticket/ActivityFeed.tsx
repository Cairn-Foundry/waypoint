// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The history of a ticket: comments and events mixed in time order, each with its actor, and the
// comment composer.

import type { Activity, Comment, CustomField, JsonValue, Ticket } from '@waypoint/client';
import type { TFunction } from 'i18next';
import { Pencil, Trash2 } from 'lucide-react';
import { useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ActorAvatar } from '@/components/bits';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { Markdown } from '@/components/Markdown';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { useAction, useConfiguration, useTicketActivity } from '@/lib/queries';
import { useFormatShortcut } from '@/lib/keyboard';
import { relativeTime } from '@/lib/dates';

type Entry = { kind: 'event'; at: string; activity: Activity } | { kind: 'comment'; at: string; comment: Comment };

function text(value: JsonValue | undefined): string {
  return typeof value === 'string' ? value : value === null || value === undefined ? '' : JSON.stringify(value);
}

/** The fields an edit of the core names, as words; a custom field by its name in the configuration. */
const UPDATED_FIELDS = ['title', 'description', 'type', 'priority', 'project', 'milestone', 'repository', 'blocked_manual'];

function fieldLabel(t: TFunction, field: string, customFields: CustomField[]): string {
  if (field.startsWith('label:')) return t('ticket.updatedFields.labels');
  if (field.startsWith('field:')) {
    const key = field.slice(6);
    return customFields.find((custom) => custom.key === key)?.name ?? key;
  }
  return UPDATED_FIELDS.includes(field) ? t(`ticket.updatedFields.${field}`) : field;
}

export function describeEvent(t: TFunction, activity: Activity, customFields: CustomField[] = []): string {
  const payload = (activity.payload ?? {}) as Record<string, JsonValue>;
  if (activity.kind === 'ticket.status_changed') {
    const key = payload.forced === true ? 'ticket.events.ticket_status_forced' : 'ticket.events.ticket_status_changed';
    return t(key, { from: text(payload.from), to: text(payload.to) });
  }
  if (activity.kind === 'ticket.updated') {
    const fields = Object.keys(payload).map((field) => fieldLabel(t, field, customFields));
    return t('ticket.events.ticket_updated', { fields: [...new Set(fields)].join(', ') });
  }
  const key = `ticket.events.${activity.kind.replace('.', '_')}`;
  const values = {
    text: text(payload.text),
    key: text(payload.depends_on),
    actor: text(payload.actor),
    kind: activity.kind,
  };
  const out = t(key, values);
  return out === key ? t('ticket.events.other', values) : out;
}

export function ActivityFeed({ ticket, humanId }: { ticket: Ticket; humanId: string | undefined }) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { data: activity } = useTicketActivity(ticket.key);
  const { data: config } = useConfiguration();
  const [draft, setDraft] = useState('');
  const [editing, setEditing] = useState<{ id: string; body: string } | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const send = useAction((client, body: string) => client.addComment(ticket.key, body), { onSuccess: () => setDraft('') });
  const edit = useAction((client, id: string, body: string) => client.editComment(id, body), { onSuccess: () => setEditing(null) });
  const remove = useAction((client, id: string) => client.deleteComment(id));

  const entries = useMemo<Entry[]>(() => {
    const events: Entry[] = (activity ?? [])
      .filter((a) => !a.kind.startsWith('comment.'))
      .map((a) => ({ kind: 'event', at: a.created_at, activity: a }));
    const comments: Entry[] = ticket.comments.map((c) => ({ kind: 'comment', at: c.created_at, comment: c }));
    return [...events, ...comments].sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : 0));
  }, [activity, ticket.comments]);

  // `send.isPending` only turns true on the next render: a second Cmd+Enter in between would post twice.
  const isSending = useRef(false);
  const submit = () => {
    if (!draft.trim() || isSending.current) return;
    isSending.current = true;
    void send.run(draft.trim()).finally(() => (isSending.current = false));
  };

  return (
    <section aria-labelledby="activity-heading" className="flex flex-col gap-3 border-t pt-4">
      <h3 id="activity-heading" className="m-0 text-xs font-semibold text-muted-foreground">
        {t('ticket.activity')}
      </h3>
      <ol className="m-0 flex list-none flex-col gap-3 p-0">
        {entries.map((entry) =>
          entry.kind === 'event' ? (
            <li key={`e${entry.activity.id}`} className="flex gap-2.5 text-xs text-subtle">
              <ActorAvatar actor={entry.activity.actor} />
              <span className="flex-1 leading-5">
                <strong className="font-medium text-foreground">{entry.activity.actor.display_name}</strong>{' '}
                {describeEvent(t, entry.activity, config?.custom_fields)}
              </span>
              <time dateTime={entry.at} className="leading-5 text-faint">
                {relativeTime(entry.at, t)}
              </time>
            </li>
          ) : (
            <li key={`c${entry.comment.id}`} className="group flex gap-2.5">
              <ActorAvatar actor={entry.comment.author} />
              <div className="min-w-0 flex-1 rounded-lg border bg-card px-3 py-2">
                <div className="flex items-center gap-2 text-xs">
                  <strong className="font-medium">{entry.comment.author.display_name}</strong>
                  <time dateTime={entry.at} className="text-faint">
                    {relativeTime(entry.at, t)}
                  </time>
                  {entry.comment.edited_at && <span className="text-faint">({t('ticket.edited')})</span>}
                  {entry.comment.author.id === humanId && editing?.id !== entry.comment.id && (
                    <span className="ml-auto flex gap-0.5 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
                      <button
                        type="button"
                        aria-label={t('ticket.editComment')}
                        className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-muted"
                        onClick={() => setEditing({ id: entry.comment.id, body: entry.comment.body })}
                      >
                        <Pencil size={12} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        aria-label={t('ticket.deleteComment')}
                        className="grid size-6 place-items-center rounded text-muted-foreground hover:bg-muted"
                        onClick={() => setDeletingId(entry.comment.id)}
                      >
                        <Trash2 size={12} aria-hidden="true" />
                      </button>
                    </span>
                  )}
                </div>
                {editing?.id === entry.comment.id ? (
                  <div className="mt-2 flex flex-col gap-2">
                    <Textarea
                      autoFocus
                      aria-label={t('ticket.editComment')}
                      value={editing.body}
                      onChange={(event) => setEditing({ id: entry.comment.id, body: event.target.value })}
                      onKeyDown={(event) => {
                        if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && editing.body.trim()) {
                          void edit.run(editing.id, editing.body.trim());
                        }
                      }}
                    />
                    <div className="flex gap-1.5">
                      <Button size="xs" disabled={!editing.body.trim()} onClick={() => void edit.run(editing.id, editing.body.trim())}>
                        {t('common.actions.save')}
                      </Button>
                      <Button size="xs" variant="ghost" onClick={() => setEditing(null)}>
                        {t('common.actions.cancel')}
                      </Button>
                    </div>
                  </div>
                ) : (
                  <Markdown text={entry.comment.body} />
                )}
              </div>
            </li>
          ),
        )}
      </ol>
      <form
        className="flex flex-col gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <label htmlFor={`comment-${ticket.key}`} className="sr-only">
          {t('ticket.comment')}
        </label>
        <Textarea
          id={`comment-${ticket.key}`}
          rows={3}
          placeholder={t('ticket.commentPlaceholder')}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              submit();
            }
          }}
        />
        <div className="flex items-center justify-end gap-2">
          <span className="text-[11px] text-muted-foreground">Markdown</span>
          {/* A disabled button gets no pointer events: the wrapper carries the reason. */}
          <span title={draft.trim() ? undefined : t('ticket.sendEmpty')}>
            <Button type="submit" size="sm" disabled={!draft.trim() || send.isPending}>
              {t('ticket.send')} <span className="font-mono text-[11px]">{formatKeys('CommandOrControl+Enter')}</span>
            </Button>
          </span>
        </div>
      </form>
      <ConfirmDialog
        open={deletingId !== null}
        onOpenChange={(isOpen) => !isOpen && setDeletingId(null)}
        title={t('ticket.deleteCommentTitle')}
        description={t('ticket.deleteCommentBody')}
        confirmLabel={t('common.actions.delete')}
        onConfirm={() => deletingId && void remove.run(deletingId)}
      />
    </section>
  );
}
