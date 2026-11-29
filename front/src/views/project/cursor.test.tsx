// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { setSequencePending } from '@/lib/keyboard';

import { createFakeClient, tickets } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { useTicketCursor } from './cursor';

function Harness() {
  const { pickerElement } = useTicketCursor(tickets);
  return pickerElement;
}

describe('useTicketCursor', () => {
  it('opens no picker for an open ticket that is not on screen, even after the cursor moves', async () => {
    const { client } = createFakeClient();
    renderWithApp(<Harness />, client, '/?ticket=DEMO-9');
    await screen.findByText((_, element) => element === document.body);
    fireEvent.keyDown(document.body, { key: 'p' });
    fireEvent.keyDown(document.body, { key: 'j' });
    expect(screen.queryByText(/Change the priority/)).toBeNull();
  });

  it('leaves Enter to a focused button while the cursor is set', async () => {
    const { client } = createFakeClient();
    renderWithApp(
      <>
        <Harness />
        <button type="button">Elsewhere</button>
      </>,
      client,
    );
    const button = await screen.findByRole('button', { name: 'Elsewhere' });
    fireEvent.keyDown(document.body, { key: 'j' });
    expect(fireEvent.keyDown(button, { key: 'Enter' })).toBe(true);
    expect(fireEvent.keyDown(document.body, { key: 'Enter' })).toBe(false);
  });

  it('opens a picker on its key, but not over an open select nor as the end of a G sequence', async () => {
    const { client } = createFakeClient();
    renderWithApp(<Harness />, client);
    await screen.findByText((_, element) => element === document.body);
    const select = document.body.appendChild(document.createElement('div'));
    select.setAttribute('role', 'listbox');
    fireEvent.keyDown(document.body, { key: 'j' });
    fireEvent.keyDown(document.body, { key: 'p' });
    expect(screen.queryByText(/Change the priority/)).toBeNull();
    select.remove();
    setSequencePending(true);
    fireEvent.keyDown(document.body, { key: 'j' });
    fireEvent.keyDown(document.body, { key: 'p' });
    expect(screen.queryByText(/Change the priority/)).toBeNull();
    setSequencePending(false);
    fireEvent.keyDown(document.body, { key: 'j' });
    fireEvent.keyDown(document.body, { key: 'p' });
    expect((await screen.findAllByText(/Change the priority/)).length).toBeGreaterThan(0);
  });
});

afterEach(() => setSequencePending(false));
