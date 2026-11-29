// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The quick capture: one line, `#KEY` to target a project, Tab to pick the type, Enter to save.
// Used by the floating capture window and by the capture dialog of the application.

import type { Ticket } from '@waypoint/client';
import { cn } from 'cn';
import { forwardRef, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Kbd, ProjectSquare } from '@/components/bits';
import { Logo } from '@/components/Logo';
import { useAction, useConfiguration, useProjects } from '@/lib/queries';

/** The `#KEY` a title targets, as the core reads it: the first tag of 2 to 6 letters. */
export function taggedKey(title: string): string | null {
  for (const word of title.split(/\s+/)) {
    const match = /^#([A-Za-z]{2,6})$/.exec(word);
    if (match?.[1]) return match[1].toUpperCase();
  }
  return null;
}

export interface CaptureFormHandle {
  focus: () => void;
  reset: () => void;
}

export const CaptureForm = forwardRef<
  CaptureFormHandle,
  {
    onSaved: (ticket: Ticket) => void;
    onClose: () => void;
    autoFocus?: boolean;
    /** The card is the whole capture window: it fills it, and the system draws the shadow. */
    isWindow?: boolean;
  }
>(function CaptureForm({ onSaved, onClose, autoFocus = true, isWindow = false }, ref) {
  const { t } = useTranslation();
  const { data: projects } = useProjects();
  const { data: config } = useConfiguration();
  const [title, setTitle] = useState('');
  // The type picked with Tab; until then the chip shows the one the core will give the capture.
  const [pickedTypeId, setPickedTypeId] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useImperativeHandle(ref, () => ({
    focus: () => input.current?.focus(),
    reset: () => {
      setTitle('');
      setPickedTypeId(null);
      input.current?.focus();
    },
  }));

  const types = useMemo(() => (config?.types ?? []).filter((type) => !type.archived_at), [config]);
  const tag = taggedKey(title);
  const project = tag ? projects?.find((p) => p.key === tag) : undefined;
  const type =
    types.find((item) => item.id === pickedTypeId) ?? types.find((item) => item.id === project?.default_type_id) ?? types[0];

  const capture = useAction((client, text: string, projectKey: string | null) =>
    client.capture({ title: text, ...(projectKey ? { project: projectKey } : {}) }),
  );
  const changeType = useAction((client, key: string, typeId: string) => client.updateTicket(key, { type: typeId }));

  const submit = async () => {
    const text = title.trim();
    if (!text || capture.isPending) return;
    const typeId = type?.id ?? null;
    const ticket = await capture.run(text, project ? project.key : null);
    if (!ticket) return;
    // The capture is saved: the form empties now, so a failed type change below never makes Enter create it twice.
    setTitle('');
    setPickedTypeId(null);
    // The capture lands with the default type of its project; another pick is applied right after.
    const typed = typeId && ticket.type_id !== typeId ? await changeType.run(ticket.key, typeId) : ticket;
    onSaved(typed ?? ticket);
  };

  return (
    <div
      className={cn(
        'overflow-hidden border bg-card',
        isWindow ? 'flex h-full flex-col' : 'rounded-[14px] shadow-[0_18px_50px_rgba(0,0,0,0.18)]',
      )}
    >
      <form
        className={cn('flex items-center gap-3 px-5 py-[18px]', isWindow && 'flex-1')}
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <Logo size={20} />
        <label htmlFor="capture-title" className="sr-only">
          {t('inbox.capture.label')}
        </label>
        <input
          ref={input}
          id="capture-title"
          type="text"
          autoFocus={autoFocus}
          autoComplete="off"
          maxLength={260}
          value={title}
          placeholder={t('inbox.capture.placeholder')}
          onChange={(event) => setTitle(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Tab' && types.length > 1) {
              event.preventDefault();
              const index = Math.max(0, types.findIndex((item) => item.id === type?.id));
              setPickedTypeId(types[(index + (event.shiftKey ? types.length - 1 : 1)) % types.length]?.id ?? null);
            } else if (event.key === 'Escape') {
              event.preventDefault();
              onClose();
            }
          }}
          className="min-w-0 flex-1 border-0 bg-transparent text-base text-foreground outline-none placeholder:text-faint"
        />
      </form>
      <div className="flex items-center gap-2 px-5 pb-3.5">
        {tag &&
          (project ? (
            <span className="flex items-center gap-1.5 rounded-full bg-muted px-2.5 py-0.5 text-xs font-medium">
              <ProjectSquare color={project.color} size={8} />
              {project.name} - {project.key}
            </span>
          ) : (
            <span className="rounded-full border border-dashed px-2.5 py-0.5 text-xs text-muted-foreground">
              {t('inbox.capture.unknownProject', { key: tag })}
            </span>
          ))}
        {type && <span className="rounded-full border px-2.5 py-0.5 text-xs text-subtle">{type.name}</span>}
        <span className="ml-auto text-xs text-muted-foreground">
          {project ? t('inbox.capture.toProject', { name: project.key }) : t('inbox.capture.toInbox')}
        </span>
      </div>
      <div className="flex flex-wrap gap-4 border-t border-line bg-background px-5 py-2.5 text-xs text-muted-foreground">
        <span>
          <Kbd>Enter</Kbd> {t('inbox.capture.save')}
        </span>
        <span>
          <Kbd>#</Kbd> {t('inbox.capture.projectHint')}
        </span>
        <span>
          <Kbd>Tab</Kbd> {t('inbox.capture.typeHint')}
        </span>
        <span className="ml-auto">
          <Kbd>Esc</Kbd> {t('inbox.capture.close')}
        </span>
      </div>
    </div>
  );
});
