// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { SessionContext, type Session } from '@/lib/session';
import { createFakeClient, fullTicket } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { pickedTicket, TicketPicker } from './pickers';

const ticket = pickedTicket(fullTicket());

describe('TicketPicker labels', () => {
  it('offers to create a label a ticket names on the desktop', async () => {
    const { client } = createFakeClient();
    renderWithApp(<TicketPicker kind="labels" ticket={ticket} onClose={() => {}} />, client);
    fireEvent.change(await screen.findByPlaceholderText('Search...'), { target: { value: 'fresh' } });
    expect(await screen.findByText('Create the label "fresh"')).toBeTruthy();
  });

  it('offers no new label to a member who is not an admin', async () => {
    const { client } = createFakeClient();
    const member: Session = { mode: 'remote', profile: 'demo', url: 'https://waypoint.example.com', isAdmin: false };
    renderWithApp(
      <SessionContext.Provider value={member}>
        <TicketPicker kind="labels" ticket={ticket} onClose={() => {}} />
      </SessionContext.Provider>,
      client,
    );
    fireEvent.change(await screen.findByPlaceholderText('Search...'), { target: { value: 'fresh' } });
    expect(screen.queryByText('Create the label "fresh"')).toBeNull();
  });

  it('offers the global labels to an Inbox ticket, which has no project', async () => {
    const { client } = createFakeClient();
    const capture = pickedTicket(fullTicket({ key: 'INBOX-1', project_id: null, project_key: null, labels: [] }));
    renderWithApp(<TicketPicker kind="labels" ticket={capture} onClose={() => {}} />, client);
    expect(await screen.findByText('tech-debt')).toBeTruthy();
    expect(screen.queryByText('interface')).toBeNull();
  });
});
