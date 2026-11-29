// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { useGlobalShortcuts } from '@/components/use-global-shortcuts';
import { createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

function Probe({ togglePalette, newTicket }: Parameters<typeof useGlobalShortcuts>[0]) {
  useGlobalShortcuts({ togglePalette, newTicket });
  return <input aria-label="Title" />;
}

describe('useGlobalShortcuts', () => {
  it('opens the palette on Cmd+K and a ticket of the shown project on C, never while typing', async () => {
    const togglePalette = vi.fn();
    const newTicket = vi.fn();
    const { client } = createFakeClient();
    renderWithApp(<Probe togglePalette={togglePalette} newTicket={newTicket} />, client, '/projects/DEMO/board');
    const field = await screen.findByLabelText('Title');

    fireEvent.keyDown(window, { key: 'k', metaKey: true });
    fireEvent.keyDown(window, { key: 'c' });
    fireEvent.keyDown(field, { key: 'c' });

    expect(togglePalette).toHaveBeenCalledTimes(1);
    expect(newTicket).toHaveBeenCalledTimes(1);
    expect(newTicket).toHaveBeenCalledWith({ project: 'DEMO' });
  });

  it('opens the palette on Ctrl+K, the shortcut of Windows and Linux', async () => {
    const togglePalette = vi.fn();
    const { client } = createFakeClient();
    renderWithApp(<Probe togglePalette={togglePalette} newTicket={vi.fn()} />, client);
    await screen.findByLabelText('Title');

    fireEvent.keyDown(window, { key: 'K', ctrlKey: true });

    expect(togglePalette).toHaveBeenCalledTimes(1);
  });

  it('leaves single keys to an open select or confirmation', async () => {
    const newTicket = vi.fn();
    const { client } = createFakeClient();
    renderWithApp(
      <>
        <Probe togglePalette={vi.fn()} newTicket={newTicket} />
        <div role="listbox" />
        <div role="alertdialog" />
      </>,
      client,
      '/projects/DEMO/board',
    );
    await screen.findByLabelText('Title');

    fireEvent.keyDown(window, { key: 'c' });

    expect(newTicket).not.toHaveBeenCalled();
  });
});
