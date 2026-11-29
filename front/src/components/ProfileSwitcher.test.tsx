// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { SessionContext } from '@/lib/session';
import type * as ShellModule from '@/lib/shell';
import type { ProfileInfo } from '@/lib/shell';

const shell = vi.hoisted(() => ({
  list: vi.fn<() => Promise<ProfileInfo[]>>(),
  add: vi.fn(),
  remove: vi.fn(),
  switchProfile: vi.fn(),
}));

vi.mock('@/lib/shell', async (original) => ({
  ...(await original<typeof ShellModule>()),
  profiles: { list: shell.list, add: shell.add, remove: shell.remove },
  switchProfile: shell.switchProfile,
}));

const { ProfileSwitcher } = await import('@/components/ProfileSwitcher');

afterEach(() => {
  vi.clearAllMocks();
});

function renderSwitcher() {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <ProfileSwitcher />
    </QueryClientProvider>,
  );
}

describe('ProfileSwitcher', () => {
  it('shows a profile that holds an agent token as agent only and signs it in under its name', async () => {
    const agents: ProfileInfo = { name: 'agents', url: 'https://waypoint.example.com', can_open: false };
    shell.list.mockResolvedValue([agents]);
    shell.add.mockResolvedValue({ ...agents, can_open: true });
    const user = userEvent.setup();
    renderSwitcher();

    await user.click(screen.getByRole('button', { name: 'Switch workspace' }));
    const item = await screen.findByRole('menuitem', { name: /agents.*agent only/ });
    await user.click(item);

    // Choosing it opens the sign-in, never the workspace the server would refuse.
    expect(shell.switchProfile).not.toHaveBeenCalled();
    expect(await screen.findByText('Its agent token opens MCP only. Sign in to open it here.')).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>('Name').value).toBe('agents');
    expect(screen.getByLabelText<HTMLInputElement>('Address').value).toBe('https://waypoint.example.com');
    await user.type(screen.getByLabelText('Handle'), 'sam');
    await user.type(screen.getByLabelText('Password'), 'demo-password');
    const submit = screen.getAllByRole('button', { name: 'Sign in' }).find((b) => b.getAttribute('type') === 'submit');
    await user.click(submit!);

    await waitFor(() =>
      expect(shell.add).toHaveBeenCalledWith('agents', 'https://waypoint.example.com', 'sam', 'demo-password'),
    );
  });

  it('starts the page again after signing in anew under the profile in use', async () => {
    const team: ProfileInfo = { name: 'team', url: 'https://waypoint.example.com', can_open: true };
    shell.list.mockResolvedValue([team]);
    shell.add.mockResolvedValue(team);
    const user = userEvent.setup();
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={queryClient}>
        <SessionContext.Provider value={{ mode: 'remote', profile: 'team', url: team.url, isAdmin: true }}>
          <ProfileSwitcher />
        </SessionContext.Provider>
      </QueryClientProvider>,
    );

    await user.click(screen.getByRole('button', { name: 'Switch workspace' }));
    await user.click(await screen.findByRole('menuitem', { name: 'Servers...' }));
    await user.type(await screen.findByLabelText('Name'), 'team');
    await user.clear(screen.getByLabelText('Address'));
    await user.type(screen.getByLabelText('Address'), team.url);
    await user.type(screen.getByLabelText('Handle'), 'alex');
    await user.type(screen.getByLabelText('Password'), 'demo-password');
    const submit = screen.getAllByRole('button').find((b) => b.getAttribute('type') === 'submit');
    await user.click(submit!);

    await waitFor(() => expect(shell.switchProfile).toHaveBeenCalledWith('team'));
  });

  it('opens a session profile directly', async () => {
    shell.list.mockResolvedValue([{ name: 'team', url: 'https://waypoint.example.com', can_open: true }]);
    const user = userEvent.setup();
    renderSwitcher();

    await user.click(screen.getByRole('button', { name: 'Switch workspace' }));
    const item = await screen.findByRole('menuitem', { name: /team/ });
    expect(item.textContent).not.toContain('agent only');
    await user.click(item);
    expect(shell.switchProfile).toHaveBeenCalledWith('team');
  });
});
