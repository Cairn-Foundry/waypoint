// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The Definition of Ready: two rules always apply, the others are switched globally.

import type { Configuration, DorRule, DorSettings } from '@waypoint/client';
import { useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Switch } from '@/components/ui/switch';
import { keys, useAction } from '@/lib/queries';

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
  const queryClient = useQueryClient();
  const save = useAction((client, dor: DorSettings) => client.updateSettings({ dor }));
  // The settings are replaced whole: each switch sends what the screen shows, writes go one after
  // the other, and the screen keeps its own copy until the configuration read back has them all.
  const [shown, setShown] = useState<DorSettings | null>(null);
  const writes = useRef({ queue: Promise.resolve(), pending: 0 });
  const dor = shown ?? config.settings.dor;

  const toggle = (setting: keyof DorSettings, checked: boolean) => {
    const next = { ...dor, [setting]: checked };
    setShown(next);
    const state = writes.current;
    state.pending += 1;
    state.queue = state.queue.then(async () => {
      await save.run(next);
      state.pending -= 1;
      if (state.pending > 0) return;
      await queryClient.invalidateQueries({ queryKey: keys.configuration });
      if (state.pending === 0) setShown(null);
    });
  };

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
                  onCheckedChange={(checked) => toggle(setting, checked)}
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
