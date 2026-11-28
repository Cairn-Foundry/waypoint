// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The custom fields: global, optionally limited to some types, maybe required by the DoR or shown on cards.

import type { Configuration, CustomField } from '@waypoint/client';
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { useAction } from '@/lib/queries';

import { FieldDialog } from './FieldDialog';
import { SettingsSection } from './parts';

export function FieldsSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState<CustomField | 'new' | null>(null);
  const active = config.custom_fields.filter((f) => !f.archived_at && !f.key.startsWith('deleted_'));
  const archived = config.custom_fields.filter((f) => f.archived_at && !f.key.startsWith('deleted_'));
  const isFull = active.length >= config.limits.active_custom_fields;
  const update = useAction((client, id: string, patch: Parameters<typeof client.updateCustomField>[1]) =>
    client.updateCustomField(id, patch),
  );
  const typeNames = (field: CustomField) =>
    field.type_ids.length === 0
      ? t('settings.fields.allTypes')
      : field.type_ids.map((id) => config.types.find((type) => type.id === id)?.name ?? '?').join(', ');

  return (
    <SettingsSection
      id="fields"
      title={t('settings.sections.fields')}
      hint={t('settings.fields.count', { count: active.length, max: config.limits.active_custom_fields })}
      actions={
        <Button type="button" size="sm" disabled={isFull} title={isFull ? t('settings.fields.full') : undefined} onClick={() => setEditing('new')}>
          <Plus aria-hidden="true" />
          {t('settings.fields.new')}
        </Button>
      }
    >
      {active.length === 0 ? (
        <p className="m-0 text-[13px] text-muted-foreground">{t('settings.fields.empty')}</p>
      ) : (
        <div className="overflow-x-auto rounded-[10px] border">
          <table className="w-full min-w-[720px] border-collapse text-[13px]">
            <thead>
              <tr className="border-b text-left text-xs text-muted-foreground">
                <th className="px-3 py-2 font-medium">{t('settings.fields.name')}</th>
                <th className="px-3 py-2 font-medium">{t('settings.fields.key')}</th>
                <th className="px-3 py-2 font-medium">{t('settings.fields.type')}</th>
                <th className="px-3 py-2 font-medium">{t('settings.fields.appliesTo')}</th>
                <th className="px-3 py-2 font-medium">{t('settings.fields.requiredForReady')}</th>
                <th className="px-3 py-2 font-medium">{t('settings.fields.showOnCard')}</th>
                <th className="px-3 py-2" />
              </tr>
            </thead>
            <tbody>
              {active.map((field) => (
                <tr key={field.id} className="border-b last:border-b-0">
                  <td className="px-3 py-2 font-medium">{field.name}</td>
                  <td className="px-3 py-2 font-mono text-xs text-subtle">{field.key}</td>
                  <td className="px-3 py-2">
                    <span className="rounded-full bg-muted px-2 py-px text-xs">{t(`settings.fields.types.${field.field_type}`)}</span>
                  </td>
                  <td className="px-3 py-2 text-subtle">{typeNames(field)}</td>
                  <td className="px-3 py-2">
                    <Switch
                      checked={field.required_for_ready}
                      aria-label={`${t('settings.fields.requiredForReady')} - ${field.name}`}
                      onCheckedChange={(checked) => void update.run(field.id, { required_for_ready: checked })}
                    />
                  </td>
                  <td className="px-3 py-2">
                    <Switch
                      checked={field.show_on_card}
                      aria-label={`${t('settings.fields.showOnCard')} - ${field.name}`}
                      onCheckedChange={(checked) => void update.run(field.id, { show_on_card: checked })}
                    />
                  </td>
                  <td className="px-3 py-2 text-right">
                    <Button type="button" variant="ghost" size="xs" onClick={() => setEditing(field)}>
                      {t('common.actions.edit')}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {archived.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          <span>{t('settings.fields.archived')}</span>
          {archived.map((field) => (
            <Button key={field.id} type="button" variant="outline" size="xs" disabled={isFull} onClick={() => void update.run(field.id, { archived: false })}>
              {t('settings.fields.restore')} {field.name}
            </Button>
          ))}
        </div>
      )}
      <FieldDialog config={config} editing={editing} onClose={() => setEditing(null)} />
    </SettingsSection>
  );
}
