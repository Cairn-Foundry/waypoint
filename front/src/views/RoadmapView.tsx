// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The roadmap: the milestones of every project on one timeline, plus those still without dates.

import type { MilestonePatch } from '@waypoint/client';
import { cn } from 'cn';
import { useCallback, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { EmptyState } from '@/components/EmptyState';
import { KeyHints } from '@/components/KeyHints';
import { useFormatShortcut } from '@/lib/keyboard';
import { useAction, useMilestones, useProjects } from '@/lib/queries';
import { formatDay } from '@/lib/dates';
import { MilestoneDialog } from '@/views/roadmap/MilestoneDialog';
import { MILESTONE_MIME, Timeline } from '@/views/roadmap/Timeline';
import { addDays, spanOf, todayIso, windowFor, type Zoom } from '@/views/roadmap/scale';

const ZOOMS: { value: Zoom; label: string }[] = [
  { value: 'week', label: 'roadmap.zoomWeek' },
  { value: 'month', label: 'roadmap.zoomMonth' },
  { value: 'quarter', label: 'roadmap.zoomQuarter' },
];

export function RoadmapView() {
  const { t, i18n } = useTranslation();
  const formatKeys = useFormatShortcut();
  const { data: milestones = [], isPending } = useMilestones();
  const { data: projects = [] } = useProjects();
  const [zoom, setZoom] = useState<Zoom>('month');
  const [openId, setOpenId] = useState<string | null>(null);
  const today = todayIso();

  const live = useMemo(() => milestones.filter((m) => m.state !== 'cancelled'), [milestones]);
  const dated = useMemo(() => live.filter((m) => spanOf(m.start_date, m.target_date)), [live]);
  const unplanned = useMemo(() => live.filter((m) => !spanOf(m.start_date, m.target_date)), [live]);
  const range = useMemo(
    () => windowFor(zoom, today, dated.flatMap((m) => [m.start_date, m.target_date]).filter((d): d is string => !!d)),
    [zoom, today, dated],
  );

  const update = useAction((client, id: string, patch: MilestonePatch) => client.updateMilestone(id, patch));
  const onChange = useCallback((id: string, patch: MilestonePatch) => void update.run(id, patch), [update]);

  const opened = milestones.find((m) => m.id === openId) ?? null;
  const last = addDays(range.end, -1);

  return (
    <div className="flex flex-col gap-5 px-8 pt-7 pb-9">
      <header className="flex flex-wrap items-end gap-4">
        <div className="min-w-60 flex-1">
          <h1 className="m-0 text-[22px] font-semibold tracking-tight">{t('roadmap.title')}</h1>
          <p className="mt-1 mb-0 text-[13px] text-muted-foreground">
            {t('roadmap.subtitle', {
              from: formatDay(range.start, i18n.language, { month: 'long', year: 'numeric' }),
              to: formatDay(last, i18n.language, { month: 'long', year: 'numeric' }),
            })}
          </p>
        </div>
        <div role="group" aria-label={t('roadmap.zoom')} className="flex gap-0.5 rounded-[9px] bg-muted p-[3px]">
          {ZOOMS.map((option) => (
            <button
              key={option.value}
              type="button"
              aria-pressed={zoom === option.value}
              onClick={() => setZoom(option.value)}
              className={cn(
                'h-7 rounded-[7px] px-3 text-xs',
                zoom === option.value ? 'bg-card font-medium shadow-sm' : 'text-muted-foreground hover:text-foreground',
              )}
            >
              {t(option.label)}
            </button>
          ))}
        </div>
      </header>

      {!isPending && live.length === 0 ? (
        <EmptyState title={t('roadmap.emptyTitle')}>{t('roadmap.emptyBody')}</EmptyState>
      ) : (
        <div className="flex flex-wrap items-start gap-5">
          <div className="flex min-w-0 flex-[999_1_640px] flex-col gap-3">
            <Timeline projects={projects} milestones={dated} zoom={zoom} range={range} today={today} onChange={onChange} onOpen={setOpenId} />
            {dated.length === 0 && (
              <p className="m-0 text-center text-[13px] text-muted-foreground">
                <span className="font-medium text-foreground">{t('roadmap.noPlannedTitle')}</span> - {t('roadmap.noPlannedBody')}
              </p>
            )}
          </div>
          <aside aria-labelledby="unplanned-title" className="flex max-w-[260px] flex-[1_1_220px] flex-col gap-2.5 rounded-xl border bg-card px-4 py-3.5">
            <h2 id="unplanned-title" className="m-0 text-[13px] font-semibold">
              {t('roadmap.unplanned')}
            </h2>
            <p className="m-0 text-xs text-muted-foreground">{t('roadmap.unplannedHint')}</p>
            {unplanned.length === 0 && <p className="m-0 text-xs text-faint">{t('roadmap.unplannedEmpty')}</p>}
            {unplanned.map((milestone) => {
              const project = projects.find((p) => p.id === milestone.project_id);
              return (
                <button
                  key={milestone.id}
                  type="button"
                  draggable
                  onDragStart={(event) => {
                    event.dataTransfer.setData(MILESTONE_MIME, milestone.id);
                    event.dataTransfer.effectAllowed = 'move';
                  }}
                  onClick={() => setOpenId(milestone.id)}
                  className="flex cursor-grab items-center gap-2 rounded-lg border px-2.5 py-2 text-left hover:bg-muted/50 active:cursor-grabbing"
                >
                  {project && <ProjectSquare color={project.color} size={8} />}
                  <span className="min-w-0 flex-1 truncate text-[13px] font-medium">{milestone.name}</span>
                  <span className="font-mono text-[11px] text-muted-foreground">{milestone.project_key}</span>
                </button>
              );
            })}
          </aside>
        </div>
      )}
      {dated.length > 0 && (
        <KeyHints
          label={t('common.keys.hints')}
          hints={[
            { keys: ['\u2190', '\u2192'], label: t('roadmap.keys.move') },
            { keys: [formatKeys('Shift'), '\u2190', '\u2192'], label: t('roadmap.keys.resize') },
            { keys: [formatKeys('Enter')], label: t('roadmap.keys.open') },
          ]}
        />
      )}
      <MilestoneDialog milestone={opened} project={projects.find((p) => p.id === opened?.project_id)} onClose={() => setOpenId(null)} />
    </div>
  );
}
