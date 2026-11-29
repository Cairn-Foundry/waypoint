// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The thresholds after which a ticket or a project shows among the points of attention.

import type { Configuration } from '@waypoint/client';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Input } from '@/components/ui/input';
import { useAction } from '@/lib/queries';

import { SettingsSection } from './parts';

/** A number of days, saved when the field loses the focus; a refused one comes back to the stored value. */
function DaysInput({ id, value, onSave }: { id: string; value: number; onSave: (days: number) => Promise<unknown> }) {
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);
  const commit = () => {
    const days = Number.parseInt(draft, 10);
    if (Number.isFinite(days) && days !== value) {
      void onSave(days).then((result) => {
        if (result === undefined) setDraft(String(value));
      });
    } else setDraft(String(value));
  };
  return (
    <Input
      id={id}
      type="number"
      min={1}
      max={365}
      value={draft}
      className="h-8 w-20"
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
    />
  );
}

export function SignalsSection({ config }: { config: Configuration }) {
  const { t } = useTranslation();
  const save = useAction((client, patch: { stale_ticket_days?: number; stale_project_days?: number }) => client.updateSettings(patch));
  return (
    <SettingsSection id="signals" title={t('settings.sections.signals')} hint={t('settings.signals.hint')}>
      <div className="flex flex-col gap-3 text-[13px]">
        <label htmlFor="stale-ticket" className="flex flex-wrap items-center gap-2">
          <span>{t('settings.signals.ticket')}</span>
          <DaysInput id="stale-ticket" value={config.settings.stale_ticket_days} onSave={(days) => save.run({ stale_ticket_days: days })} />
          <span className="text-muted-foreground">{t('settings.signals.days')}</span>
        </label>
        <label htmlFor="stale-project" className="flex flex-wrap items-center gap-2">
          <span>{t('settings.signals.project')}</span>
          <DaysInput id="stale-project" value={config.settings.stale_project_days} onSave={(days) => save.run({ stale_project_days: days })} />
          <span className="text-muted-foreground">{t('settings.signals.days')}</span>
        </label>
      </div>
    </SettingsSection>
  );
}
