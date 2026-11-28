// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { WaypointError } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { useChangeStatus } from '@/components/StatusGate';
import { useConfiguration } from '@/lib/queries';
import { createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

function Trigger({ status }: { status: string }) {
  const change = useChangeStatus();
  // The gate reads the category of the target in the configuration: wait for it, as the views do.
  const { data } = useConfiguration();
  if (!data) return null;
  return (
    <button type="button" onClick={() => void change({ key: 'DEMO-1', status })}>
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
});
