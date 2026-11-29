// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { screen } from '@testing-library/react';
import type { Overview } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { SessionContext } from '@/lib/session';
import { configuration, createFakeClient, milestone, project, tickets } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';
import { HomeView } from '@/views/HomeView';

const busy: Overview = {
  projects: [{ project, active_milestone: milestone, heat: [0, 1, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1], next_ready: tickets[0] ?? null }],
  ready: [tickets[0]!],
  in_progress: [tickets[2]!],
  watch: [
    { kind: 'stale_project', project_key: 'DEMO', ticket_key: null, milestone_id: null, title: 'Demo app', days: 16 },
    { kind: 'late_milestone', project_key: 'DEMO', ticket_key: null, milestone_id: 'm-first', title: 'First cut', days: 3 },
  ],
  inbox_count: 2,
  milestones: [milestone],
};

describe('HomeView', () => {
  it('sums up the ready work and the points of attention', async () => {
    const { client } = createFakeClient({ overview: async () => busy });
    renderWithApp(<HomeView />, client);
    expect(await screen.findByRole('heading', { level: 1, name: '1 ready ticket, 2 points of attention' })).toBeTruthy();
    expect(screen.getByRole('img', { name: 'Active 4 days out of 14' })).toBeTruthy();
    expect(screen.getByText('Demo app stalls')).toBeTruthy();
    expect(screen.getByText('Milestone "First cut" is late')).toBeTruthy();
  });

  it('opens the first run steps on an empty workspace', async () => {
    const empty: Overview = { projects: [], ready: [], in_progress: [], watch: [], inbox_count: 0, milestones: [] };
    const { client } = createFakeClient({ overview: async () => empty });
    renderWithApp(<HomeView />, client);
    expect(await screen.findByRole('heading', { name: 'Welcome to Waypoint' })).toBeTruthy();
    expect(screen.getByText('waypoint mcp')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Import a configuration' })).toBeTruthy();
  });

  it('offers no local configuration import on a remote profile', async () => {
    const empty: Overview = { projects: [], ready: [], in_progress: [], watch: [], inbox_count: 0, milestones: [] };
    const { client } = createFakeClient({ overview: async () => empty });
    renderWithApp(
      <SessionContext.Provider value={{ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: true }}>
        <HomeView />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByRole('heading', { name: 'Welcome to Waypoint' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Import a configuration' })).toBeNull();
    expect(screen.getByText('waypoint mcp --profile team')).toBeTruthy();
  });

  it('shows the capture shortcut of the settings, spelled for the platform', async () => {
    const empty: Overview = { projects: [], ready: [], in_progress: [], watch: [], inbox_count: 0, milestones: [] };
    const { client } = createFakeClient({
      overview: async () => empty,
      configuration: async () => ({ ...configuration, settings: { ...configuration.settings, capture_shortcut: 'CmdOrCtrl+Alt+N' } }),
    });
    renderWithApp(<HomeView />, client);
    expect(await screen.findByText('Ctrl+Alt+N', { selector: 'kbd' })).toBeTruthy();
  });

  it('lists the ready queue by project and who works on what', async () => {
    const { client } = createFakeClient({ overview: async () => busy });
    renderWithApp(<HomeView />, client);
    const queue = await screen.findByRole('region', { name: 'Ready queue' });
    expect(queue.textContent).toContain(tickets[0]!.key);
    const progress = screen.getByRole('region', { name: 'In progress' });
    expect(progress.textContent).toContain(tickets[2]!.key);
  });
});
