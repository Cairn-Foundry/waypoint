// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type * as ShellModule from '@/lib/shell';
import { SessionContext, type Session } from '@/lib/session';
import { createFakeClient, project } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

const pickDirectory = vi.hoisted(() => vi.fn<() => Promise<string | null>>());

vi.mock('@/lib/shell', async (original) => {
  const actual = await original<typeof ShellModule>();
  return { ...actual, dialogs: { ...actual.dialogs, pickDirectory } };
});

const { NewProjectDialog, folderName, repositoriesOf, suggestKey } = await import('@/components/NewProjectDialog');

afterEach(() => {
  vi.clearAllMocks();
});

describe('suggestKey', () => {
  it('takes the initials of several words, the start of one', () => {
    expect(suggestKey('Sample Kitchen Game')).toBe('SKG');
    expect(suggestKey('Demo')).toBe('DEMO');
    expect(suggestKey('Éditions du jour')).toBe('EDJ');
  });
});

describe('repositoriesOf', () => {
  it('keeps the named rows, trimmed, and leaves a blank local path out', () => {
    expect(
      repositoriesOf([
        { id: '1', name: ' app ', remoteUrl: ' https://git.example.com/demo/app.git ', localPath: ' ' },
        { id: '2', name: '', remoteUrl: 'https://git.example.com/demo/lost.git', localPath: '' },
        { id: '3', name: 'docs', remoteUrl: '', localPath: '/home/sam/demo/docs' },
      ]),
    ).toEqual([
      { name: 'app', remote_url: 'https://git.example.com/demo/app.git' },
      { name: 'docs', remote_url: '', local_path: '/home/sam/demo/docs' },
    ]);
  });
});

describe('folderName', () => {
  it('reads the last segment of a Unix or a Windows path', () => {
    expect(folderName('/home/sam/demo/app/')).toBe('app');
    expect(folderName('C:\\Users\\sam\\demo\\api')).toBe('api');
    expect(folderName('')).toBe('');
  });
});

function renderDialog(session: Session = { mode: 'desktop' }) {
  const fake = createFakeClient({ createProject: async () => project });
  renderWithApp(
    <SessionContext.Provider value={session}>
      <NewProjectDialog open onOpenChange={() => {}} />
    </SessionContext.Provider>,
    fake.client,
  );
  return fake;
}

describe('NewProjectDialog', () => {
  it('creates a project with every repository of its rows', async () => {
    const { calls } = renderDialog();
    fireEvent.change(await screen.findByLabelText('Name'), { target: { value: 'Demo' } });
    fireEvent.change(screen.getByLabelText('Name of repository 1'), { target: { value: 'app' } });
    fireEvent.change(screen.getByLabelText('Remote URL of repository 1'), { target: { value: 'https://git.example.com/demo/app.git' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add a repository' }));
    fireEvent.change(screen.getByLabelText('Name of repository 2'), { target: { value: 'api' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add a repository' }));
    fireEvent.change(screen.getByLabelText('Name of repository 3'), { target: { value: 'removed' } });
    fireEvent.click(screen.getByRole('button', { name: 'Remove repository 3' }));
    fireEvent.click(screen.getByRole('button', { name: 'Create the project' }));

    await waitFor(() =>
      expect(calls).toContainEqual([
        'createProject',
        [
          {
            key: 'DEMO',
            name: 'Demo',
            repositories: [
              { name: 'app', remote_url: 'https://git.example.com/demo/app.git' },
              { name: 'api', remote_url: '' },
            ],
          },
        ],
      ]),
    );
  });

  it('picks the local folder through the system dialog and names the repository after it', async () => {
    pickDirectory.mockResolvedValue('/home/sam/demo/app');
    renderDialog();
    fireEvent.click(await screen.findByRole('button', { name: 'Choose the local folder of repository 1' }));
    await waitFor(() => expect((screen.getByLabelText('Local path of repository 1') as HTMLInputElement).value).toBe('/home/sam/demo/app'));
    expect((screen.getByLabelText('Name of repository 1') as HTMLInputElement).value).toBe('app');
  });

  it('keeps the text field alone away from the local workspace', async () => {
    renderDialog({ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: true });
    expect(await screen.findByLabelText('Local path of repository 1')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Choose the local folder/ })).toBeNull();
  });
});
