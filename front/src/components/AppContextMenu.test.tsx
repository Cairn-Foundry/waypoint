// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { useLocation } from '@tanstack/react-router';
import { createEvent, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { AppContextMenu } from '@/components/AppContextMenu';
import { SessionContext, type Session } from '@/lib/session';
import { useOpenTicket } from '@/lib/ui';
import { createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

const clipboard = { writeText: vi.fn(async () => {}), readText: vi.fn(async () => 'Sam Example') };

beforeEach(() => {
  Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true });
});
afterEach(() => vi.clearAllMocks());

function Page() {
  const { openKey } = useOpenTicket();
  const location = useLocation();
  const [title, setTitle] = useState('hello world');
  return (
    <>
      <p data-testid="where">{`${location.pathname} ${openKey ?? '-'}`}</p>
      <button type="button" data-ticket-key="DEMO-12">
        Order queue
      </button>
      <a href="#/projects/DEMO/board" data-context-project="DEMO">
        Demo project
      </a>
      <input aria-label="Title" value={title} onChange={(event) => setTitle(event.target.value)} />
      <div data-testid="empty">Nothing here</div>
    </>
  );
}

async function renderMenu(session: Session = { mode: 'desktop' }) {
  const { client } = createFakeClient();
  renderWithApp(
    <SessionContext.Provider value={session}>
      <AppContextMenu>
        <Page />
      </AppContextMenu>
    </SessionContext.Provider>,
    client,
  );
  await screen.findByTestId('where');
}

describe('AppContextMenu', () => {
  it('offers the actions of a ticket: open it, copy its key', async () => {
    await renderMenu();
    fireEvent.contextMenu(screen.getByText('Order queue'));
    expect(screen.queryByRole('menuitem', { name: 'Copy the link' })).toBeNull();
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Copy the key' }));
    expect(clipboard.writeText).toHaveBeenCalledWith('DEMO-12');

    fireEvent.contextMenu(screen.getByText('Order queue'));
    fireEvent.click(await screen.findByRole('menuitem', { name: /^Open/ }));
    await waitFor(() => expect(screen.getByTestId('where').textContent).toBe('/ DEMO-12'));
  });

  it('copies the link of a ticket where the workspace has a web address', async () => {
    await renderMenu({ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: true });
    fireEvent.contextMenu(screen.getByText('Order queue'));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Copy the link' }));
    expect(clipboard.writeText).toHaveBeenCalledWith('https://waypoint.example.com/#/tickets/DEMO-12');
  });

  it('opens a project or its settings', async () => {
    await renderMenu();
    fireEvent.contextMenu(screen.getByText('Demo project'));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Project settings' }));
    await waitFor(() => expect(screen.getByTestId('where').textContent).toBe('/projects/DEMO/settings -'));
  });

  it('edits a text field: paste replaces the selection, cut and copy need one', async () => {
    await renderMenu();
    const field = screen.getByLabelText<HTMLInputElement>('Title');
    field.focus();
    field.setSelectionRange(0, 5);
    fireEvent.contextMenu(field);
    expect((await screen.findByRole('menuitem', { name: /^Cut/ })).getAttribute('aria-disabled')).toBeNull();
    fireEvent.click(screen.getByRole('menuitem', { name: /^Paste/ }));
    await waitFor(() => expect(field.value).toBe('Sam Example world'));

    field.setSelectionRange(0, 0);
    fireEvent.contextMenu(field);
    expect((await screen.findByRole('menuitem', { name: /^Copy/ })).getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(screen.getByRole('menuitem', { name: /^Select all/ }));
    await waitFor(() => expect([field.selectionStart, field.selectionEnd]).toEqual([0, field.value.length]));
  });

  it('shows no menu at all where there is nothing to offer, and never the one of the webview', async () => {
    await renderMenu();
    const target = screen.getByTestId('empty');
    const event = createEvent.contextMenu(target);
    fireEvent(target, event);
    expect(event.defaultPrevented).toBe(true);
    expect(screen.queryByRole('menu')).toBeNull();
  });
});
