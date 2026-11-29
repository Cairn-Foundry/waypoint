// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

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
});
