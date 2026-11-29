// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { createFakeClient, fullTicket, project, summary } from '@/test/fake-client';
import { TicketPanel } from '@/components/TicketPanel';
import { renderWithApp } from '@/test/render';
import { CaptureForm, taggedKey } from '@/views/inbox/CaptureForm';
import { groupCaptures, groupOf } from '@/views/inbox/grouping';
import { InboxView } from '@/views/InboxView';

function capture(key: string, createdAt: string, title = key) {
  return summary({ id: key, key, title, project_id: null, project_key: null, category: 'triage', created_at: createdAt });
}

describe('groupCaptures', () => {
  const now = new Date(2026, 10, 27, 15, 0);

  it('sorts newest first in today, this week and older', () => {
    const groups = groupCaptures(
      [
        capture('INBOX-1', new Date(2026, 9, 1).toISOString()),
        capture('INBOX-2', new Date(2026, 10, 27, 9).toISOString()),
        capture('INBOX-3', new Date(2026, 10, 24).toISOString()),
      ],
      '',
      now,
    );
    expect(groups.map((g) => [g.group, g.items.map((i) => i.key)])).toEqual([
      ['today', ['INBOX-2']],
      ['week', ['INBOX-3']],
      ['older', ['INBOX-1']],
    ]);
  });

  it('filters on the title and the key', () => {
    const tickets = [capture('INBOX-1', now.toISOString(), 'Night mode'), capture('INBOX-2', now.toISOString(), 'Sound')];
    expect(groupCaptures(tickets, 'night', now)[0]?.items.map((i) => i.key)).toEqual(['INBOX-1']);
    expect(groupCaptures(tickets, 'inbox-2', now)[0]?.items.map((i) => i.key)).toEqual(['INBOX-2']);
    expect(groupOf(new Date(2026, 10, 20).toISOString(), now)).toBe('older');
  });
});

describe('taggedKey', () => {
  it('reads the first project tag', () => {
    expect(taggedKey('Night mode #demo')).toBe('DEMO');
    expect(taggedKey('Fix #1 issue')).toBeNull();
  });

  it('skips a tag that names no project, as the core does', () => {
    expect(taggedKey('Speed #perf #demo', (key) => key === 'DEMO')).toBe('DEMO');
    expect(taggedKey('Speed #perf', (key) => key === 'DEMO')).toBeNull();
    expect(taggedKey('Sort #inbox')).toBeNull();
  });
});

function renderForm(onSaved = vi.fn()) {
  const capture = vi.fn(async (input: { title: string; project?: string }) => fullTicket({ key: input.project ? 'DEMO-1' : 'INBOX-1' }));
  const updateTicket = vi.fn(async (key: string) => fullTicket({ key, type_id: 't-bug' }));
  const { client } = createFakeClient({ capture, updateTicket });
  renderWithApp(<CaptureForm onSaved={onSaved} onClose={() => {}} />, client);
  return { capture, updateTicket, onSaved };
}

describe('CaptureForm', () => {
  it('shows the targeted project and lets the core read the tag from the title', async () => {
    const { capture, onSaved } = renderForm();
    const input = await screen.findByLabelText('Title of the idea');
    fireEvent.change(input, { target: { value: 'Night mode #demo' } });
    await screen.findByText(/Demo app/);
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(capture).toHaveBeenCalledWith({ title: 'Night mode #demo' });
  });

  it('shows the first tag that names a project, past one that names none', async () => {
    renderForm();
    const input = await screen.findByLabelText('Title of the idea');
    fireEvent.change(input, { target: { value: 'Speed #perf #demo' } });
    await screen.findByText(/Demo app/);
    expect(screen.queryByText(/unknown project/)).toBeNull();
  });

  it('captures once when Enter is pressed twice', async () => {
    const { capture, onSaved } = renderForm();
    const input = await screen.findByLabelText('Title of the idea');
    await screen.findByText('Feature');
    fireEvent.change(input, { target: { value: 'Night mode' } });
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(capture).toHaveBeenCalledTimes(1);
  });

  it('applies the type picked with Tab', async () => {
    const { capture, updateTicket } = renderForm();
    const input = await screen.findByLabelText('Title of the idea');
    await screen.findByText('Feature');
    fireEvent.change(input, { target: { value: 'Crash on start' } });
    fireEvent.keyDown(input, { key: 'Tab' });
    expect(screen.getByText('Bug')).toBeTruthy();
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(capture).toHaveBeenCalled());
    await waitFor(() => expect(updateTicket).toHaveBeenCalledWith('INBOX-1', { type: 't-bug' }));
  });
});

describe('CaptureForm on a project with a default type', () => {
  function renderOnBugProject(updateTicket = vi.fn(async (key: string) => fullTicket({ key, type_id: 't-feature' }))) {
    const capture = vi.fn(async () => fullTicket({ key: 'DEMO-7', type_id: 't-bug' }));
    const onSaved = vi.fn();
    const { client } = createFakeClient({
      capture,
      updateTicket,
      listProjects: async () => [{ ...project, default_type_id: 't-bug' }],
    });
    renderWithApp(<CaptureForm onSaved={onSaved} onClose={() => {}} />, client);
    return { capture, updateTicket, onSaved };
  }

  it('shows the default type of the project and captures a Feature picked over it', async () => {
    const { capture, updateTicket } = renderOnBugProject();
    const input = await screen.findByLabelText('Title of the idea');
    fireEvent.change(input, { target: { value: 'Night mode #demo' } });
    await screen.findByText(/Demo app/);
    expect(screen.getByText('Bug')).toBeTruthy();
    fireEvent.keyDown(input, { key: 'Tab' });
    expect(screen.getByText('Feature')).toBeTruthy();
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(capture).toHaveBeenCalled());
    await waitFor(() => expect(updateTicket).toHaveBeenCalledWith('DEMO-7', { type: 't-feature' }));
  });

  it('empties the form once captured, even when the type change fails', async () => {
    const { capture, onSaved } = renderOnBugProject(
      vi.fn(async () => {
        throw new Error('type refused');
      }),
    );
    const input = (await screen.findByLabelText('Title of the idea')) as HTMLInputElement;
    fireEvent.change(input, { target: { value: 'Night mode #demo' } });
    await screen.findByText(/Demo app/);
    fireEvent.keyDown(input, { key: 'Tab' });
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(input.value).toBe('');
    fireEvent.submit(input.closest('form') as HTMLFormElement);
    expect(capture).toHaveBeenCalledTimes(1);
  });
});

describe('InboxView', () => {
  it('keeps the cursor on a capture whose key changes with its project', async () => {
    const now = new Date().toISOString();
    let captures = [capture('INBOX-1', now, 'Night mode'), capture('INBOX-2', '2026-11-01T09:00:00.000Z', 'Sound')];
    const updateTicket = vi.fn(async (key: string) => {
      captures = captures.map((item) => (item.key === key ? { ...item, key: 'DEMO-14', project_id: 'p-demo', project_key: 'DEMO' } : item));
      return fullTicket({ key: 'DEMO-14' });
    });
    const { client } = createFakeClient({
      updateTicket,
      listTickets: async () => ({ items: captures, next_cursor: null, total: captures.length }),
    });
    renderWithApp(<InboxView />, client);
    fireEvent.click(await screen.findByText('Sound'));
    await screen.findAllByText('Demo app');
    fireEvent.keyDown(window, { key: '1' });
    await waitFor(() => expect(updateTicket).toHaveBeenCalledWith('INBOX-2', { project: 'DEMO' }));
    await waitFor(() => expect(document.querySelector('[aria-current="true"]')?.getAttribute('data-ticket-key')).toBe('DEMO-14'));
  });

  it('leaves the picker keys to the open ticket panel', async () => {
    const updateTicket = vi.fn(async (key: string) => fullTicket({ key }));
    const { client } = createFakeClient({
      updateTicket,
      listTickets: async () => ({ items: [capture('INBOX-1', new Date().toISOString(), 'Night mode')], next_cursor: null, total: 1 }),
    });
    renderWithApp(
      <>
        <InboxView />
        <TicketPanel ticketKey="INBOX-1" onClose={() => {}} />
      </>,
      client,
      '/?ticket=INBOX-1',
    );
    await screen.findAllByText('Night mode');
    await screen.findByRole('complementary');
    fireEvent.keyDown(window, { key: 't' });
    expect(await screen.findByRole('dialog')).toBeTruthy();
    expect(updateTicket).not.toHaveBeenCalled();
  });
});
