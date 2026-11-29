// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { EditorView } from '@codemirror/view';
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { isUntouchedDescription, NewTicketDialog } from '@/components/NewTicketDialog';
import { SessionContext, type Session } from '@/lib/session';
import { configuration, createFakeClient, fullTicket, milestone, project, tickets } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { BoardTab } from './BoardTab';
import { emptyFilters, toTicketFilter } from './filters';
import { groupTickets, ListTab } from './ListTab';
import { LotsTab } from './LotsTab';
import { ProjectHeader } from './ProjectHeader';
import { SettingsTab } from './SettingsTab';

const detail = { project, milestones: [milestone], labels: configuration.labels };
const noop = () => {};

describe('BoardTab', () => {
  it('draws one column per status and folds done and cancelled', async () => {
    const { client } = createFakeClient();
    renderWithApp(<BoardTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    const ready = await screen.findByRole('region', { name: 'Ready' });
    expect(within(ready).getByText('Order queue for the tables')).toBeTruthy();
    expect(screen.getByRole('region', { name: 'In review' })).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'Done' })).toBeNull();
    expect(screen.getByRole('button', { name: /^Unfold Done, \d+ tickets$/ })).toBeTruthy();
  });

  it('moves the cursor with J and opens the picker of the ticket under it with P', async () => {
    const { client } = createFakeClient();
    renderWithApp(<BoardTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    await screen.findByText('Sound effects');
    fireEvent.keyDown(document.body, { key: 'j' });
    fireEvent.keyDown(document.body, { key: 'p' });
    expect(await screen.findByText('DEMO-2 - Change the priority')).toBeTruthy();
  });

  it('offers no new ticket in a cancelled column', async () => {
    const { client } = createFakeClient();
    renderWithApp(<BoardTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    fireEvent.click(await screen.findByRole('button', { name: /^Unfold Cancelled/ }));
    await screen.findByRole('region', { name: 'Cancelled' });
    expect(screen.queryByRole('button', { name: 'Add a ticket in Cancelled' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Add a ticket in Ready' })).toBeTruthy();
  });

  it('keeps the board, not the empty project, when a filter matches nothing', async () => {
    const { client } = createFakeClient({ listTickets: async () => ({ items: [], next_cursor: null, total: 0 }) });
    renderWithApp(<BoardTab detail={detail} filters={{ ...emptyFilters, priority: 'urgent' }} onFilters={noop} />, client);
    expect(await screen.findByRole('region', { name: 'Ready' })).toBeTruthy();
    expect(screen.queryByText('No ticket in Demo app yet')).toBeNull();
  });

  it('sends the filters to the core', async () => {
    const { client, calls } = createFakeClient();
    const filters = { ...emptyFilters, priority: 'high' as const, text: 'queue' };
    renderWithApp(<BoardTab detail={detail} filters={filters} onFilters={noop} />, client);
    await screen.findByText('Sound effects');
    expect(calls).toContainEqual(['listTickets', [{ project: 'DEMO', priority: 'high', query: 'queue', limit: 1000 }]]);
  });
});

describe('ListTab', () => {
  it('groups by status and changes a status in place through the gate', async () => {
    const { client, calls } = createFakeClient({ createTickets: async () => [fullTicket({ key: 'DEMO-7' })] });
    renderWithApp(<ListTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
    const select = await screen.findByLabelText('Status', { selector: '#status-DEMO-2' });
    fireEvent.keyDown(select, { key: 'Enter' });
    fireEvent.click(await screen.findByRole('option', { name: 'Ready' }));
    await waitFor(() => expect(calls.some(([method, args]) => method === 'setStatus' && args[0] === 'DEMO-2')).toBe(true));
  });

  it('offers to group only by the select fields the cards carry', async () => {
    const offCard = {
      ...configuration,
      custom_fields: configuration.custom_fields.map((f) => (f.key === 'effort' ? { ...f, show_on_card: false } : f)),
    };
    for (const [config, isOffered] of [
      [configuration, true],
      [offCard, false],
    ] as const) {
      const { client } = createFakeClient({ configuration: async () => config });
      const { unmount } = renderWithApp(<ListTab detail={detail} filters={emptyFilters} onFilters={noop} />, client);
      fireEvent.keyDown(await screen.findByRole('button', { name: 'Group: status' }), { key: 'Enter' });
      await screen.findByRole('menuitemradio', { name: 'priority' });
      expect(!!screen.queryByRole('menuitemradio', { name: 'Effort' })).toBe(isOffered);
      unmount();
    }
  });

  it('groups tickets by a select field, the empty value last', () => {
    const groups = groupTickets(tickets, 'field:f-effort', configuration, detail, { none: 'None', priority: (p) => p });
    expect(groups.map((g) => [g.name, g.tickets.length])).toEqual([['M', 3]]);
    const byMilestone = groupTickets(tickets, 'milestone', configuration, detail, { none: 'None', priority: (p) => p });
    expect(byMilestone.map((g) => [g.name, g.tickets.length])).toEqual([
      ['First cut', 2],
      ['None', 1],
    ]);
  });
});

describe('LotsTab', () => {
  it('lists the milestones with their progress', async () => {
    const { client } = createFakeClient();
    renderWithApp(<LotsTab detail={detail} />, client);
    expect(await screen.findByText('First cut')).toBeTruthy();
    expect(screen.getByText('1 / 3 done')).toBeTruthy();
  });

  it('shows the calendar days of a milestone whatever the time zone', async () => {
    const { client } = createFakeClient();
    renderWithApp(<LotsTab detail={detail} />, client);
    expect(await screen.findByText('Nov 1 - Dec 15')).toBeTruthy();
  });

  it('asks before archiving a milestone, whose tickets lose it', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<LotsTab detail={detail} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Archive the milestone' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Archive First cut?' });
    expect(within(dialog).getByText(/lose their milestone/)).toBeTruthy();
    expect(calls.some(([method]) => method === 'archiveMilestone')).toBe(false);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Archive the milestone' }));
    await waitFor(() => expect(calls).toContainEqual(['archiveMilestone', ['m-first', true]]));
  });
});

describe('NewTicketDialog', () => {
  it('creates the ticket once when Cmd+Enter is pressed twice', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    const title = await screen.findByLabelText('Title');
    fireEvent.change(title, { target: { value: 'Night mode' } });
    fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
    fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
    await waitFor(() => expect(calls.some(([method]) => method === 'createTickets')).toBe(true));
    expect(calls.filter(([method]) => method === 'createTickets')).toHaveLength(1);
  });

  it('creates one ticket with its criteria on Cmd+Enter', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    fireEvent.change(await screen.findByLabelText('Title'), { target: { value: 'Night mode' } });
    const criterion = screen.getByLabelText('Add a criterion, Enter to confirm');
    fireEvent.change(criterion, { target: { value: 'Follows the system' } });
    fireEvent.keyDown(criterion, { key: 'Enter' });
    fireEvent.keyDown(screen.getByLabelText('Title'), { key: 'Enter', metaKey: true });
    await waitFor(() => {
      const call = calls.find(([method]) => method === 'createTickets');
      expect(call?.[1][0]).toBe('DEMO');
      expect(call?.[1][1]).toEqual([
        expect.objectContaining({ title: 'Night mode', type: 't-feature', acceptance_criteria: ['Follows the system'] }),
      ]);
    });
  });
  it('offers no cancelled status', async () => {
    const { client } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    fireEvent.keyDown(await screen.findByLabelText('Status'), { key: 'Enter' });
    expect(await screen.findByRole('option', { name: 'Ready' })).toBeTruthy();
    expect(screen.queryByRole('option', { name: 'Cancelled' })).toBeNull();
  });

  it('creates a ticket in draft, then moves it to a later status through the gate', async () => {
    const { client, calls } = createFakeClient({ createTickets: async () => [fullTicket({ key: 'DEMO-7' })] });
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO', status: 's-ready' }} onClose={noop} />, client);
    fireEvent.change(await screen.findByLabelText('Title'), { target: { value: 'Night mode' } });
    fireEvent.keyDown(screen.getByLabelText('Title'), { key: 'Enter', metaKey: true });
    await waitFor(() => expect(calls.some(([method]) => method === 'setStatus')).toBe(true));
    const input = calls.find(([method]) => method === 'createTickets')?.[1][1] as Record<string, unknown>[];
    expect(input[0]).not.toHaveProperty('status');
    expect(calls.find(([method]) => method === 'setStatus')?.[1]).toEqual(['DEMO-7', 's-ready', { force: false }]);
  });

  it('creates one ticket on Cmd+Enter inside the description editor', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    fireEvent.change(await screen.findByLabelText('Title'), { target: { value: 'Night mode' } });
    const editor = await screen.findByRole('textbox', { name: 'Description' });
    fireEvent.keyDown(editor, { key: 'Enter', code: 'Enter', keyCode: 13, ctrlKey: true });
    await waitFor(() => expect(calls.some(([method]) => method === 'createTickets')).toBe(true));
    expect(calls.filter(([method]) => method === 'createTickets')).toHaveLength(1);
  });
});

describe('the template of a new ticket', () => {
  const description = () => screen.getByRole('textbox', { name: 'Description' });
  const editorText = () => description().textContent;
  const typeRadio = (name: string) => within(screen.getByRole('radiogroup', { name: 'Type' })).getByRole('radio', { name: new RegExp(name) });

  it('follows the type there and back while the person has not written', async () => {
    const { client } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    await waitFor(() => expect(editorText()).toBe('## Context'));
    fireEvent.click(typeRadio('Bug'));
    await waitFor(() => expect(editorText()).toBe('## Observed'));
    fireEvent.click(typeRadio('Feature'));
    await waitFor(() => expect(editorText()).toBe('## Context'));
    expect(screen.getByText('Template "Feature" applied')).toBeTruthy();
  });

  it('never overwrites what the person wrote', async () => {
    const { client } = createFakeClient();
    renderWithApp(<NewTicketDialog defaults={{ project: 'DEMO' }} onClose={noop} />, client);
    await waitFor(() => expect(editorText()).toBe('## Context'));
    const view = EditorView.findFromDOM(description().closest<HTMLElement>('.cm-editor') ?? description());
    expect(view).toBeTruthy();
    act(() => view?.dispatch({ changes: { from: view.state.doc.length, insert: 'Tables of four' } }));
    expect(screen.queryByText(/Template ".*" applied/)).toBeNull();
    fireEvent.click(typeRadio('Bug'));
    fireEvent.click(typeRadio('Feature'));
    await waitFor(() => expect(editorText()).toBe('## ContextTables of four'));
    expect(screen.queryByText(/Template ".*" applied/)).toBeNull();
  });

  it('counts an empty text or the template of the previous type as untouched', () => {
    expect(isUntouchedDescription('', '## Context\n')).toBe(true);
    expect(isUntouchedDescription('  \n', undefined)).toBe(true);
    expect(isUntouchedDescription('## Context\n', '## Context\n')).toBe(true);
    expect(isUntouchedDescription('## Context\nMine', '## Context\n')).toBe(false);
    expect(isUntouchedDescription('## Observed\n', '## Context\n')).toBe(false);
  });
});

describe('ProjectHeader', () => {
  it('shows the repositories of the project, a web remote as a link', async () => {
    const { client } = createFakeClient();
    const repositories = [
      ...project.repositories,
      { id: 'r-docs', project_id: 'p-demo', name: 'demo-docs', remote_url: 'git@git.example.com:demo/docs.git', local_path: '/home/sam/demo/docs', default_branch: 'main' },
    ];
    renderWithApp(<ProjectHeader detail={{ ...detail, project: { ...project, repositories } }} tab="board" />, client);
    const list = await screen.findByRole('list', { name: 'Repositories of the project' });
    const app = within(list).getByRole('link', { name: 'demo-app' });
    expect(app.getAttribute('href')).toBe('https://git.example.com/demo/app.git');
    const docs = within(list).getByText('demo-docs');
    expect(docs.closest('a')).toBeNull();
    expect(docs.getAttribute('title')).toBe('git@git.example.com:demo/docs.git\n/home/sam/demo/docs');
  });

  it('shows no list for a project without a repository', async () => {
    const { client } = createFakeClient();
    renderWithApp(<ProjectHeader detail={{ ...detail, project: { ...project, repositories: [] } }} tab="board" />, client);
    expect(await screen.findByRole('heading', { name: 'Demo app' })).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'Repositories of the project' })).toBeNull();
  });
});

describe('SettingsTab', () => {
  it('asks before archiving the project', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<SettingsTab detail={detail} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Archive' }));
    expect(calls.some(([method]) => method === 'archiveProject')).toBe(false);
    const dialog = await screen.findByRole('alertdialog', { name: 'Archive Demo app?' });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(calls.some(([method]) => method === 'archiveProject')).toBe(false);

    fireEvent.click(screen.getByRole('button', { name: 'Archive' }));
    fireEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Archive the project' }));
    await waitFor(() => expect(calls).toContainEqual(['archiveProject', ['DEMO', true]]));
  });

  it('asks before removing a repository', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<SettingsTab detail={detail} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Remove the repository demo-app' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Remove demo-app?' });
    expect(calls.some(([method]) => method === 'removeRepository')).toBe(false);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Remove the repository' }));
    await waitFor(() => expect(calls).toContainEqual(['removeRepository', ['r-app']]));
  });

  it('asks before deleting a project label', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<SettingsTab detail={detail} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Delete the label interface' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete the label interface?' });
    expect(calls.some(([method]) => method === 'deleteLabel')).toBe(false);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(calls).toContainEqual(['deleteLabel', ['l-ui']]));
  });

  it('offers no label change to a member who is not an admin', async () => {
    const { client } = createFakeClient();
    const member: Session = { mode: 'remote', profile: 'demo', url: 'https://waypoint.example.com', isAdmin: false };
    renderWithApp(
      <SessionContext.Provider value={member}>
        <SettingsTab detail={detail} />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByText('Only an admin creates or deletes labels.')).toBeTruthy();
    expect(screen.getByText('interface')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Delete the label interface' })).toBeNull();
    expect(screen.queryByLabelText('New label')).toBeNull();
  });

  it('restores an archived project at once', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<SettingsTab detail={{ ...detail, project: { ...project, archived_at: '2026-11-20T09:00:00.000Z' } }} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(calls).toContainEqual(['archiveProject', ['DEMO', false]]));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });
});

describe('toTicketFilter', () => {
  it('only sends the filters that are set', () => {
    expect(toTicketFilter('DEMO', { ...emptyFilters, blocked: false })).toEqual({ project: 'DEMO', blocked: false });
  });
});
