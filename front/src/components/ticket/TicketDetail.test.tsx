// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { createFakeClient, fullTicket } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { describeEvent } from './ActivityFeed';
import { TicketDetail } from './TicketDetail';

describe('TicketDetail', () => {
  it('shows the ticket, its DoR and its checklists', async () => {
    const { client } = createFakeClient();
    renderWithApp(<TicketDetail ticket={fullTicket()} variant="panel" />, client);
    expect(await screen.findByText('Order queue for the tables')).toBeTruthy();
    expect(screen.getByText('Definition of Ready')).toBeTruthy();
    expect(screen.getByText('Orders show in arrival order')).toBeTruthy();
    expect(screen.getByText('Model the queue')).toBeTruthy();
    expect(screen.getByText('Picked up the context.')).toBeTruthy();
  });

  it('claims a ready ticket', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<TicketDetail ticket={fullTicket()} variant="panel" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Take it' }));
    await waitFor(() => expect(calls.some(([method]) => method === 'claimTicket')).toBe(true));
  });

  it('adds an acceptance criterion on Enter', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<TicketDetail ticket={fullTicket()} variant="panel" />, client);
    const input = await screen.findByLabelText('Add a criterion, Enter to confirm');
    fireEvent.change(input, { target: { value: 'Works offline' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() =>
      expect(calls).toContainEqual(['addChecklistItem', ['DEMO-1', 'criterion', 'Works offline']]),
    );
  });

  it('hides the DoR once the ticket is closed and offers no claim', async () => {
    const { client } = createFakeClient();
    renderWithApp(<TicketDetail ticket={fullTicket({ category: 'done', status_id: 's-done' })} variant="page" />, client);
    await screen.findByText('Order queue for the tables');
    expect(screen.queryByText('Definition of Ready')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Take it' })).toBeNull();
  });

  it('posts a comment once when Cmd+Enter is pressed twice', async () => {
    const { client, calls } = createFakeClient({ addComment: () => new Promise(() => {}) });
    renderWithApp(<TicketDetail ticket={fullTicket()} variant="panel" />, client);
    const composer = await screen.findByPlaceholderText('Write a comment. Markdown is supported.');
    fireEvent.change(composer, { target: { value: 'Looks good' } });
    fireEvent.keyDown(composer, { key: 'Enter', metaKey: true });
    fireEvent.keyDown(composer, { key: 'Enter', metaKey: true });
    await waitFor(() => expect(calls.some(([method]) => method === 'addComment')).toBe(true));
    expect(calls.filter(([method]) => method === 'addComment')).toHaveLength(1);
  });
});

describe('describeEvent', () => {
  const t = ((key: string, values?: Record<string, string>) => `${key}${values ? JSON.stringify(values) : ''}`) as never;
  const base = { id: 1, actor: { id: 'a', kind: 'agent', handle: 'x', display_name: 'x' }, entity_type: 'ticket', entity_id: 't', ticket_id: 't', project_id: null, created_at: '' } as const;

  it('tells a forced status change from a normal one', () => {
    expect(describeEvent(t, { ...base, kind: 'ticket.status_changed', payload: { from: 'A', to: 'B', forced: true } })).toContain('ticket_status_forced');
    expect(describeEvent(t, { ...base, kind: 'ticket.status_changed', payload: { from: 'A', to: 'B', forced: false } })).toContain('ticket_status_changed');
  });
});
