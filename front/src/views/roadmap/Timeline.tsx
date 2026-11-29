// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The milestone timeline: one lane per project, a bar per dated milestone, the today line. Bars move
// and resize with the pointer or the arrow keys; an unplanned milestone dropped on it gets dates.

import { Link } from '@tanstack/react-router';
import type { Milestone, MilestonePatch, Project } from '@waypoint/client';
import { cn } from 'cn';
import { Crosshair } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ProjectSquare } from '@/components/bits';
import { formatDay } from '@/lib/dates';
import {
  DROP_LENGTH,
  PX_PER_DAY,
  STEP_DAYS,
  addDays,
  dragDays,
  dragSpan,
  isoWeek,
  packRows,
  place,
  spanOf,
  ticks,
  type Window,
  type Zoom,
} from '@/views/roadmap/scale';

export const LABEL_WIDTH = 168;
/** A lane holds one row of 32 px bars per overlap level, 16 px above and below, 8 px between rows. */
const LANE_PADDING = 16;
const ROW_STEP = 40;
const laneHeight = (rows: number) => LANE_PADDING * 2 + rows * ROW_STEP - 8;
export const MILESTONE_MIME = 'application/x-waypoint-milestone';

type DragMode = 'move' | 'start' | 'end';

type Span = { start: string; end: string };

/** Arrow keys send once the person pauses: holding a key makes one write, not one per repeat. */
const NUDGE_DELAY = 400;

/**
 * The span the arrow keys gave a milestone, shown and built on until the stored dates catch up:
 * `sentFrom` is the milestone as it was when the write left, `null` while the keys still move it.
 */
interface Nudge {
  span: Span;
  sentFrom: Milestone | null;
}

interface Drag {
  id: string;
  mode: DragMode;
  originX: number;
  span: { start: string; end: string };
  days: number;
}

export function Timeline({
  projects,
  milestones,
  zoom,
  range,
  today,
  onChange,
  onOpen,
}: {
  projects: Project[];
  milestones: Milestone[];
  zoom: Zoom;
  range: Window;
  today: string;
  onChange: (id: string, patch: MilestonePatch) => Promise<unknown>;
  onOpen: (id: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const px = PX_PER_DAY[zoom];
  const width = range.days * px;
  const scroller = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const [dropLane, setDropLane] = useState<string | null>(null);
  const moved = useRef(false);
  const [nudges, setNudges] = useState<Record<string, Nudge>>({});
  const nudgeTimers = useRef(new Map<string, number>());
  const [scrollLeft, setScrollLeft] = useState(0);

  const columns = useMemo(() => ticks(zoom, range), [zoom, range]);
  const byProject = useMemo(() => {
    const map = new Map<string, Milestone[]>();
    for (const milestone of milestones) {
      if (!spanOf(milestone.start_date, milestone.target_date)) continue;
      const list = map.get(milestone.project_id) ?? [];
      list.push(milestone);
      map.set(milestone.project_id, list);
    }
    return map;
  }, [milestones]);

  // Rows come from the stored dates, not the drag preview, so a bar never jumps rows while it moves.
  const lanes = useMemo(() => {
    const map = new Map<string, { rows: Map<string, number>; count: number }>();
    for (const [projectId, list] of byProject) {
      const spans = list.map((m) => spanOf(m.start_date, m.target_date) ?? { start: '', end: '' });
      const packed = packRows(spans);
      map.set(projectId, { rows: new Map(list.map((m, index) => [m.id, packed.rows[index] ?? 0])), count: packed.count });
    }
    return map;
  }, [byProject]);
  const heightOf = (projectId: string) => laneHeight(lanes.get(projectId)?.count ?? 1);
  const totalHeight = projects.reduce((sum, project) => sum + heightOf(project.id), 0);

  const todayOffset = place(range, today, today).offset;

  const scrollToToday = (behavior: ScrollBehavior = 'auto') => {
    scroller.current?.scrollTo({ left: Math.max(0, todayOffset * px - 160), behavior });
  };

  // Opens on today, a little after the left edge.
  useEffect(() => {
    if (scroller.current) scroller.current.scrollLeft = Math.max(0, todayOffset * px - 160);
  }, [todayOffset, px]);

  useEffect(() => {
    if (!drag) return;
    const onMove = (event: PointerEvent) => {
      const days = dragDays(event.clientX - drag.originX, zoom);
      if (Math.abs(event.clientX - drag.originX) > 3) moved.current = true;
      if (days !== drag.days) setDrag({ ...drag, days });
    };
    const onUp = () => {
      if (drag.days !== 0) {
        const next = dragSpan(drag.span, drag.mode, drag.days);
        void onChange(drag.id, { start_date: next.start, target_date: next.end });
      }
      setDrag(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
  }, [drag, zoom, onChange]);

  // A sent nudge gives way once the read of the milestones changed it: to the dates sent, or to
  // whatever the core kept.
  useEffect(() => {
    setNudges((current) => {
      const kept = Object.entries(current).filter(([id, nudge]) => {
        if (!nudge.sentFrom) return true;
        const stored = milestones.find((m) => m.id === id);
        return stored === nudge.sentFrom;
      });
      return kept.length === Object.keys(current).length ? current : Object.fromEntries(kept);
    });
  }, [milestones]);

  useEffect(() => {
    const timers = nudgeTimers.current;
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, []);

  const startDrag = (event: React.PointerEvent, milestone: Milestone, mode: DragMode) => {
    const span = spanOf(milestone.start_date, milestone.target_date);
    if (!span || event.button !== 0) return;
    event.stopPropagation();
    moved.current = false;
    setDrag({ id: milestone.id, mode, originX: event.clientX, span, days: 0 });
  };

  const dropNudge = (id: string) =>
    setNudges((current) => Object.fromEntries(Object.entries(current).filter(([key]) => key !== id)));

  const onKey = (event: React.KeyboardEvent, milestone: Milestone) => {
    // Built on the span not yet stored: two quick presses move two steps.
    const span = nudges[milestone.id]?.span ?? spanOf(milestone.start_date, milestone.target_date);
    if (!span || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight')) return;
    event.preventDefault();
    const step = STEP_DAYS[zoom] * (event.key === 'ArrowRight' ? 1 : -1);
    const next = dragSpan(span, event.shiftKey ? 'end' : event.altKey ? 'start' : 'move', step);
    setNudges((current) => ({ ...current, [milestone.id]: { span: next, sentFrom: null } }));
    const timers = nudgeTimers.current;
    window.clearTimeout(timers.get(milestone.id));
    timers.set(
      milestone.id,
      window.setTimeout(() => {
        timers.delete(milestone.id);
        setNudges((current) => ({ ...current, [milestone.id]: { span: next, sentFrom: milestone } }));
        void onChange(milestone.id, { start_date: next.start, target_date: next.end }).then((result) => {
          if (result === undefined) dropNudge(milestone.id);
        });
      }, NUDGE_DELAY),
    );
  };

  const dateAt = (clientX: number) => {
    const box = scroller.current?.getBoundingClientRect();
    const scroll = scroller.current?.scrollLeft ?? 0;
    const x = clientX - (box?.left ?? 0) + scroll - LABEL_WIDTH;
    return addDays(range.start, Math.max(0, Math.floor(x / px)));
  };

  const columnLabel = (date: string) => {
    if (zoom === 'week') return `${t('roadmap.weekShort', { n: isoWeek(date) })} - ${formatDay(date, i18n.language, { day: 'numeric', month: 'short' })}`;
    if (zoom === 'month') {
      return formatDay(date, i18n.language, date.endsWith('-01-01') ? { month: 'long', year: 'numeric' } : { month: 'long' });
    }
    return t('roadmap.quarterShort', { n: Math.floor((Number(date.slice(5, 7)) - 1) / 3) + 1, year: date.slice(0, 4) });
  };

  return (
    <section aria-label={t('roadmap.timeline')} className="min-w-0 flex-[999_1_640px] overflow-hidden rounded-xl border bg-card">
      <div ref={scroller} className="scrollbar-visible overflow-x-auto" onScroll={(event) => setScrollLeft(event.currentTarget.scrollLeft)}>
        <div className="relative" style={{ width: LABEL_WIDTH + width }}>
          <div className="sticky top-0 z-10 flex border-b bg-card">
            <div className="sticky left-0 z-20 flex shrink-0 items-center gap-2 bg-card px-4 py-1.5 text-xs text-muted-foreground" style={{ width: LABEL_WIDTH }}>
              <span className="flex-1">{t('roadmap.project')}</span>
              <button
                type="button"
                onClick={() => scrollToToday('smooth')}
                aria-label={t('roadmap.backToToday')}
                title={t('roadmap.backToToday')}
                className="grid size-6 place-items-center rounded-md hover:bg-muted"
              >
                <Crosshair size={14} aria-hidden="true" />
              </button>
            </div>
            {columns.map((column) => (
              <div
                key={column.date}
                className="shrink-0 truncate border-l border-line px-3 py-2.5 text-xs font-medium text-subtle first-letter:uppercase"
                style={{ width: column.days * px }}
              >
                {columnLabel(column.date)}
              </div>
            ))}
          </div>

          <div className="relative">
            <svg aria-hidden="true" className="pointer-events-none absolute top-0" style={{ left: LABEL_WIDTH }} width={width} height={totalHeight}>
              {columns.map((column) => {
                const x = place(range, column.date, column.date).offset * px;
                return <line key={column.date} x1={x} x2={x} y1={0} y2="100%" stroke="var(--line)" strokeWidth={1} />;
              })}
            </svg>

            {projects.map((project) => (
              <div
                key={project.id}
                className={cn('flex border-b border-line', dropLane === project.id && 'bg-ready-soft/60')}
                style={{ height: heightOf(project.id) }}
                onDragOver={(event) => {
                  if (!event.dataTransfer.types.includes(MILESTONE_MIME)) return;
                  event.preventDefault();
                  event.dataTransfer.dropEffect = 'move';
                  setDropLane(project.id);
                }}
                onDragLeave={() => setDropLane((lane) => (lane === project.id ? null : lane))}
                onDrop={(event) => {
                  const id = event.dataTransfer.getData(MILESTONE_MIME);
                  setDropLane(null);
                  if (!id) return;
                  event.preventDefault();
                  const start = dateAt(event.clientX);
                  void onChange(id, { start_date: start, target_date: addDays(start, DROP_LENGTH[zoom] - 1) });
                }}
              >
                <Link
                  to="/projects/$key/$tab"
                  params={{ key: project.key, tab: 'lots' }}
                  className="sticky left-0 z-10 flex shrink-0 items-center gap-2 bg-card px-4 text-[13px] font-medium hover:underline"
                  style={{ width: LABEL_WIDTH }}
                >
                  <ProjectSquare color={project.color} />
                  <span className="truncate">{project.name}</span>
                </Link>
                <div className="relative flex-1">
                  {(byProject.get(project.id) ?? []).map((milestone) => {
                    const base = spanOf(milestone.start_date, milestone.target_date);
                    if (!base) return null;
                    const span = drag?.id === milestone.id ? dragSpan(drag.span, drag.mode, drag.days) : (nudges[milestone.id]?.span ?? base);
                    const { offset, length } = place(range, span.start, span.end);
                    const { done, total } = milestone.progress;
                    // The name follows the scroll: a bar that starts off the left edge keeps it readable.
                    const barWidth = Math.max(length * px, 18);
                    const hidden = Math.min(Math.max(0, scrollLeft - offset * px), Math.max(0, barWidth - 80));
                    const percent = total === 0 ? 0 : Math.round((done / total) * 100);
                    const label = t('roadmap.barLabel', {
                      name: milestone.name,
                      project: project.name,
                      start: formatDay(span.start, i18n.language, { day: 'numeric', month: 'long' }),
                      end: formatDay(span.end, i18n.language, { day: 'numeric', month: 'long' }),
                      done,
                      total,
                    });
                    return (
                      <button
                        key={milestone.id}
                        type="button"
                        aria-label={label}
                        aria-description={t('roadmap.barHelp')}
                        title={milestone.name}
                        onPointerDown={(event) => startDrag(event, milestone, 'move')}
                        onClick={() => {
                          if (!moved.current) onOpen(milestone.id);
                          moved.current = false;
                        }}
                        onKeyDown={(event) => onKey(event, milestone)}
                        className={cn(
                          'group absolute flex h-8 cursor-grab touch-none items-center gap-1.5 overflow-hidden rounded-lg border bg-card px-2.5 text-left select-none active:cursor-grabbing',
                          milestone.is_late ? 'border-late' : 'border-border',
                          milestone.state === 'done' && 'bg-background',
                          drag?.id === milestone.id && 'z-10 shadow-md',
                        )}
                        style={{ left: offset * px, width: barWidth, paddingLeft: 10 + hidden, top: LANE_PADDING + (lanes.get(project.id)?.rows.get(milestone.id) ?? 0) * ROW_STEP }}
                      >
                        <span className="truncate text-xs font-medium">{milestone.name}</span>
                        <span className={cn('text-[11px] whitespace-nowrap', milestone.is_late ? 'text-late-text' : 'text-muted-foreground')}>
                          {milestone.is_late ? t('roadmap.late') : milestone.state === 'done' ? t('roadmap.done') : `${percent} %`}
                        </span>
                        <span aria-hidden="true" className="absolute bottom-0 left-0 h-[3px]" style={{ width: `${percent}%`, background: project.color }} />
                        <span
                          aria-hidden="true"
                          onPointerDown={(event) => startDrag(event, milestone, 'start')}
                          className="absolute inset-y-0 left-0 w-2 cursor-ew-resize after:absolute after:top-[9px] after:left-[2px] after:h-3 after:w-[3px] after:rounded-sm after:bg-border group-hover:after:bg-faint"
                        />
                        <span
                          aria-hidden="true"
                          onPointerDown={(event) => startDrag(event, milestone, 'end')}
                          className="absolute inset-y-0 right-0 w-2 cursor-ew-resize after:absolute after:top-[9px] after:right-[2px] after:h-3 after:w-[3px] after:rounded-sm after:bg-border group-hover:after:bg-faint"
                        />
                      </button>
                    );
                  })}
                </div>
              </div>
            ))}

            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-y-0 border-l-2 border-today"
              style={{ left: LABEL_WIDTH + todayOffset * px + px / 2 }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute top-0.5 z-10 -translate-x-1/2 rounded bg-today px-1.5 text-[10px] leading-4 font-semibold text-white"
              style={{ left: LABEL_WIDTH + todayOffset * px + px / 2 + 1 }}
            >
              {t('roadmap.todayChip')}
            </span>
          </div>
        </div>
      </div>
    </section>
  );
}
