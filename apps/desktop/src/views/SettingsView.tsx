// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The global settings: one configuration for every project, one section at a time.

import { Link, useParams } from '@tanstack/react-router';
import { cn } from 'cn';
import { useTranslation } from 'react-i18next';

import { useConfiguration } from '@/lib/queries';
import { useSession } from '@/lib/session';
import { DataSection } from '@/views/settings/DataSection';
import { DorSection } from '@/views/settings/DorSection';
import { FieldsSection } from '@/views/settings/FieldsSection';
import { GeneralSection } from '@/views/settings/GeneralSection';
import { IntegrationsSection } from '@/views/settings/IntegrationsSection';
import { SETTINGS_SECTIONS, type SettingsSectionId } from '@/views/settings/sections';
import { LabelsSection } from '@/views/settings/LabelsSection';
import { SignalsSection } from '@/views/settings/SignalsSection';
import { StatusesSection } from '@/views/settings/StatusesSection';
import { TypesSection } from '@/views/settings/TypesSection';

function isSection(value: string): value is SettingsSectionId {
  return (SETTINGS_SECTIONS as readonly string[]).includes(value);
}

export function SettingsView() {
  const { t } = useTranslation();
  const session = useSession();
  const { section: raw } = useParams({ strict: false }) as { section?: string };
  const section: SettingsSectionId = raw && isSection(raw) ? raw : 'statuses';
  const { data: config } = useConfiguration();

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-6 px-8 pt-7 pb-12">
      <header className="flex flex-col gap-1">
        <h1 className="m-0 text-[22px] font-semibold tracking-tight">{t('settings.title')}</h1>
        <p className="m-0 text-[13px] text-muted-foreground">{t('settings.subtitle')}</p>
        {session.mode === 'web' && !session.isAdmin && (
          <p role="note" className="m-0 mt-2 rounded-lg border bg-warn-soft px-3 py-2 text-[13px] text-warn-text">
            {t('settings.adminOnly')}
          </p>
        )}
      </header>
      <div className="flex flex-wrap items-start gap-8">
        <nav aria-label={t('settings.navLabel')} className="sticky top-4 flex w-48 shrink-0 flex-col gap-0.5">
          {SETTINGS_SECTIONS.map((id) => (
            <Link
              key={id}
              to="/settings/$section"
              params={{ section: id }}
              aria-current={id === section ? 'page' : undefined}
              className={cn(
                'rounded-lg px-3 py-1.5 text-[13px] text-subtle hover:bg-muted hover:text-foreground',
                id === section && 'bg-card font-medium text-foreground shadow-[0_0_0_1px_var(--border)]',
              )}
            >
              {t(`settings.sections.${id}`)}
            </Link>
          ))}
        </nav>
        <div className="flex min-w-0 flex-1 flex-col gap-5">
          {!config ? (
            <p className="text-[13px] text-muted-foreground">{t('common.loading')}</p>
          ) : (
            <>
              {section === 'statuses' && <StatusesSection config={config} />}
              {section === 'types' && <TypesSection config={config} />}
              {section === 'fields' && <FieldsSection config={config} />}
              {section === 'labels' && <LabelsSection config={config} />}
              {section === 'dor' && <DorSection config={config} />}
              {section === 'signals' && <SignalsSection config={config} />}
              {section === 'integrations' && <IntegrationsSection />}
              {section === 'data' && <DataSection />}
              {section === 'general' && <GeneralSection config={config} />}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
