// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { NewTicketDialog } from '@/components/NewTicketDialog';
import { configuration, createFakeClient, milestone, project, tickets } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { BoardTab } from './BoardTab';
import { emptyFilters, toTicketFilter } from './filters';
import { groupTickets, ListTab } from './ListTab';
import { LotsTab } from './LotsTab';

const detail = { project, milestones: [milestone], labels: configuration.labels };
const noop = () => {};

describe('BoardTab', () => {
  it('draws one column per status and folds done and cancelled', async () => {
    const { client } = createFakeClient();
    renderWithApp(<BoardTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    const ready = await screen.findByRole('region', { name: 'Ready' });
    expect(within(ready).getByText('Order queue for the tables')).toBeTruthy();
    expect(screen.getByRole('region', { name: 'In review' })).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'Done' })).toBeNull();
    expect(screen.getByRole('button', { name: /^Unfold Done, \d+ tickets$/ })).toBeTruthy();
  });

  it('moves the cursor with J and opens the picker of the ticket under it with P', async () => {
    const { client } = createFakeClient();
    renderWithApp(<BoardTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    await screen.findByText('Sound effects');
    fireEvent.keyDown(document.body, { key: 'j' });
    fireEvent.keyDown(document.body, { key: 'p' });
    expect(await screen.findByText('DEMO-2 - Change the priority')).toBeTruthy();
  });

  it('sends the filters to the core', async () => {
    const { client, calls } = createFakeClient();
    const filters = { ...emptyFilters, priority: 'high' as const, text: 'queue' };
    renderWithApp(<BoardTab detail={detail} filters={filters} onFilters={noop} />, client);
    await screen.findByText('Sound effects');
    expect(calls).toContainEqual(['listTickets', [{ project: 'DEMO', priority: 'high', query: 'queue', limit: 1000 }]]);
  });
});

describe('ListTab', () => {
  it('groups by status and changes a status in place through the gate', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<ListTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    const select = await screen.findByLabelText('Status', { selector: '#status-DEMO-2' });
    fireEvent.keyDown(select, { key: 'Enter' });
    fireEvent.click(await screen.findByRole('option', { name: 'Ready' }));
    await waitFor(() => expect(calls.some(([method, args]) => method === 'setStatus' && args[0] === 'DEMO-2')).toBe(true));
  });

  it('groups tickets by a select field, the empty value last', () => {
    const groups = groupTickets(tickets, 'field:f-effort', configuration, detail, { none: 'None', priority: (p) => p });
    expect(groups.map((g) => [g.name, g.tickets.length])).toEqual([['M', 3]]);
    const byMilestone = groupTickets(tickets, 'milestone', configuration, detail, { none: 'None', priority: (p) => p });
    expect(byMilestone.map((g) => [g.name, g.tickets.length])).toEqual([
      ['First cut', 2],
      ['None', 1],
    ]);
  });
});

describe('LotsTab', () => {
  it('lists the milestones with their progress', async () => {
    const { client } = createFakeClient();
    renderWithApp(<LotsTab detail={detail} />, client);
    expect(await screen.findByText('First cut')).toBeTruthy();
    expect(screen.getByText('1 / 3 done')).toBeTruthy();
  });
});

describe('NewTicketDialog', () => {
  it('creates one ticket with its criteria on Cmd+Enter', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    fireEvent.change(await screen.findByLabelText('Title'), { target: { value: 'Night mode' } });
    const criterion = screen.getByLabelText('Add a criterion, Enter to confirm');
    fireEvent.change(criterion, { target: { value: 'Follows the system' } });
    fireEvent.keyDown(criterion, { key: 'Enter' });
    fireEvent.keyDown(screen.getByLabelText('Title'), { key: 'Enter', metaKey: true });
    await waitFor(() => {
      const call = calls.find(([method]) => method === 'createTickets');
      expect(call?.[1][0]).toBe('DEMO');
      expect(call?.[1][1]).toEqual([
        expect.objectContaining({ title: 'Night mode', type: 't-feature', acceptance_criteria: ['Follows the system'] }),
      ]);
    });
  });
});

describe('toTicketFilter', () => {
  it('only sends the filters that are set', () => {
    expect(toTicketFilter('DEMO', { ...emptyFilters, blocked: false })).toEqual({ project: 'DEMO', blocked: false });
  });
});
