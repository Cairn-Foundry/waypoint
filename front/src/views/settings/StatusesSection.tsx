// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The statuses: fixed categories, each with its statuses to rename, add, reorder, recolor, archive.

import type { Category, Configuration, Status } from '@waypoint/client';
import { Archive, ArchiveRestore, ChevronDown, ChevronUp, Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { CATEGORY_ORDER } from '@/lib/config';
import { useAction } from '@/lib/queries';

import { ColorSwatch, InlineName, SettingsSection } from './parts';

function byPosition(a: Status, b: Status) {
  return a.position < b.position ? -1 : a.position > b.position ? 1 : 0;
}

export function StatusesSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  return (
    <SettingsSection id="statuses" title={t('settings.sections.statuses')} hint={t('settings.statuses.hint', { max: config.limits.statuses_per_category })}>
      <div className="flex flex-col divide-y rounded-[10px] border">
        {CATEGORY_ORDER.map((category) => (
          <CategoryRow key={category} category={category} config={config} />
        ))}
      </div>
    </SettingsSection>
  );
}

function CategoryRow({ category, config }: { category: Category; config: Configuration }) {
  const { t } = useTranslation();
  const [isAdding, setAdding] = useState(false);
  const [name, setName] = useState('');
  const statuses = config.statuses.filter((s) => s.category === category).sort(byPosition);
  const active = statuses.filter((s) => !s.archived_at);
  const archived = statuses.filter((s) => s.archived_at);
  const isFull = active.length >= config.limits.statuses_per_category;
  const categoryName = t(`common.categories.${category}`);

  const update = useAction((client, id: string, patch: Parameters<typeof client.updateStatus>[1]) => client.updateStatus(id, patch));
  const move = useAction((client, id: string, after: string | null) => client.moveStatus(id, after));
  const create = useAction((client, statusName: string) => client.createStatus({ category, name: statusName }), {
    onSuccess: () => {
      setName('');
      setAdding(false);
    },
  });

  const moveBy = (index: number, step: -1 | 1) => {
    const status = active[index];
    if (!status) return;
    const others = active.filter((s) => s.id !== status.id);
    const target = index + step;
    // The status lands after the one before its new place, or first.
    const after = target <= 0 ? null : (others[target - 1]?.id ?? null);
    void move.run(status.id, after);
  };

  return (
    <div className="grid gap-3 p-3 min-[1200px]:grid-cols-[220px_minmax(0,1fr)]">
      <div className="flex flex-col gap-1">
        <span className="font-mono text-xs font-medium">{category}</span>
        <span className="text-xs text-muted-foreground">{t(`settings.statuses.categoryHints.${category}`)}</span>
      </div>
      <div className="flex min-w-0 flex-col gap-1.5">
        <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={categoryName}>
          {active.map((status, index) => (
            <li key={status.id} className="flex min-w-0 items-center gap-2 rounded-lg border bg-background px-2 py-1">
              <ColorSwatch
                value={status.color}
                label={t('settings.statuses.color', { name: status.name })}
                onChange={(color) => void update.run(status.id, { color })}
              />
              <InlineName
                value={status.name}
                label={t('settings.statuses.rename', { name: status.name })}
                onSave={(next) => void update.run(status.id, { name: next })}
                className="min-w-0 flex-1"
              />
              {status.is_default ? (
                <span className="rounded-full bg-muted px-2 py-px text-[11px] text-subtle">{t('settings.statuses.default')}</span>
              ) : (
                <Button type="button" variant="ghost" size="xs" onClick={() => void update.run(status.id, { is_default: true })}>
                  {t('settings.statuses.makeDefault')}
                </Button>
              )}
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                disabled={index === 0}
                aria-label={t('settings.statuses.moveUp', { name: status.name })}
                onClick={() => moveBy(index, -1)}
              >
                <ChevronUp aria-hidden="true" />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                disabled={index === active.length - 1}
                aria-label={t('settings.statuses.moveDown', { name: status.name })}
                onClick={() => moveBy(index, 1)}
              >
                <ChevronDown aria-hidden="true" />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                disabled={active.length <= 1}
                aria-label={t('settings.statuses.archive', { name: status.name })}
                title={t('settings.statuses.archive', { name: status.name })}
                onClick={() => void update.run(status.id, { archived: true })}
              >
                <Archive aria-hidden="true" />
              </Button>
            </li>
          ))}
        </ul>
        {isAdding ? (
          <form
            className="flex items-center gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              if (name.trim()) void create.run(name.trim());
            }}
          >
            <Input
              autoFocus
              aria-label={t('settings.statuses.newName')}
              placeholder={t('settings.statuses.newName')}
              value={name}
              maxLength={40}
              className="h-8"
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => event.key === 'Escape' && setAdding(false)}
            />
            <Button type="submit" size="sm" disabled={!name.trim() || create.isPending}>
              {t('common.actions.add')}
            </Button>
            <Button type="button" size="sm" variant="ghost" onClick={() => setAdding(false)}>
              {t('common.actions.cancel')}
            </Button>
          </form>
        ) : (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="self-start text-muted-foreground"
            disabled={isFull}
            title={isFull ? t('settings.statuses.full') : undefined}
            onClick={() => setAdding(true)}
          >
            <Plus aria-hidden="true" />
            {t('settings.statuses.add', { category: categoryName })}
          </Button>
        )}
        {archived.length > 0 && (
          <div className="flex flex-wrap items-center gap-2 pt-1 text-xs text-muted-foreground">
            <span>{t('settings.statuses.archived')}</span>
            {archived.map((status) => (
              <Button
                key={status.id}
                type="button"
                variant="outline"
                size="xs"
                disabled={isFull}
                aria-label={t('settings.statuses.restore', { name: status.name })}
                onClick={() => void update.run(status.id, { archived: false })}
              >
                <ArchiveRestore aria-hidden="true" />
                {status.name}
              </Button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
