// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Theme, language, the quick capture shortcut and the name of the local person.

import type { Configuration } from '@waypoint/client';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { showError } from '@/lib/errors';
import { useAction, useCurrentActor, useMyPreferences } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';
import { isDesktop, shell } from '@/lib/shell';

import { InlineName, SettingRow, SettingsSection } from './parts';

const THEMES = ['system', 'light', 'dark'] as const;
const LANGUAGES = ['system', 'en', 'fr'] as const;

export function GeneralSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const { data: human } = useCurrentActor();
  const { data: preferences } = useMyPreferences();
  const { canUseLocalWorkspace } = useCapabilities();
  const [shortcut, setShortcut] = useState(config.settings.capture_shortcut);
  useEffect(() => setShortcut(config.settings.capture_shortcut), [config.settings.capture_shortcut]);

  const save = useAction((client, patch: { capture_shortcut?: string }) => client.updateSettings(patch));
  const choose = useAction((client, patch: { theme?: string; language?: string }) => client.updateMyPreferences(patch));
  const rename = useAction((client, id: string, name: string) => client.renameActor(id, name));

  const saveShortcut = async () => {
    const accelerator = shortcut.trim();
    if (!accelerator) return;
    try {
      // The shell checks the shortcut first: a refused one is never written to the settings.
      if (isDesktop()) await shell.setCaptureShortcut(accelerator);
      await save.run({ capture_shortcut: accelerator });
      toast.success(t('settings.general.captureSaved'));
    } catch (error) {
      showError(error);
    }
  };

  return (
    <SettingsSection id="general" title={t('settings.sections.general')}>
      <SettingRow title={t('settings.general.theme')}>
        <Select value={preferences?.theme ?? 'system'} onValueChange={(theme) => void choose.run({ theme })}>
          <SelectTrigger className="w-40" aria-label={t('settings.general.theme')}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {THEMES.map((theme) => (
              <SelectItem key={theme} value={theme}>
                {t(`settings.general.themes.${theme}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow title={t('settings.general.language')}>
        <Select value={preferences?.language ?? 'system'} onValueChange={(language) => void choose.run({ language })}>
          <SelectTrigger className="w-40" aria-label={t('settings.general.language')}>
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {LANGUAGES.map((language) => (
              <SelectItem key={language} value={language}>
                {t(`settings.general.languages.${language}`)}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </SettingRow>
      {canUseLocalWorkspace && (
      <SettingRow title={t('settings.general.capture')} hint={t('settings.general.captureHint')}>
        <form
          className="flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            void saveShortcut();
          }}
        >
          <Input
            aria-label={t('settings.general.capture')}
            value={shortcut}
            maxLength={60}
            className="h-8 w-64 font-mono text-xs"
            onChange={(event) => setShortcut(event.target.value)}
          />
          <Button type="submit" size="sm" variant="outline" disabled={shortcut.trim() === config.settings.capture_shortcut}>
            {t('common.actions.save')}
          </Button>
        </form>
      </SettingRow>
      )}
      {human && (
        <SettingRow title={t('settings.general.displayName')} hint={t('settings.general.profile')}>
          <InlineName
            value={human.display_name}
            label={t('settings.general.displayName')}
            maxLength={80}
            className="w-64 border-border"
            onSave={(name) => void rename.run(human.id, name)}
          />
        </SettingRow>
      )}
    </SettingsSection>
  );
}
