// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { Configuration, Project, Ticket, TicketSummary, WaypointClient } from '@waypoint/client';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { ClientContext } from '@/lib/client';
import { CaptureForm, taggedKey } from '@/views/inbox/CaptureForm';
import { groupCaptures, groupOf } from '@/views/inbox/grouping';

function summary(key: string, createdAt: string, title = key): TicketSummary {
  return {
    id: key,
    key,
    title,
    project_id: null,
    project_key: null,
    type_id: 't-1',
    status_id: 's-1',
    category: 'triage',
    priority: 'none',
    milestone_id: null,
    repository_id: null,
    assignees: [],
    label_ids: [],
    is_blocked: false,
    is_stale: false,
    is_dor_met: false,
    criteria_done: 0,
    criteria_total: 0,
    subtasks_done: 0,
    subtasks_total: 0,
    card_fields: {},
    position: 'V',
    created_at: createdAt,
    updated_at: createdAt,
    status_changed_at: createdAt,
  };
}

describe('groupCaptures', () => {
  const now = new Date(2026, 10, 27, 15, 0);

  it('sorts newest first in today, this week and older', () => {
    const groups = groupCaptures(
      [
        summary('INBOX-1', new Date(2026, 9, 1).toISOString()),
        summary('INBOX-2', new Date(2026, 10, 27, 9).toISOString()),
        summary('INBOX-3', new Date(2026, 10, 24).toISOString()),
      ],
      '',
      now,
    );
    expect(groups.map((g) => [g.group, g.items.map((i) => i.key)])).toEqual([
      ['today', ['INBOX-2']],
      ['week', ['INBOX-3']],
      ['older', ['INBOX-1']],
    ]);
  });

  it('filters on the title and the key', () => {
    const tickets = [summary('INBOX-1', now.toISOString(), 'Night mode'), summary('INBOX-2', now.toISOString(), 'Sound')];
    expect(groupCaptures(tickets, 'night', now)[0]?.items.map((i) => i.key)).toEqual(['INBOX-1']);
    expect(groupCaptures(tickets, 'inbox-2', now)[0]?.items.map((i) => i.key)).toEqual(['INBOX-2']);
    expect(groupOf(new Date(2026, 10, 20).toISOString(), now)).toBe('older');
  });
});

describe('taggedKey', () => {
  it('reads the first project tag', () => {
    expect(taggedKey('Night mode #demo')).toBe('DEMO');
    expect(taggedKey('Fix #1 issue')).toBeNull();
  });
});

const project: Project = {
  id: 'p-1',
  key: 'DEMO',
  name: 'Demo app',
  description: '',
  color: '#0EA5E9',
  icon: 'folder',
  default_type_id: null,
  is_favorite: false,
  archived_at: null,
  created_at: '2026-11-01T00:00:00.000Z',
  repositories: [],
  counts: { triage: 0, draft: 0, ready: 0, in_progress: 0, done: 0, cancelled: 0 },
  last_activity_at: null,
  is_stale: false,
};

const configuration = {
  statuses: [],
  types: [
    { id: 't-1', name: 'Feature', icon: 'star', color: '#0D9488', template: '', position: 'a', archived_at: null },
    { id: 't-2', name: 'Bug', icon: 'bug', color: '#DC2626', template: '', position: 'b', archived_at: null },
  ],
  custom_fields: [],
  labels: [],
  settings: { dor: { description: true, acceptance_criterion: true, repository: true, milestone: false }, stale_ticket_days: 7, stale_project_days: 14, capture_shortcut: 'CommandOrControl+Shift+Space', theme: 'system', language: 'en' },
  limits: { statuses_per_category: 6, ticket_types: 10, active_custom_fields: 20, fields_on_card: 4 },
  active_dor_rules: [],
} satisfies Configuration;

function renderForm(onSaved = vi.fn()) {
  const capture = vi.fn(async (input: { title: string; project?: string }) => ({ key: input.project ? 'DEMO-1' : 'INBOX-1', type_id: 't-1' }) as Ticket);
  const updateTicket = vi.fn(async (key: string) => ({ key, type_id: 't-2' }) as Ticket);
  const client = {
    listProjects: async () => [project],
    configuration: async () => configuration,
    capture,
    updateTicket,
  } as unknown as WaypointClient;
  render(
    <ClientContext.Provider value={client}>
      <QueryClientProvider client={new QueryClient()}>
        <CaptureForm onSaved={onSaved} onClose={() => {}} />
      </QueryClientProvider>
    </ClientContext.Provider>,
  );
  return { capture, updateTicket, onSaved };
}

describe('CaptureForm', () => {
  afterEach(cleanup);

  it('shows the targeted project and sends it with the title', async () => {
    const { capture, onSaved } = renderForm();
    const input = screen.getByLabelText('Title of the idea');
    fireEvent.change(input, { target: { value: 'Night mode #demo' } });
    await screen.findByText(/Demo app/);
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(capture).toHaveBeenCalledWith({ title: 'Night mode #demo', project: 'DEMO' });
  });

  it('applies the type picked with Tab', async () => {
    const { capture, updateTicket } = renderForm();
    const input = screen.getByLabelText('Title of the idea');
    await screen.findByText('Feature');
    fireEvent.change(input, { target: { value: 'Crash on start' } });
    fireEvent.keyDown(input, { key: 'Tab' });
    expect(screen.getByText('Bug')).toBeTruthy();
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(capture).toHaveBeenCalled());
    await waitFor(() => expect(updateTicket).toHaveBeenCalledWith('INBOX-1', { type: 't-2' }));
  });
});
