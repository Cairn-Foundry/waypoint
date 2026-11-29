// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { summary } from '@/test/fake-client';

import { dropPlacement, NO_LANE } from './drop';

// Given out of order on purpose: the placement reads the positions, not the order of arrival.
const board = [
  summary({ key: 'DEMO-3', status_id: 's-ready', position: 'F', milestone_id: 'm-first' }),
  summary({ key: 'DEMO-1', status_id: 's-ready', position: 'B', milestone_id: 'm-first' }),
  summary({ key: 'DEMO-2', status_id: 's-ready', position: 'D', milestone_id: 'm-first' }),
  summary({ key: 'DEMO-4', status_id: 's-ready', position: 'C', milestone_id: null }),
  summary({ key: 'DEMO-5', status_id: 's-draft', position: 'B', milestone_id: 'm-first' }),
];
const onCard = (id: string, lane = NO_LANE) => ({ id, statusId: 's-ready', lane, isColumn: false });

describe('dropPlacement', () => {
  it('places a card moved down after the card it is dropped on', () => {
    expect(dropPlacement(board, 'DEMO-1', onCard('DEMO-2'), false)).toEqual({ status: 's-ready', after: 'DEMO-2', before: 'DEMO-3' });
  });

  it('places a card moved up before the card it is dropped on', () => {
    expect(dropPlacement(board, 'DEMO-3', onCard('DEMO-1'), false)).toEqual({ status: 's-ready', after: null, before: 'DEMO-1' });
  });

  it('places a card from another column before the card it is dropped on', () => {
    expect(dropPlacement(board, 'DEMO-5', onCard('DEMO-2'), false)).toEqual({ status: 's-ready', after: 'DEMO-4', before: 'DEMO-2' });
  });

  it('places a card dropped on the empty space of a column at its end', () => {
    expect(dropPlacement(board, 'DEMO-5', { id: 'col:s-ready:-', statusId: 's-ready', lane: NO_LANE, isColumn: true }, false)).toEqual({
      status: 's-ready',
      after: 'DEMO-3',
      before: null,
    });
  });

  it('takes the neighbours in the lane of the drop only', () => {
    expect(dropPlacement(board, 'DEMO-5', onCard('DEMO-2', 'm-first'), true)).toEqual({ status: 's-ready', after: 'DEMO-1', before: 'DEMO-2' });
  });

  it('refuses a drop into another lane, and a drop on itself', () => {
    expect(dropPlacement(board, 'DEMO-4', onCard('DEMO-2', 'm-first'), true)).toBeNull();
    expect(dropPlacement(board, 'DEMO-2', onCard('DEMO-2'), false)).toBeNull();
  });
});
