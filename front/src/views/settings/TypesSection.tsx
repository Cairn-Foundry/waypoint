// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The ticket types: name, icon, color and the markdown template a new ticket starts from.

import type { Configuration, TicketType } from '@waypoint/client';
import { Plus } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ColorPicker } from '@/components/ColorPicker';
import { TYPE_ICON_NAMES, TypeIcon } from '@/components/bits';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useAction } from '@/lib/queries';

import { SettingsSection } from './parts';

interface Draft {
  name: string;
  icon: string;
  color: string;
  template: string;
}

const NEW_DRAFT: Draft = { name: '', icon: 'circle', color: '#71717A', template: '' };

export function TypesSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState<TicketType | 'new' | null>(null);
  const active = config.types.filter((type) => !type.archived_at);
  const archived = config.types.filter((type) => type.archived_at);
  const isFull = active.length >= config.limits.ticket_types;
  const update = useAction((client, id: string, archivedNow: boolean) => client.updateTicketType(id, { archived: archivedNow }));

  return (
    <SettingsSection
      id="types"
      title={t('settings.sections.types')}
      hint={t('settings.types.count', { count: active.length, max: config.limits.ticket_types })}
    >
      <div className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-3">
        {active.map((type) => (
          <div key={type.id} className="flex flex-col gap-2.5 rounded-[10px] border p-3">
            <div className="flex items-center gap-2">
              <TypeIcon type={type} />
              <span className="flex-1 truncate text-[13px] font-medium">{type.name}</span>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                disabled={active.length <= 1}
                onClick={() => void update.run(type.id, true)}
              >
                {t('settings.types.archive')}
              </Button>
            </div>
            <pre className="m-0 line-clamp-4 min-h-12 overflow-hidden rounded-md bg-muted p-2 font-mono text-[11px] whitespace-pre-wrap text-subtle">
              {type.template.trim() || t('settings.types.emptyTemplate')}
            </pre>
            <Button type="button" variant="outline" size="sm" className="self-start" onClick={() => setEditing(type)}>
              {t('settings.types.editTemplate')}
            </Button>
          </div>
        ))}
        <button
          type="button"
          disabled={isFull}
          title={isFull ? t('settings.types.full') : undefined}
          onClick={() => setEditing('new')}
          className="flex min-h-32 items-center justify-center gap-2 rounded-[10px] border border-dashed text-[13px] text-muted-foreground hover:bg-muted disabled:opacity-50"
        >
          <Plus size={15} aria-hidden="true" />
          {t('settings.types.new')}
        </button>
      </div>
      {archived.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          <span>{t('settings.types.archived')}</span>
          {archived.map((type) => (
            <Button key={type.id} type="button" variant="outline" size="xs" disabled={isFull} onClick={() => void update.run(type.id, false)}>
              {t('settings.types.restore')} {type.name}
            </Button>
          ))}
        </div>
      )}
      <TypeDialog editing={editing} onClose={() => setEditing(null)} />
    </SettingsSection>
  );
}

function TypeDialog({ editing, onClose }: { editing: TicketType | 'new' | null; onClose: () => void }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<Draft>(NEW_DRAFT);
  useEffect(() => {
    if (editing === 'new') setDraft(NEW_DRAFT);
    else if (editing) setDraft({ name: editing.name, icon: editing.icon, color: editing.color, template: editing.template });
  }, [editing]);

  const save = useAction(
    (client, value: Draft) =>
      editing === 'new' || !editing ? client.createTicketType(value) : client.updateTicketType(editing.id, value),
    { onSuccess: onClose },
  );
  const preview: TicketType = {
    id: 'preview',
    name: draft.name,
    icon: draft.icon,
    color: draft.color,
    template: draft.template,
    position: '',
    archived_at: null,
  };

  return (
    <Dialog open={editing !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>
            {editing === 'new' ? t('settings.types.new') : t('settings.types.edit', { name: editing?.name ?? '' })}
          </DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (draft.name.trim()) void save.run({ ...draft, name: draft.name.trim() });
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) event.currentTarget.requestSubmit();
          }}
        >
          <div className="grid grid-cols-[1fr_auto] items-end gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="type-name">{t('settings.types.name')}</Label>
              <Input id="type-name" autoFocus maxLength={40} value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="type-color">{t('settings.types.color')}</Label>
              <ColorPicker
                id="type-color"
                value={draft.color}
                label={t('settings.types.color')}
                onChange={(color) => setDraft({ ...draft, color })}
                className="h-9 w-14 rounded-md border shadow-xs"
              >
                <span aria-hidden="true" className="size-5 rounded-full ring-1 ring-border" style={{ background: draft.color }} />
              </ColorPicker>
            </div>
          </div>
          <fieldset className="flex flex-col gap-1.5">
            <legend className="mb-1.5 text-sm font-medium">{t('settings.types.icon')}</legend>
            <div className="flex flex-wrap gap-1.5">
              {TYPE_ICON_NAMES.map((icon) => (
                <label
                  key={icon}
                  className="grid size-9 cursor-pointer place-items-center rounded-lg border has-checked:border-ring has-checked:ring-2 has-checked:ring-ring/30"
                >
                  <input
                    type="radio"
                    name="type-icon"
                    value={icon}
                    checked={draft.icon === icon}
                    onChange={() => setDraft({ ...draft, icon })}
                    className="sr-only"
                    aria-label={icon}
                  />
                  <TypeIcon type={{ ...preview, icon, name: icon }} size={22} />
                </label>
              ))}
            </div>
          </fieldset>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="type-template">{t('settings.types.template')}</Label>
            <Textarea
              id="type-template"
              rows={9}
              className="font-mono text-xs"
              value={draft.template}
              onChange={(e) => setDraft({ ...draft, template: e.target.value })}
            />
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              {t('common.actions.cancel')}
            </Button>
            <Button type="submit" disabled={!draft.name.trim() || save.isPending}>
              {editing === 'new' ? t('common.actions.create') : t('common.actions.save')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
