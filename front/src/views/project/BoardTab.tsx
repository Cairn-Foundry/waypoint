// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The kanban of a project: one column per status, in category order, done and cancelled folded.
// Dragging a card moves it through the status gate, so the Definition of Ready is checked.

import {
  DndContext,
  type Announcements,
  DragOverlay,
  KeyboardSensor,
  PointerSensor,
  closestCorners,
  useDroppable,
  useSensor,
  useSensors,
  type DragEndEvent,
  type DragStartEvent,
} from '@dnd-kit/core';
import { SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import type { ProjectDetail, Status, TicketSummary } from '@waypoint/client';
import { cn } from 'cn';
import { ChevronRight, Plus } from 'lucide-react';
import { memo, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { StatusDot } from '@/components/bits';
import { EmptyState } from '@/components/EmptyState';
import { useChangeStatus } from '@/components/StatusGate';
import { TicketCard } from '@/components/TicketCard';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { activeStatuses, isClosedCategory } from '@/lib/config';
import { useConfiguration, useTickets } from '@/lib/queries';
import { useOpenTicket, useUi } from '@/lib/ui';

import { TicketCursorHints, useTicketCursor } from './cursor';
import { dropPlacement, laneOf, NO_LANE } from './drop';
import { hasFilters, toTicketFilter, type Filters } from './filters';
import { ProjectToolbar } from './ProjectToolbar';

interface Lane {
  id: string;
  name: string | null;
}

/** What every drop target of the board carries: the cell it belongs to. */
interface DropData {
  statusId: string;
  lane: string;
}

const SortableCard = memo(function SortableCard({
  ticket,
  lane,
  isSelected,
  onOpen,
}: {
  ticket: TicketSummary;
  lane: string;
  isSelected: boolean;
  onOpen: (key: string) => void;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: ticket.key,
    data: { statusId: ticket.status_id, lane } satisfies DropData,
  });
  return (
    <div
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition }}
      className={cn(isDragging && 'opacity-40')}
      {...attributes}
      {...listeners}
      tabIndex={-1}
    >
      <TicketCard ticket={ticket} isSelected={isSelected} onOpen={onOpen} />
    </div>
  );
});

function Column({
  status,
  lane,
  tickets,
  selected,
  onOpen,
  onAdd,
}: {
  status: Status;
  lane: string;
  tickets: TicketSummary[];
  selected: string | null;
  onOpen: (key: string) => void;
  onAdd: (status: Status) => void;
}) {
  const { t } = useTranslation();
  const { setNodeRef, isOver } = useDroppable({ id: `col:${status.id}:${lane}`, data: { statusId: status.id, lane } satisfies DropData });
  return (
    <section
      aria-label={status.name}
      ref={setNodeRef}
      className={cn('flex min-w-0 flex-[1_0_220px] flex-col gap-2 rounded-xl bg-column p-2.5', isOver && 'ring-2 ring-ready/40')}
    >
      <div className="flex items-center gap-2 px-1 pt-0.5 pb-1">
        <StatusDot color={status.color} />
        <h2 className="m-0 text-[13px] font-semibold">{status.name}</h2>
        <span className="text-xs text-muted-foreground">{tickets.length}</span>
        {/* A new ticket cannot start cancelled: cancelling needs a reason. */}
        {status.category !== 'cancelled' && (
          <button
            type="button"
            aria-label={t('project.board.add', { name: status.name })}
            title={t('project.board.add', { name: status.name })}
            onClick={() => onAdd(status)}
            className="ml-auto grid size-6 place-items-center rounded-md text-muted-foreground hover:bg-card"
          >
            <Plus size={14} aria-hidden="true" />
          </button>
        )}
      </div>
      <SortableContext items={tickets.map((ticket) => ticket.key)} strategy={verticalListSortingStrategy}>
        <div className="flex min-h-10 flex-col gap-2">
          {tickets.map((ticket) => (
            <SortableCard key={ticket.key} ticket={ticket} lane={lane} isSelected={selected === ticket.key} onOpen={onOpen} />
          ))}
        </div>
      </SortableContext>
    </section>
  );
}

function FoldedColumn({ status, lane, count, onExpand }: { status: Status; lane: string; count: number; onExpand: () => void }) {
  const { t } = useTranslation();
  const { setNodeRef, isOver } = useDroppable({ id: `col:${status.id}:${lane}:folded`, data: { statusId: status.id, lane } satisfies DropData });
  return (
    <button
      ref={setNodeRef}
      type="button"
      onClick={onExpand}
      aria-label={t('project.board.expandFolded', { name: status.name, count })}
      title={t('project.board.collapsed', { name: status.name, count })}
      className={cn('flex w-10 shrink-0 flex-col items-center gap-2 self-stretch rounded-xl bg-column py-3', isOver && 'ring-2 ring-ready/40')}
    >
      <StatusDot color={status.color} />
      <span className="text-xs text-subtle [writing-mode:vertical-rl]">
        {status.name} - {count}
      </span>
    </button>
  );
}

export function BoardTab({
  detail,
  filters,
  onFilters,
}: {
  detail: ProjectDetail;
  filters: Filters;
  onFilters: (filters: Filters) => void;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const filter = useMemo(() => toTicketFilter(detail.project.key, filters), [detail.project.key, filters]);
  const { data: tickets } = useTickets(filter);
  const { openKey, open } = useOpenTicket();
  const { openNewTicket } = useUi();
  const changeStatus = useChangeStatus();
  const [hasLanes, setLanes] = useState(false);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [dragging, setDragging] = useState<TicketSummary | null>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const statuses = activeStatuses(config);
  const all = useMemo(() => tickets ?? [], [tickets]);
  const lanes: Lane[] = hasLanes
    ? [...detail.milestones.filter((m) => !m.archived_at).map((m) => ({ id: m.id, name: m.name })), { id: NO_LANE, name: null }]
    : [{ id: NO_LANE, name: null }];
  const isFolded = (status: Status) => isClosedCategory(status.category) && !expanded.has(status.id);

  const byCell = useMemo(() => {
    const cells = new Map<string, TicketSummary[]>();
    for (const ticket of all) {
      const cell = `${ticket.status_id}:${laneOf(ticket, hasLanes)}`;
      const list = cells.get(cell);
      if (list) list.push(ticket);
      else cells.set(cell, [ticket]);
    }
    return cells;
  }, [all, hasLanes]);

  // The cursor walks the visible cards column by column, lane by lane.
  const visible: TicketSummary[] = [];
  for (const lane of lanes) {
    for (const status of statuses) {
      if (!isFolded(status)) visible.push(...(byCell.get(`${status.id}:${lane.id}`) ?? []));
    }
  }
  const { cursor, pickerElement } = useTicketCursor(visible);

  // Spoken by screen readers during a drag: ticket keys and column names, never internal ids.
  const columnName = (over: { data: { current?: unknown } } | null) => {
    const statusId = (over?.data.current as { statusId?: string } | undefined)?.statusId;
    return statuses.find((status) => status.id === statusId)?.name ?? null;
  };
  const announcements: Announcements = {
    onDragStart: ({ active }) => t('project.board.dnd.picked', { key: String(active.id) }),
    onDragOver: ({ active, over }) => {
      const column = columnName(over);
      return column
        ? t('project.board.dnd.over', { key: String(active.id), column })
        : t('project.board.dnd.overNothing', { key: String(active.id) });
    },
    onDragEnd: ({ active, over }) => {
      const column = columnName(over);
      return column
        ? t('project.board.dnd.dropped', { key: String(active.id), column })
        : t('project.board.dnd.droppedNothing', { key: String(active.id) });
    },
    onDragCancel: ({ active }) => t('project.board.dnd.cancelled', { key: String(active.id) }),
  };

  const onAdd = (status: Status) => openNewTicket({ project: detail.project.key, status: status.id });

  const onDragStart = (event: DragStartEvent) => setDragging(all.find((ticket) => ticket.key === event.active.id) ?? null);

  const onDragEnd = (event: DragEndEvent) => {
    setDragging(null);
    const { active, over } = event;
    const data = over?.data.current as Partial<DropData> | undefined;
    if (!over || !data?.statusId || data.lane === undefined) return;
    const key = String(active.id);
    const overId = String(over.id);
    const target = { id: overId, statusId: data.statusId, lane: data.lane, isColumn: overId.startsWith('col:') };
    const placement = dropPlacement(all, key, target, hasLanes);
    if (placement) void changeStatus({ key, ...placement });
  };

  return (
    <div className="flex flex-col gap-4" data-ticket-cursor="">
      <ProjectToolbar detail={detail} filters={filters} onFilters={onFilters}>
        <label className="flex min-h-6 items-center gap-2 text-xs text-subtle">
          <Switch checked={hasLanes} onCheckedChange={setLanes} aria-label={t('project.toolbar.swimlanes')} />
          {t('project.toolbar.swimlanes')}
        </label>
      </ProjectToolbar>
      {tickets && all.length === 0 && !hasFilters(filters) ? (
        <EmptyState
          title={t('project.board.empty', { name: detail.project.name })}
          action={<Button onClick={() => openNewTicket({ project: detail.project.key })}>{t('common.actions.newTicket')} <span className="font-mono text-[11px]">C</span></Button>}
        >
          {t('project.board.emptyBody')}
        </EmptyState>
      ) : (
        <DndContext
          sensors={sensors}
          collisionDetection={closestCorners}
          onDragStart={onDragStart}
          onDragEnd={onDragEnd}
          onDragCancel={() => setDragging(null)}
          accessibility={{ announcements, screenReaderInstructions: { draggable: t('project.board.dnd.instructions') } }}
        >
          <div className="flex flex-col gap-5">
            {lanes.map((lane) => (
              <div key={lane.id} className="flex flex-col gap-2">
                {hasLanes && <h3 className="m-0 px-1 text-xs font-semibold text-muted-foreground">{lane.name ?? t('project.board.noMilestone')}</h3>}
                <div className="flex items-start gap-3 overflow-x-auto pb-2">
                  {statuses.map((status) => {
                    const cell = byCell.get(`${status.id}:${lane.id}`) ?? [];
                    if (isFolded(status)) {
                      return (
                        <FoldedColumn
                          key={status.id}
                          status={status}
                          lane={lane.id}
                          count={cell.length}
                          onExpand={() => setExpanded((set) => new Set(set).add(status.id))}
                        />
                      );
                    }
                    return (
                      <div key={status.id} className="relative flex min-w-0 flex-[1_0_220px]">
                        <Column status={status} lane={lane.id} tickets={cell} selected={cursor ?? openKey} onOpen={open} onAdd={onAdd} />
                        {isClosedCategory(status.category) && (
                          <button
                            type="button"
                            aria-label={t('project.board.collapse', { name: status.name })}
                            title={t('project.board.collapse', { name: status.name })}
                            onClick={() =>
                              setExpanded((set) => {
                                const next = new Set(set);
                                next.delete(status.id);
                                return next;
                              })
                            }
                            className={cn(
                              'absolute top-2.5 grid size-6 place-items-center rounded-md text-muted-foreground hover:bg-card',
                              status.category === 'cancelled' ? 'right-3.5' : 'right-9',
                            )}
                          >
                            <ChevronRight size={14} aria-hidden="true" />
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
          <DragOverlay>{dragging && <TicketCard ticket={dragging} />}</DragOverlay>
        </DndContext>
      )}
      <TicketCursorHints />
      {pickerElement}
    </div>
  );
}
