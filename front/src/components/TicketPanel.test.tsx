// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { WaypointError } from '@waypoint/client';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';

import { createFakeClient, fullTicket } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { TicketPanel } from './TicketPanel';

function Switcher() {
  const [ticketKey, setTicketKey] = useState('DEMO-1');
  return (
    <>
      <button type="button" onClick={() => setTicketKey('DEMO-1')}>
        open DEMO-1
      </button>
      <button type="button" onClick={() => setTicketKey('DEMO-2')}>
        open DEMO-2
      </button>
      <TicketPanel ticketKey={ticketKey} onClose={() => {}} />
    </>
  );
}

describe('TicketPanel', () => {
  it('drops the draft of a ticket when another cached one opens', async () => {
    const { client, calls } = createFakeClient({
      getTicket: async (key) => fullTicket({ key, id: `tk-${key}` }),
    });
    renderWithApp(<Switcher />, client);
    // DEMO-2 is read once so it is in the cache: the panel then switches without a loading state.
    await screen.findByRole('button', { name: 'Edit the description' });
    fireEvent.click(screen.getByRole('button', { name: 'open DEMO-2' }));
    await screen.findByRole('complementary', { name: 'Ticket DEMO-2' });
    await screen.findByRole('button', { name: 'Edit the description' });
    fireEvent.click(screen.getByRole('button', { name: 'open DEMO-1' }));
    await screen.findByRole('complementary', { name: 'Ticket DEMO-1' });
    fireEvent.click(await screen.findByRole('button', { name: 'Edit the description' }));
    expect(screen.queryByRole('button', { name: 'Edit the description' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'open DEMO-2' }));
    await screen.findByRole('complementary', { name: 'Ticket DEMO-2' });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Edit the description' })).toBeTruthy());
    expect(calls.some(([method]) => method === 'updateTicket')).toBe(false);
  });

  it('says the ticket is gone once another member deleted it, even with a cached copy', async () => {
    let isDeleted = false;
    const { client } = createFakeClient({
      getTicket: async (key) => {
        if (isDeleted) throw new WaypointError({ code: 'not_found', message: `${key} does not exist` });
        return fullTicket({ key });
      },
    });
    const { queryClient } = renderWithApp(<TicketPanel ticketKey="DEMO-1" onClose={() => {}} />, client);
    await screen.findByRole('button', { name: 'Edit the description' });
    isDeleted = true;
    await act(() => queryClient.refetchQueries({ queryKey: ['ticket', 'DEMO-1'] }));
    expect(screen.getByText('This ticket does not exist or is in the trash.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Edit the description' })).toBeNull();
  });
});
