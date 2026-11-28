// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The trajectory of every project on one screen: its activity of the last 14 days, its milestones on
// a three-month axis with the today line, and its next ready ticket.

import { Link } from '@tanstack/react-router';
import type { Milestone, OverviewProject } from '@waypoint/client';
import { cn } from 'cn';
import { memo, useMemo } from 'react';
import { useTranslation } from 'react-i18next';

import { PriorityBars, ProjectSquare } from '@/components/bits';
import { useOpenTicket } from '@/lib/ui';
import { formatDay } from '@/views/home/dates';
import { heatLevel, lotBars, percentOf, trajectoryAxis, type Axis } from '@/views/home/timeline';

/** A bar is 32 px high; stacked rows keep a 6 px gap. */
const BAR_TOP = 18;
const BAR_GAP = 6;
const BAR_STEP = 32 + BAR_GAP;

const HEAT_OPACITY = [1, 0.35, 0.65, 1];

function Heat({ counts, color }: { counts: number[]; color: string }) {
  const { t } = useTranslation();
  const max = Math.max(0, ...counts);
  const activeDays = counts.filter((count) => count > 0).length;
  const label = activeDays === 0 ? t('home.heatNone') : t('home.heat', { count: activeDays });
  return (
    <span role="img" aria-label={label} title={label} className="flex gap-[2px]">
      {counts.map((count, index) => {
        const level = heatLevel(count, max);
        return (
          <span
            key={index}
            className={cn('size-[9px] rounded-[2px]', level === 0 ? 'bg-border' : 'ring-1 ring-foreground/15 ring-inset')}
            style={level === 0 ? undefined : { background: color, opacity: HEAT_OPACITY[level] }}
          />
        );
      })}
    </span>
  );
}

const Row = memo(function Row({
  item,
  milestones,
  axis,
  today,
}: {
  item: OverviewProject;
  milestones: Milestone[];
  axis: Axis;
  today: number;
}) {
  const { t } = useTranslation();
  const { open } = useOpenTicket();
  const { project, next_ready: next } = item;
  const { bars, rows } = useMemo(() => lotBars(axis, milestones), [axis, milestones]);

  // Wide windows show the next step as a column; narrow ones as a line under the row.
  const nextStep = next ? (
    <button
      type="button"
      onClick={() => open(next.key)}
      className="flex w-full flex-col justify-center gap-1 px-4 py-3 text-left hover:bg-muted/50"
    >
      <span className="flex w-full items-center gap-1.5">
        <span className="font-mono text-[11px] text-muted-foreground">{next.key}</span>
        <span className="ml-auto">
          <PriorityBars priority={next.priority} />
        </span>
      </span>
      <span className="line-clamp-2 text-[12.5px] leading-snug">{next.title}</span>
    </button>
  ) : (
    <Link
      to="/projects/$key/$tab"
      params={{ key: project.key, tab: 'board' }}
      className="flex w-full items-center px-4 py-3 text-[12.5px] text-muted-foreground hover:bg-muted/50"
    >
      {project.counts.draft > 0 ? t('home.noReady', { count: project.counts.draft }) : t('home.noReadyNothing')}
    </Link>
  );

  return (
    <div className="border-b border-line">
      <div className="flex min-h-[68px] items-stretch">
        <Link
          to="/projects/$key/$tab"
          params={{ key: project.key, tab: 'board' }}
          className="flex w-[210px] shrink-0 flex-col justify-center gap-[7px] px-[18px] py-3 hover:bg-muted/50"
        >
          <span className="flex items-center gap-2 text-[13px] font-semibold">
            <ProjectSquare color={project.color} />
            <span className="truncate">{project.name}</span>
          </span>
          <Heat counts={item.heat} color={project.color} />
        </Link>
        <div className="relative flex-1" style={{ minHeight: BAR_TOP * 2 + rows * BAR_STEP - BAR_GAP }}>
          {bars.map(({ milestone, left, width, percent, row }) => (
            <Link
              key={milestone.id}
              to="/roadmap"
              title={milestone.name}
              className={cn(
                'absolute flex h-8 items-center gap-1.5 overflow-hidden rounded-lg border px-2',
                milestone.is_late ? 'border-late' : 'border-border',
                milestone.state === 'done' ? 'bg-background' : 'bg-card',
              )}
              style={{ left: `${left}%`, width: `${width}%`, top: BAR_TOP + row * BAR_STEP }}
            >
              <span className="truncate text-xs font-medium">{milestone.name}</span>
              <span className={cn('text-[11px] whitespace-nowrap', milestone.is_late ? 'text-late-text' : 'text-muted-foreground')}>
                {milestone.is_late ? t('home.late') : milestone.state === 'done' ? t('home.done') : `${percent} %`}
              </span>
              <span
                aria-hidden="true"
                className="absolute bottom-0 left-0 h-[3px]"
                style={{ width: `${percent}%`, background: project.color }}
              />
            </Link>
          ))}
          {bars.length === 0 && (
            <span className="absolute top-6 left-3 text-xs text-faint">{t('home.noDatedMilestone')}</span>
          )}
          <span aria-hidden="true" className="absolute inset-y-0 border-l-2 border-today" style={{ left: `${today}%` }} />
        </div>
        <div className="flex w-[250px] shrink-0 border-l border-line max-[1100px]:hidden">{nextStep}</div>
      </div>
      <div className="hidden border-t border-line max-[1100px]:flex">{nextStep}</div>
    </div>
  );
});

export function Trajectory({
  projects,
  milestones,
  todayIso,
}: {
  projects: OverviewProject[];
  milestones: Milestone[];
  todayIso: string;
}) {
  const { t, i18n } = useTranslation();
  const axis = useMemo(() => trajectoryAxis(todayIso), [todayIso]);
  const byProject = useMemo(() => {
    const map = new Map<string, Milestone[]>();
    for (const milestone of milestones) {
      const list = map.get(milestone.project_id) ?? [];
      list.push(milestone);
      map.set(milestone.project_id, list);
    }
    return map;
  }, [milestones]);
  const today = percentOf(axis, todayIso) + 50 / axis.days;
  const empty: Milestone[] = useMemo(() => [], []);

  return (
    <section aria-labelledby="trajectory-title" className="overflow-x-auto rounded-[14px] border bg-card">
      <div className="min-w-[900px] max-[1100px]:min-w-[560px]">
        <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 border-b border-line px-[18px] py-3.5">
          <h2 id="trajectory-title" className="m-0 text-sm font-semibold">
            {t('home.trajectory')}
          </h2>
          <span className="text-xs text-muted-foreground">{t('home.trajectoryHint')}</span>
          <Link to="/roadmap" className="ml-auto text-xs font-medium text-ready-text hover:underline">
            {t('home.openRoadmap')}
          </Link>
        </div>
        <div className="flex border-b border-line text-[11px] text-muted-foreground">
          <div className="w-[210px] shrink-0 px-[18px] py-2">{t('home.projectColumn')}</div>
          <div className="flex flex-1">
            {axis.months.map((month) => (
              <div key={month.date} className="border-l border-line px-2.5 py-2 font-medium text-subtle" style={{ flex: `${month.days} 1 0` }}>
                {formatDay(month.date, i18n.language, { month: 'long', year: month.date.endsWith('-01-01') ? 'numeric' : undefined })}
              </div>
            ))}
          </div>
          <div className="w-[250px] shrink-0 border-l border-line px-4 py-2 max-[1100px]:hidden">{t('home.nextStep')}</div>
        </div>
        {projects.map((item) => (
          <Row key={item.project.id} item={item} milestones={byProject.get(item.project.id) ?? empty} axis={axis} today={today} />
        ))}
        <div className="flex flex-wrap gap-4 px-[18px] py-2.5 text-[11px] text-muted-foreground">
          <span className="flex items-center gap-1.5">
            <span aria-hidden="true" className="h-3 w-0.5 bg-today" />
            {t('home.legendToday')}
          </span>
          <span className="flex items-center gap-1.5">
            <span aria-hidden="true" className="h-[3px] w-4 bg-subtle" />
            {t('home.legendProgress')}
          </span>
          <span className="flex items-center gap-1.5">
            <span aria-hidden="true" className="h-[9px] w-3 rounded-[3px] border border-late" />
            {t('home.legendLate')}
          </span>
          <span className="flex items-center gap-1.5">
            <span aria-hidden="true" className="size-[9px] rounded-[2px] bg-border" />
            {t('home.legendIdle')}
          </span>
        </div>
      </div>
    </section>
  );
}
