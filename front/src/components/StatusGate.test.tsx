// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { WaypointError } from '@waypoint/client';
import { describe, expect, it, vi } from 'vitest';

import { useChangeStatus } from '@/components/StatusGate';
import { useConfiguration } from '@/lib/queries';
import { createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

function Trigger({ status, after, before }: { status: string; after?: string | null; before?: string | null }) {
  const change = useChangeStatus();
  // The gate reads the category of the target in the configuration: wait for it, as the views do.
  const { data } = useConfiguration();
  if (!data) return null;
  return (
    <button type="button" onClick={() => void change({ key: 'DEMO-1', status, ...(after !== undefined && { after }), ...(before !== undefined && { before }) })}>
      move
    </button>
  );
}

describe('StatusGate', () => {
  it('lists the missing rules and forces only after confirmation', async () => {
    let attempts = 0;
    const { client, calls } = createFakeClient({
      setStatus: async (_key, _status, options) => {
        attempts += 1;
        if (!options?.force) {
          throw new WaypointError({ code: 'dor_not_met', message: 'not met', rules: ['acceptance_criterion'] });
        }
        return (await createFakeClient().client.getTicket('DEMO-1'));
      },
    });
    renderWithApp(<Trigger status="s-ready" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    expect(await screen.findByText('At least one acceptance criterion')).toBeTruthy();
    expect(attempts).toBe(1);
    fireEvent.click(screen.getByRole('button', { name: 'Move anyway' }));
    await waitFor(() => expect(attempts).toBe(2));
    const last = calls.filter(([name]) => name === 'setStatus').at(-1);
    expect(last?.[1]).toEqual(['DEMO-1', 's-ready', { force: true }]);
  });

  it('asks a reason before cancelling and sends it', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<Trigger status="s-cancelled" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    const reason = await screen.findByRole('textbox', { name: 'Reason' });
    expect(calls.some(([name]) => name === 'setStatus')).toBe(false);
    fireEvent.change(reason, { target: { value: 'Duplicate of DEMO-2' } });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel the ticket' }));
    await waitFor(() =>
      expect(calls.find(([name]) => name === 'setStatus')?.[1]).toEqual([
        'DEMO-1',
        's-cancelled',
        { force: false, reason: 'Duplicate of DEMO-2' },
      ]),
    );
  });

  it('keeps the place a card was dropped at in the cancelled column', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<Trigger status="s-cancelled" after="DEMO-2" before="DEMO-3" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    fireEvent.change(await screen.findByRole('textbox', { name: 'Reason' }), { target: { value: 'Out of scope' } });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel the ticket' }));
    await waitFor(() => expect(calls.some(([name]) => name === 'moveTicket')).toBe(true));
    const writes = calls.filter(([name]) => name === 'setStatus' || name === 'moveTicket');
    expect(writes).toEqual([
      ['setStatus', ['DEMO-1', 's-cancelled', { force: false, reason: 'Out of scope' }]],
      ['moveTicket', [{ key: 'DEMO-1', after: 'DEMO-2', before: 'DEMO-3' }]],
    ]);
  });

  it('refreshes the board when the cancellation lands but the move after it fails', async () => {
    const moveTicket = vi.fn(async () => {
      throw new WaypointError({ code: 'conflict', message: 'the neighbours moved' });
    });
    const { client } = createFakeClient({ moveTicket });
    const { queryClient } = renderWithApp(<Trigger status="s-cancelled" after="DEMO-2" before="DEMO-3" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    fireEvent.change(await screen.findByRole('textbox', { name: 'Reason' }), { target: { value: 'Out of scope' } });
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel the ticket' }));
    await waitFor(() => expect(moveTicket).toHaveBeenCalled());
    await waitFor(() => expect(invalidate).toHaveBeenCalled());
  });

  it('shows why a ticket is blocked and offers no force, which the core refuses', async () => {
    const { client, calls } = createFakeClient({
      setStatus: async () => {
        throw new WaypointError({ code: 'blocked', message: 'DEMO-1 is blocked by DEMO-3' });
      },
    });
    renderWithApp(<Trigger status="s-progress" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    expect(await screen.findByRole('alertdialog', { name: 'This ticket is blocked' })).toBeTruthy();
    expect(screen.getByText('DEMO-1 is blocked by DEMO-3')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Move anyway' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
    expect(calls.filter(([name]) => name === 'setStatus')).toHaveLength(1);
  });

  it('lists the missing rules when the DoR refuses a later status', async () => {
    const { client } = createFakeClient({
      moveTicket: async () => {
        throw new WaypointError({ code: 'dor_not_met', message: 'not met', rules: ['repository'] });
      },
    });
    renderWithApp(<Trigger status="s-done" after="DEMO-2" />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'move' }));
    expect(await screen.findByText('This status needs the Definition of Ready. Missing:')).toBeTruthy();
  });
});
