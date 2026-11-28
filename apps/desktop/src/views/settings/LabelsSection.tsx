// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The global labels, shared by every project: the free valve of personalisation.

import type { Configuration, Label } from '@waypoint/client';
import { Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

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
import { Input } from '@/components/ui/input';
import { useAction } from '@/lib/queries';

import { ColorSwatch, InlineName, SettingsSection } from './parts';

export function LabelsSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [color, setColor] = useState('#0EA5E9');
  const [deleting, setDeleting] = useState<Label | null>(null);
  const labels = config.labels.filter((label) => label.project_id === null);
  const create = useAction((client, value: { name: string; color: string }) => client.createLabel(value), {
    onSuccess: () => setName(''),
  });
  const update = useAction((client, id: string, patch: { name?: string; color?: string }) => client.updateLabel(id, patch));
  const remove = useAction((client, id: string) => client.deleteLabel(id));

  return (
    <SettingsSection id="labels" title={t('settings.sections.labels')} hint={t('settings.labels.hint')}>
      {labels.length === 0 ? (
        <p className="m-0 text-[13px] text-muted-foreground">{t('settings.labels.empty')}</p>
      ) : (
        <ul className="m-0 grid list-none grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-2 p-0">
          {labels.map((label) => (
            <li key={label.id} className="flex items-center gap-2 rounded-lg border px-2 py-1">
              <ColorSwatch value={label.color} label={t('settings.labels.color')} onChange={(next) => void update.run(label.id, { color: next })} />
              <InlineName
                value={label.name}
                label={t('settings.labels.rename', { name: label.name })}
                onSave={(next) => void update.run(label.id, { name: next })}
                className="flex-1"
              />
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                aria-label={t('settings.labels.delete', { name: label.name })}
                onClick={() => setDeleting(label)}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="flex items-center gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim()) void create.run({ name: name.trim(), color });
        }}
      >
        <ColorSwatch value={color} label={t('settings.labels.color')} onChange={setColor} />
        <Input
          aria-label={t('settings.labels.name')}
          placeholder={t('settings.labels.new')}
          value={name}
          maxLength={40}
          className="h-8 max-w-64"
          onChange={(event) => setName(event.target.value)}
        />
        <Button type="submit" size="sm" disabled={!name.trim() || create.isPending}>
          <Plus aria-hidden="true" />
          {t('common.actions.add')}
        </Button>
      </form>
      <AlertDialog open={deleting !== null} onOpenChange={(open) => !open && setDeleting(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('settings.labels.deleteTitle', { name: deleting?.name ?? '' })}</AlertDialogTitle>
            <AlertDialogDescription>{t('settings.labels.deleteBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                if (deleting) void remove.run(deleting.id);
                setDeleting(null);
              }}
            >
              {t('common.actions.delete')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </SettingsSection>
  );
}
