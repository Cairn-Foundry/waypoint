// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { createFakeClient, fullTicket, summary } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { Dependencies } from './Relations';

describe('DependencyAdder', () => {
  it('searches once the typing pauses and shows nothing under an emptied input', async () => {
    const search = vi.fn(async (text: string) => [summary({ id: 'tk-9', key: 'DEMO-9', title: `Found for ${text}` })]);
    const { client } = createFakeClient({ search });
    renderWithApp(
      <dl>
        <Dependencies ticket={fullTicket()} />
      </dl>,
      client,
    );
    fireEvent.click(await screen.findByRole('button', { name: 'Add a dependency' }));
    const input = await screen.findByPlaceholderText('Ticket key or title');
    fireEvent.change(input, { target: { value: 'O' } });
    fireEvent.change(input, { target: { value: 'Or' } });
    fireEvent.change(input, { target: { value: 'Ord' } });
    expect(await screen.findByText('Found for Ord')).toBeTruthy();
    expect(search).toHaveBeenCalledTimes(1);

    fireEvent.change(input, { target: { value: '' } });
    await waitFor(() => expect(screen.queryByText('Found for Ord')).toBeNull());
  });
});
