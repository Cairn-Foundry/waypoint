// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The Definition of Ready: two rules always apply, the others are switched globally.

import type { Configuration, DorRule, DorSettings } from '@waypoint/client';
import { useTranslation } from 'react-i18next';

import { Switch } from '@/components/ui/switch';
import { useAction } from '@/lib/queries';

import { SettingsSection } from './parts';

const RULES: DorRule[] = ['project', 'description', 'acceptance_criterion', 'repository', 'milestone', 'required_fields'];
const OPTIONAL: Partial<Record<DorRule, keyof DorSettings>> = {
  description: 'description',
  acceptance_criterion: 'acceptance_criterion',
  repository: 'repository',
  milestone: 'milestone',
};

export function DorSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const save = useAction((client, dor: DorSettings) => client.updateSettings({ dor }));
  const dor = config.settings.dor;

  return (
    <SettingsSection id="dor" title={t('settings.sections.dor')} hint={t('settings.dor.hint')}>
      <ul className="m-0 flex list-none flex-col divide-y rounded-[10px] border p-0">
        {RULES.map((rule) => {
          const setting = OPTIONAL[rule];
          const name = t(`common.dorRules.${rule}`);
          return (
            <li key={rule} className="flex items-center gap-3 px-3 py-2.5">
              <span className="flex flex-1 flex-col gap-0.5">
                <span className="text-[13px] font-medium">{name}</span>
                <span className="text-xs text-muted-foreground">{t(`settings.dor.descriptions.${rule}`)}</span>
              </span>
              {setting ? (
                <Switch
                  checked={dor[setting]}
                  aria-label={name}
                  onCheckedChange={(checked) => void save.run({ ...dor, [setting]: checked })}
                />
              ) : (
                <span className="rounded-full bg-muted px-2 py-px text-[11px] text-subtle">{t('settings.dor.alwaysOn')}</span>
              )}
            </li>
          );
        })}
      </ul>
    </SettingsSection>
  );
}
