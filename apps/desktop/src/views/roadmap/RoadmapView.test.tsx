// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import type { Milestone } from '@waypoint/client';
import { afterEach, describe, expect, it } from 'vitest';

import { createFakeClient, milestone } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';
import { RoadmapView } from '@/views/RoadmapView';

afterEach(cleanup);

const undated: Milestone = { ...milestone, id: 'm-later', name: 'Later ideas', start_date: null, target_date: null, position: 'C' };

describe('RoadmapView', () => {
  it('draws dated milestones as bars and lists the others as unplanned', async () => {
    const { client } = createFakeClient({ listMilestones: async () => [milestone, undated] });
    renderWithApp(<RoadmapView />, client);
    expect(await screen.findByRole('button', { name: /^First cut, Demo app, from/ })).toBeTruthy();
    const unplanned = screen.getByRole('complementary', { name: 'Unplanned' });
    expect(unplanned.textContent).toContain('Later ideas');
  });

  it('moves a milestone with the arrow keys, by a week in the month view', async () => {
    const { client, calls } = createFakeClient({ listMilestones: async () => [milestone] });
    renderWithApp(<RoadmapView />, client);
    const bar = await screen.findByRole('button', { name: /^First cut, Demo app, from/ });
    fireEvent.keyDown(bar, { key: 'ArrowRight' });
    await waitFor(() =>
      expect(calls).toContainEqual(['updateMilestone', ['m-first', { start_date: '2026-11-08', target_date: '2026-12-22' }]]),
    );
    fireEvent.keyDown(bar, { key: 'ArrowLeft', shiftKey: true });
    await waitFor(() =>
      expect(calls).toContainEqual(['updateMilestone', ['m-first', { start_date: '2026-11-01', target_date: '2026-12-08' }]]),
    );
  });

  it('switches the zoom', async () => {
    const { client } = createFakeClient({ listMilestones: async () => [milestone] });
    renderWithApp(<RoadmapView />, client);
    const week = await screen.findByRole('button', { name: 'Week' });
    fireEvent.click(week);
    expect(week.getAttribute('aria-pressed')).toBe('true');
  });
});
