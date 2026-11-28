// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The overview, home screen of the application: where every project stands and what is ready.

import { Plus, Zap } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ShortcutHint } from '@/components/bits';
import { Button } from '@/components/ui/button';
import { useCaptureShortcut } from '@/lib/keyboard';
import { useOverview } from '@/lib/queries';
import { useUi } from '@/lib/ui';
import { formatDay } from '@/lib/dates';
import { Attention } from '@/views/home/Attention';
import { FirstRun } from '@/views/home/FirstRun';
import { InProgress } from '@/views/home/InProgress';
import { ReadyQueue } from '@/views/home/ReadyQueue';
import { Trajectory } from '@/views/home/Trajectory';
import { CaptureDialog } from '@/views/inbox/CaptureDialog';
import { todayIso } from '@/views/roadmap/scale';

export function HomeView() {
  const { t, i18n } = useTranslation();
  const { data: overview, isPending } = useOverview();
  const { openNewTicket } = useUi();
  const shortcut = useCaptureShortcut();
  const [isCapturing, setCapturing] = useState(false);
  const today = todayIso();

  if (isPending || !overview) {
    return <p className="p-8 text-sm text-muted-foreground">{t('common.loading')}</p>;
  }
  if (overview.projects.length === 0) return <FirstRun />;

  const ready = t('home.summaryReady', { count: overview.ready.length });
  const watch = t('home.summaryWatch', { count: overview.watch.length });

  return (
    <div className="flex flex-col gap-6 px-8 pt-7 pb-10">
      <header className="flex flex-wrap items-end gap-3">
        <div className="min-w-60 flex-1 max-[1100px]:basis-full">
          <p className="m-0 text-xs font-medium text-muted-foreground first-letter:uppercase">
            {formatDay(today, i18n.language, { weekday: 'long', day: 'numeric', month: 'long' })}
          </p>
          <h1 className="mt-0.5 mb-0 text-[22px] font-semibold tracking-tight">{t('home.summaryJoin', { ready, watch })}</h1>
        </div>
        <Button variant="outline" onClick={() => setCapturing(true)}>
          <Zap aria-hidden="true" />
          {t('common.actions.capture')}
          <ShortcutHint keys={shortcut} />
        </Button>
        <Button onClick={() => openNewTicket()}>
          <Plus aria-hidden="true" />
          {t('common.actions.newTicket')}
          <span className="font-mono text-[11px]">C</span>
        </Button>
      </header>

      <Trajectory projects={overview.projects} milestones={overview.milestones} todayIso={today} />

      <div className="flex flex-wrap items-start gap-5">
        <div className="flex min-w-0 flex-[3_1_560px] flex-col gap-6">
          <ReadyQueue ready={overview.ready} projects={overview.projects} />
          <InProgress tickets={overview.in_progress} projects={overview.projects} />
        </div>
        <Attention items={overview.watch} projects={overview.projects} />
      </div>
      <CaptureDialog open={isCapturing} onOpenChange={setCapturing} />
    </div>
  );
}
