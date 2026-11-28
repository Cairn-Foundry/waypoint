// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The Definition of Ready of a ticket as the core evaluated it: every active rule, met or not.

import type { DorReport } from '@waypoint/client';
import { Check, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';

export function DorBox({ report }: { report: DorReport }) {
  const { t } = useTranslation();
  const met = report.checks.filter((check) => check.is_met).length;
  return (
    <section aria-labelledby="dor-heading" className="flex flex-col gap-2 rounded-[10px] border border-ready/25 bg-ready-soft/60 px-3.5 py-3">
      <div className="flex items-baseline gap-2">
        <h3 id="dor-heading" className="m-0 min-w-0 text-xs font-semibold text-ready-text">
          {t('ticket.dor')}
        </h3>
        <span className="ml-auto shrink-0 text-xs font-semibold whitespace-nowrap text-ready-text">
          {met} / {report.checks.length}
        </span>
      </div>
      <span className="flex gap-[3px]" aria-hidden="true">
        {report.checks.map((check) => (
          <span key={check.rule} className={check.is_met ? 'h-1 flex-1 rounded-full bg-ready' : 'h-1 flex-1 rounded-full bg-border'} />
        ))}
      </span>
      <ul className="m-0 flex list-none flex-col gap-1 p-0">
        {report.checks.map((check) => (
          <li key={check.rule} className="flex items-center gap-2 text-xs text-subtle">
            {check.is_met ? (
              <Check size={14} className="text-done" aria-hidden="true" />
            ) : (
              <X size={14} className="text-late" aria-hidden="true" />
            )}
            <span>
              {t(`common.dorRules.${check.rule}`)}
              <span className="sr-only">: {check.is_met ? t('ticket.dorMet') : t('ticket.dorUnmet')}</span>
              {check.missing_fields.length > 0 && (
                <span className="text-muted-foreground"> ({t('ticket.missingFields', { fields: check.missing_fields.join(', ') })})</span>
              )}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}
