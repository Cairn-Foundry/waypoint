// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The quick capture shortcut and the name of the local person.

import type { Configuration } from '@waypoint/client';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { ShortcutRecorder } from '@/components/ShortcutRecorder';
import { DEFAULT_CAPTURE_SHORTCUT } from '@/lib/keyboard';
import { useAction, useCurrentActor } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';
import { isDesktop, shell } from '@/lib/shell';

import { InlineName, SettingRow, SettingsSection } from './parts';

export function GeneralSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const { data: human } = useCurrentActor();
  const { canUseLocalWorkspace, isConfigReadOnly } = useCapabilities();
  const save = useAction((client, patch: { capture_shortcut?: string }) => client.updateSettings(patch));
  const rename = useAction((client, id: string, name: string) => client.renameActor(id, name));

  const saveShortcut = async (accelerator: string) => {
    // The shell registers the shortcut first: a refused one is never written to the settings, and its
    // reason shows under the field.
    if (isDesktop()) await shell.setCaptureShortcut(accelerator);
    if (await save.run({ capture_shortcut: accelerator })) toast.success(t('settings.general.captureSaved'));
  };

  return (
    <SettingsSection id="general" title={t('settings.sections.general')}>
      {canUseLocalWorkspace && (
      <SettingRow title={t('settings.general.capture')} hint={t('settings.general.captureHint')}>
        <ShortcutRecorder
          label={t('settings.general.capture')}
          value={config.settings.capture_shortcut}
          defaultValue={DEFAULT_CAPTURE_SHORTCUT}
          onChange={saveShortcut}
        />
      </SettingRow>
      )}
      {human && (
        <SettingRow title={t('settings.general.displayName')} hint={t('settings.general.profile')}>
          {/* Renaming a person is an admin action on a server: a member reads their name here. */}
          {isConfigReadOnly ? (
            <span className="text-[13px]">{human.display_name}</span>
          ) : (
            <InlineName
              value={human.display_name}
              label={t('settings.general.displayName')}
              maxLength={80}
              isBare={false}
              className="h-8 w-64"
              onSave={(name) => rename.run(human.id, name)}
            />
          )}
        </SettingRow>
      )}
    </SettingsSection>
  );
}
