// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { CommandPalette } from '@/components/palette/CommandPalette';
import { createFakeClient, tickets } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

describe('CommandPalette', () => {
  it('offers the navigation, the actions and the settings sections', async () => {
    const { client } = createFakeClient();
    renderWithApp(<CommandPalette open onOpenChange={() => {}} />, client);
    expect(await screen.findByText('Overview')).toBeTruthy();
    expect(screen.getByText('New ticket')).toBeTruthy();
    expect(screen.getByText('Definition of Ready')).toBeTruthy();
  });

  it('searches tickets by text and keeps only commands after >', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<CommandPalette open onOpenChange={() => {}} />, client);
    const input = await screen.findByLabelText('Search a command, a ticket or a project');
    fireEvent.change(input, { target: { value: 'queue' } });
    await waitFor(() => expect(calls.some(([method, args]) => method === 'search' && args[0] === 'queue')).toBe(true));
    const first = tickets[0];
    if (first) expect(await screen.findByText(first.key)).toBeTruthy();

    fireEvent.change(input, { target: { value: '>inbox' } });
    expect(await screen.findByText('Inbox')).toBeTruthy();
    if (first) await waitFor(() => expect(screen.queryByText(first.key)).toBeNull());
  });

  it('shows no result of the previous search while the new one runs', async () => {
    const { client } = createFakeClient({
      search: (text) => (text === 'queue' ? Promise.resolve(tickets.slice(0, 1)) : new Promise(() => {})),
    });
    renderWithApp(<CommandPalette open onOpenChange={() => {}} />, client);
    const input = await screen.findByLabelText('Search a command, a ticket or a project');
    fireEvent.change(input, { target: { value: 'queue' } });
    expect(await screen.findByText('DEMO-1')).toBeTruthy();
    fireEvent.change(input, { target: { value: 'sound' } });
    expect(screen.queryByText('DEMO-1')).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(screen.queryByText('DEMO-1')).toBeNull();
  });

  it('opens the full page of the selected ticket on Cmd+Enter', async () => {
    const { client } = createFakeClient();
    const onOpenChange = vi.fn();
    const { router } = renderWithApp(<CommandPalette open onOpenChange={onOpenChange} />, client);
    const input = await screen.findByLabelText('Search a command, a ticket or a project');
    fireEvent.change(input, { target: { value: 'queue' } });
    const item = (await screen.findByText('DEMO-2')).closest('[cmdk-item]') as HTMLElement;
    fireEvent.pointerMove(item);
    await waitFor(() => expect(item.getAttribute('data-selected')).toBe('true'));
    fireEvent.keyDown(input, { key: 'Enter', metaKey: true });
    await waitFor(() => expect(router.state.location.pathname).toBe('/tickets/DEMO-2'));
    expect(router.state.location.search).not.toHaveProperty('ticket');
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
