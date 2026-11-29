// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Where a card dropped on the board lands: its status and its neighbours in the cell it was dropped in.

import type { TicketSummary } from '@waypoint/client';

/** The lane of the tickets without milestone, and the only lane when lanes are off. */
export const NO_LANE = '-';

export function laneOf(ticket: TicketSummary, hasLanes: boolean): string {
  return hasLanes ? (ticket.milestone_id ?? NO_LANE) : NO_LANE;
}

/** What a card was dropped on: another card, or the empty space of a column. */
export interface DropTarget {
  id: string;
  statusId: string;
  lane: string;
  isColumn: boolean;
}

export interface Placement {
  status: string;
  after: string | null;
  before: string | null;
}

/** The move a drop asks for, or null when it asks for none or for one the board does not make. */
export function dropPlacement(tickets: TicketSummary[], key: string, over: DropTarget, hasLanes: boolean): Placement | null {
  if (over.id === key) return null;
  const moved = tickets.find((ticket) => ticket.key === key);
  if (!moved) return null;
  // A lane is a milestone, which a move does not change: a drop into another lane is refused.
  if (laneOf(moved, hasLanes) !== over.lane) return null;
  const cell = tickets
    .filter((ticket) => ticket.key !== key && ticket.status_id === over.statusId && laneOf(ticket, hasLanes) === over.lane)
    .sort((a, b) => (a.position < b.position ? -1 : a.position > b.position ? 1 : 0));
  const status = over.statusId;
  if (over.isColumn) return { status, after: cell.at(-1)?.key ?? null, before: null };
  const index = cell.findIndex((ticket) => ticket.key === over.id);
  const target = cell[index];
  if (!target) return null;
  const isMovingDown = moved.status_id === status && moved.position < target.position;
  return isMovingDown
    ? { status, after: target.key, before: cell[index + 1]?.key ?? null }
    : { status, after: cell[index - 1]?.key ?? null, before: target.key };
}
