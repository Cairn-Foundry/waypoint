// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The custom fields: global, optionally limited to some types, maybe required by the DoR or shown on cards.

import type { Configuration, CustomField, FieldType, NewCustomField, SelectOption } from '@waypoint/client';
import { Plus, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useAction } from '@/lib/queries';

import { SettingsSection } from './parts';

export const FIELD_TYPES: FieldType[] = ['text', 'long_text', 'number', 'date', 'select', 'multi_select', 'checkbox', 'url', 'actor'];

const isSelect = (type: FieldType) => type === 'select' || type === 'multi_select';

/** The key a name suggests: snake_case of its ASCII letters and digits. */
export function keyFromName(name: string): string {
  return name
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^[^a-z]+/, '')
    .replace(/_+$/, '')
    .slice(0, 64);
}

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

interface Draft {
  name: string;
  key: string;
  isKeyEdited: boolean;
  fieldType: FieldType;
  options: string[];
  typeIds: string[];
  isRequired: boolean;
  isOnCard: boolean;
}

const EMPTY: Draft = {
  name: '',
  key: '',
  isKeyEdited: false,
  fieldType: 'text',
  options: [],
  typeIds: [],
  isRequired: false,
  isOnCard: false,
};

function FieldDialog({ config, editing, onClose }: { config: Configuration; editing: CustomField | 'new' | null; onClose: () => void }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<Draft>(EMPTY);
  const [newOption, setNewOption] = useState('');
  const [removing, setRemoving] = useState<SelectOption | null>(null);
  const field = editing && editing !== 'new' ? (config.custom_fields.find((f) => f.id === editing.id) ?? editing) : null;

  useEffect(() => {
    setNewOption('');
    if (editing === 'new') setDraft(EMPTY);
    else if (editing)
      setDraft({
        name: editing.name,
        key: editing.key,
        isKeyEdited: true,
        fieldType: editing.field_type,
        options: [],
        typeIds: editing.type_ids,
        isRequired: editing.required_for_ready,
        isOnCard: editing.show_on_card,
      });
  }, [editing]);

  const close = () => onClose();
  const create = useAction((client, input: NewCustomField) => client.createCustomField(input), { onSuccess: close });
  const save = useAction(
    (client, id: string, patch: Parameters<typeof client.updateCustomField>[1]) => client.updateCustomField(id, patch),
    { onSuccess: close },
  );
  const addOption = useAction((client, id: string, name: string) => client.updateCustomField(id, { add_options: [{ name }] }), {
    onSuccess: () => setNewOption(''),
  });
  const renameOption = useAction((client, id: string, option: SelectOption) => client.updateCustomField(id, { rename_options: [option] }));
  const archive = useAction((client, id: string) => client.updateCustomField(id, { archived: true }), { onSuccess: close });
  const remove = useAction((client, id: string) => client.deleteCustomField(id), { onSuccess: close });

  const key = draft.isKeyEdited ? draft.key : keyFromName(draft.name);
  const isValid = draft.name.trim().length > 0 && (field !== null || /^[a-z][a-z0-9_]*$/.test(key));
  const activeTypes = config.types.filter((type) => !type.archived_at);

  const submit = () => {
    if (!isValid) return;
    if (field) {
      void save.run(field.id, {
        name: draft.name.trim(),
        field_type: draft.fieldType,
        type_ids: draft.typeIds,
        required_for_ready: draft.isRequired,
        show_on_card: draft.isOnCard,
      });
      return;
    }
    const input: NewCustomField = {
      key,
      name: draft.name.trim(),
      field_type: draft.fieldType,
      type_ids: draft.typeIds,
      required_for_ready: draft.isRequired,
      show_on_card: draft.isOnCard,
    };
    if (isSelect(draft.fieldType)) input.options = draft.options.map((name) => ({ name }));
    void create.run(input);
  };

  const toggleType = (id: string, checked: boolean) =>
    setDraft({ ...draft, typeIds: checked ? [...draft.typeIds, id] : draft.typeIds.filter((t) => t !== id) });

  return (
    <Dialog open={editing !== null} onOpenChange={(open) => !open && close()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{field ? t('settings.fields.edit') : t('settings.fields.new')}</DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            submit();
          }}
        >
          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="field-name">{t('settings.fields.name')}</Label>
              <Input id="field-name" autoFocus maxLength={40} value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="field-key">{t('settings.fields.key')}</Label>
              <Input
                id="field-key"
                className="font-mono"
                value={key}
                disabled={field !== null}
                aria-describedby="field-key-hint"
                maxLength={64}
                onChange={(e) => setDraft({ ...draft, key: e.target.value.toLowerCase(), isKeyEdited: true })}
              />
            </div>
          </div>
          <p id="field-key-hint" className="-mt-2 text-xs text-muted-foreground">
            {t('settings.fields.keyHint')}
          </p>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="field-type">{t('settings.fields.type')}</Label>
            <Select value={draft.fieldType} onValueChange={(value) => setDraft({ ...draft, fieldType: value as FieldType })}>
              <SelectTrigger id="field-type" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {FIELD_TYPES.map((type) => (
                  <SelectItem key={type} value={type}>
                    {t(`settings.fields.types.${type}`)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          {isSelect(draft.fieldType) && (
            <fieldset className="flex flex-col gap-2">
              <legend className="mb-1.5 text-sm font-medium">{t('settings.fields.options')}</legend>
              <ul className="m-0 flex list-none flex-col gap-1 p-0">
                {(field?.options ?? []).map((option) => (
                  <li key={option.id} className="flex items-center gap-2">
                    <Input
                      aria-label={t('settings.fields.optionName')}
                      defaultValue={option.name}
                      className="h-8"
                      onBlur={(e) => {
                        const name = e.target.value.trim();
                        if (field && name && name !== option.name) void renameOption.run(field.id, { ...option, name });
                      }}
                    />
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label={t('settings.fields.removeOption', { name: option.name })}
                      onClick={() => setRemoving(option)}
                    >
                      <X aria-hidden="true" />
                    </Button>
                  </li>
                ))}
                {!field &&
                  draft.options.map((name, index) => (
                    <li key={`${name}-${index}`} className="flex items-center gap-2">
                      <span className="flex-1 rounded-md border px-3 py-1.5 text-[13px]">{name}</span>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        aria-label={t('settings.fields.removeOption', { name })}
                        onClick={() => setDraft({ ...draft, options: draft.options.filter((_, i) => i !== index) })}
                      >
                        <X aria-hidden="true" />
                      </Button>
                    </li>
                  ))}
              </ul>
              <div className="flex items-center gap-2">
                <Input
                  aria-label={t('settings.fields.addOption')}
                  placeholder={t('settings.fields.addOption')}
                  value={newOption}
                  maxLength={40}
                  className="h-8"
                  onChange={(e) => setNewOption(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key !== 'Enter') return;
                    e.preventDefault();
                    const name = newOption.trim();
                    if (!name) return;
                    if (field) void addOption.run(field.id, name);
                    else {
                      setDraft({ ...draft, options: [...draft.options, name] });
                      setNewOption('');
                    }
                  }}
                />
              </div>
            </fieldset>
          )}
          <fieldset className="flex flex-col gap-2">
            <legend className="mb-1.5 text-sm font-medium">{t('settings.fields.appliesTo')}</legend>
            <p className="m-0 text-xs text-muted-foreground">{draft.typeIds.length === 0 ? t('settings.fields.allTypes') : null}</p>
            <div className="flex flex-wrap gap-3">
              {activeTypes.map((type) => (
                <label key={type.id} className="flex items-center gap-2 text-[13px]">
                  <Checkbox checked={draft.typeIds.includes(type.id)} onCheckedChange={(checked) => toggleType(type.id, checked === true)} />
                  {type.name}
                </label>
              ))}
            </div>
          </fieldset>
          <div className="flex flex-wrap gap-6">
            <label className="flex items-center gap-2 text-[13px]">
              <Switch checked={draft.isRequired} onCheckedChange={(checked) => setDraft({ ...draft, isRequired: checked })} />
              {t('settings.fields.requiredForReady')}
            </label>
            <label className="flex items-center gap-2 text-[13px]">
              <Switch checked={draft.isOnCard} onCheckedChange={(checked) => setDraft({ ...draft, isOnCard: checked })} />
              {t('settings.fields.showOnCard')}
            </label>
          </div>
          <DialogFooter className="sm:justify-between">
            {field ? (
              <div className="flex gap-2">
                <Button type="button" variant="outline" onClick={() => void archive.run(field.id)}>
                  {t('settings.fields.archive')}
                </Button>
                <Button type="button" variant="destructive" onClick={() => void remove.run(field.id)}>
                  {t('settings.fields.delete')}
                </Button>
              </div>
            ) : (
              <span />
            )}
            <div className="flex gap-2">
              <Button type="button" variant="outline" onClick={close}>
                {t('common.actions.cancel')}
              </Button>
              <Button type="submit" disabled={!isValid || create.isPending || save.isPending}>
                {field ? t('common.actions.save') : t('common.actions.create')}
              </Button>
            </div>
          </DialogFooter>
        </form>
        {field && <RemoveOptionDialog field={field} option={removing} onClose={() => setRemoving(null)} />}
      </DialogContent>
    </Dialog>
  );
}

const NO_REPLACEMENT = '__none__';

function RemoveOptionDialog({ field, option, onClose }: { field: CustomField; option: SelectOption | null; onClose: () => void }) {
  const { t } = useTranslation();
  const [replacement, setReplacement] = useState(NO_REPLACEMENT);
  useEffect(() => setReplacement(NO_REPLACEMENT), [option]);
  const remove = useAction(
    (client, optionId: string, to: string | null) => client.removeFieldOption(field.id, optionId, to),
    { onSuccess: onClose },
  );
  const others = field.options.filter((o) => o.id !== option?.id);
  return (
    <Dialog open={option !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t('settings.fields.removeTitle', { name: option?.name ?? '' })}</DialogTitle>
          <DialogDescription>{t('settings.fields.replacement', { name: option?.name ?? '' })}</DialogDescription>
        </DialogHeader>
        <Select value={replacement} onValueChange={setReplacement}>
          <SelectTrigger className="w-full" aria-label={t('settings.fields.replacement', { name: option?.name ?? '' })}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={NO_REPLACEMENT}>{t('settings.fields.noReplacement')}</SelectItem>
            {others.map((other) => (
              <SelectItem key={other.id} value={other.id}>
                {other.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose}>
            {t('common.actions.cancel')}
          </Button>
          <Button
            type="button"
            variant="destructive"
            disabled={remove.isPending}
            onClick={() => option && void remove.run(option.id, replacement === NO_REPLACEMENT ? null : replacement)}
          >
            {t('common.actions.remove')}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
