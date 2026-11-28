// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The theme and the language of the person using the application: theirs alone, open to every member,
// administrator or not.

import { useTranslation } from 'react-i18next';

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useAction, useMyPreferences } from '@/lib/queries';

import { SettingRow, SettingsSection } from './parts';

const THEMES = ['system', 'light', 'dark'] as const;
const LANGUAGES = ['system', 'en', 'fr'] as const;

function Choice({
  label,
  value,
  options,
  optionLabel,
  onChange,
}: {
  label: string;
  value: string;
  options: readonly string[];
  optionLabel: (option: string) => string;
  onChange: (value: string) => void;
}) {
  return (
    <SettingRow title={label}>
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger className="w-40" aria-label={label}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {options.map((option) => (
            <SelectItem key={option} value={option}>
              {optionLabel(option)}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </SettingRow>
  );
}

export function PersonalSection() {
  const { t } = useTranslation();
  const { data: preferences } = useMyPreferences();
  const choose = useAction((client, patch: { theme?: string; language?: string }) => client.updateMyPreferences(patch));

  return (
    <SettingsSection id="personal" title={t('settings.sections.personal')} hint={t('settings.personal.hint')}>
      <Choice
        label={t('settings.personal.theme')}
        value={preferences?.theme ?? 'system'}
        options={THEMES}
        optionLabel={(theme) => t(`settings.personal.themes.${theme}`)}
        onChange={(theme) => void choose.run({ theme })}
      />
      <Choice
        label={t('settings.personal.language')}
        value={preferences?.language ?? 'system'}
        options={LANGUAGES}
        optionLabel={(language) => t(`settings.personal.languages.${language}`)}
        onChange={(language) => void choose.run({ language })}
      />
    </SettingsSection>
  );
}
