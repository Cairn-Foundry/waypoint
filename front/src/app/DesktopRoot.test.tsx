// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { WaypointError } from '@waypoint/client';
import type { RemoteOptions } from '@waypoint/client/tauri';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type * as ShellModule from '@/lib/shell';
import type { ProfileInfo } from '@/lib/shell';

const shell = vi.hoisted(() => ({
  appInfo: vi.fn(),
  list: vi.fn<() => Promise<ProfileInfo[]>>(),
  add: vi.fn(),
  member: vi.fn(),
  switchProfile: vi.fn(),
  transports: [] as RemoteOptions[],
}));

vi.mock('@/lib/shell', async (original) => ({
  ...(await original<typeof ShellModule>()),
  shell: { appInfo: shell.appInfo },
  profiles: { list: shell.list, add: shell.add, remove: vi.fn(), member: shell.member },
  activeProfile: () => null,
  switchProfile: shell.switchProfile,
}));

vi.mock('@waypoint/client/tauri', () => ({
  tauriTransport: () => ({ call: vi.fn(), subscribe: () => () => undefined }),
  remoteTransport: (_profile: string, options: RemoteOptions) => {
    shell.transports.push(options);
    return { call: vi.fn(), subscribe: () => () => undefined };
  },
}));

// The whole application is not the point here: only which screen the start lands on.
vi.mock('@/app/App', () => ({
  App: ({ session }: { session: { mode: string } }) => <p>workspace {session.mode}</p>,
  queryClient: { clear: vi.fn() },
}));

const { DesktopRoot } = await import('@/app/DesktopRoot');

afterEach(() => {
  vi.clearAllMocks();
  window.sessionStorage.clear();
  shell.transports.length = 0;
});

const TEAM = { name: 'team', url: 'https://waypoint.example.com' };

describe('DesktopRoot', () => {
  it('asks to sign in when the start profile holds only an agent token', async () => {
    shell.appInfo.mockResolvedValue({ start_profile: 'team' });
    shell.list.mockResolvedValue([{ ...TEAM, can_open: false }]);
    render(<DesktopRoot />);
    expect(await screen.findByRole('heading', { name: 'Sign in to team' })).toBeTruthy();
    expect(screen.getByText(/holds an agent token, which opens MCP only/)).toBeTruthy();
    expect(shell.transports).toHaveLength(0);
  });

  it('offers to sign in again when the server ends the session, and signs the same profile in', async () => {
    shell.appInfo.mockResolvedValue({ start_profile: 'team' });
    shell.list.mockResolvedValue([{ ...TEAM, can_open: true }]);
    shell.add.mockResolvedValue({ ...TEAM, can_open: true });
    shell.member.mockResolvedValue({ handle: 'sam', is_admin: false });
    const user = userEvent.setup();
    render(<DesktopRoot />);
    expect(await screen.findByText('workspace remote')).toBeTruthy();

    act(() => shell.transports[0]?.onUnauthorized?.());
    expect(await screen.findByText('The session of this server has ended or was revoked. Sign in again to go on.')).toBeTruthy();
    await user.type(screen.getByLabelText('Handle'), 'sam');
    await user.type(screen.getByLabelText('Password'), 'demo-password');
    await user.click(screen.getByRole('button', { name: 'Sign in' }));

    await waitFor(() => expect(shell.switchProfile).toHaveBeenCalledWith('team'));
    expect(shell.add).toHaveBeenCalledWith('team', 'https://waypoint.example.com', 'sam', 'demo-password');
  });

  it('asks to sign in when the session of the start profile has already ended', async () => {
    shell.appInfo.mockResolvedValue({ start_profile: 'team' });
    shell.list.mockResolvedValue([{ ...TEAM, can_open: true }]);
    shell.member.mockRejectedValue(new WaypointError({ code: 'unauthorized', message: 'this session or token is not valid' }));
    render(<DesktopRoot />);
    expect(await screen.findByText('The session of this server has ended or was revoked. Sign in again to go on.')).toBeTruthy();
    expect(shell.transports).toHaveLength(0);
  });

  it('applies the start profile to the first start only, so a reload keeps a switch', async () => {
    shell.appInfo.mockResolvedValue({ start_profile: 'team' });
    shell.list.mockResolvedValue([{ ...TEAM, can_open: true }]);
    shell.member.mockResolvedValue({ handle: 'sam', is_admin: false });
    const first = render(<DesktopRoot />);
    expect(await screen.findByText('workspace remote')).toBeTruthy();
    first.unmount();
    render(<DesktopRoot />);
    expect(await screen.findByText('workspace desktop')).toBeTruthy();
  });

  it('goes back to the local workspace on request', async () => {
    shell.appInfo.mockResolvedValue({ start_profile: 'team' });
    shell.list.mockResolvedValue([{ ...TEAM, can_open: false }]);
    const user = userEvent.setup();
    render(<DesktopRoot />);
    await user.click(await screen.findByRole('button', { name: 'Back to the local workspace' }));
    expect(shell.switchProfile).toHaveBeenCalledWith(null);
    expect(shell.add).not.toHaveBeenCalled();
  });
});
