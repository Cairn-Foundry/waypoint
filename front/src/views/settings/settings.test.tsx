// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, screen, waitFor } from '@testing-library/react';
import type { Settings } from '@waypoint/client';
import { describe, expect, it, vi } from 'vitest';

import { SessionContext } from '@/lib/session';
import { configuration, createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';
import { SettingsView } from '@/views/SettingsView';
import { DataSection } from '@/views/settings/DataSection';
import { DorSection } from '@/views/settings/DorSection';
import { keyFromName } from '@/views/settings/FieldDialog';
import { FieldsSection } from '@/views/settings/FieldsSection';
import { GeneralSection } from '@/views/settings/GeneralSection';
import { IntegrationsSection } from '@/views/settings/IntegrationsSection';
import { LabelsSection } from '@/views/settings/LabelsSection';
import { PersonalSection } from '@/views/settings/PersonalSection';
import { SignalsSection } from '@/views/settings/SignalsSection';
import { StatusesSection } from '@/views/settings/StatusesSection';

describe('StatusesSection', () => {
  it('shows the six fixed categories with their statuses', async () => {
    const { client } = createFakeClient();
    renderWithApp(<StatusesSection config={configuration} />, client);
    for (const category of ['triage', 'draft', 'ready', 'in_progress', 'done', 'cancelled']) {
      expect(await screen.findByText(category)).toBeTruthy();
    }
    expect(screen.getByLabelText('Rename In review')).toBeTruthy();
  });

  it('drops a rename on Escape instead of saving it', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<StatusesSection config={configuration} />, client);
    const name = (await screen.findByLabelText('Rename In review')) as HTMLInputElement;
    name.focus();
    fireEvent.change(name, { target: { value: 'Typo' } });
    fireEvent.keyDown(name, { key: 'Escape' });
    await waitFor(() => expect(name.value).toBe('In review'));
    expect(calls.filter(([method]) => method === 'updateStatus')).toEqual([]);
  });

  it('renames a status in place and adds one in its category', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<StatusesSection config={configuration} />, client);
    const name = await screen.findByLabelText('Rename In review');
    fireEvent.change(name, { target: { value: 'Testing' } });
    fireEvent.blur(name);
    await waitFor(() => expect(calls).toContainEqual(['updateStatus', ['s-review', { name: 'Testing' }]]));

    fireEvent.click(screen.getByRole('button', { name: 'Add a status in In progress' }));
    fireEvent.change(screen.getByLabelText('Name of the new status'), { target: { value: 'Waiting' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add' }));
    await waitFor(() => expect(calls.some(([method]) => method === 'createStatus')).toBe(true));
    const created = calls.find(([method]) => method === 'createStatus');
    expect(created?.[1]).toEqual([{ category: 'in_progress', name: 'Waiting' }]);
  });

  it('brings the name back when the core refuses it', async () => {
    const { client } = createFakeClient({
      updateStatus: async () => {
        throw new Error('name taken');
      },
    });
    renderWithApp(<StatusesSection config={configuration} />, client);
    const name = (await screen.findByLabelText('Rename In review')) as HTMLInputElement;
    fireEvent.change(name, { target: { value: 'Done' } });
    fireEvent.blur(name);
    await waitFor(() => expect(name.value).toBe('In review'));
  });

  it('moves a status down inside its category', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<StatusesSection config={configuration} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'Move In progress down' }));
    await waitFor(() => expect(calls).toContainEqual(['moveStatus', ['s-progress', 's-review']]));
  });
});

describe('DorSection', () => {
  it('switches an optional rule and keeps the others', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<DorSection config={configuration} />, client);
    fireEvent.click(await screen.findByRole('switch', { name: 'Attached to a milestone' }));
    await waitFor(() =>
      expect(calls).toContainEqual(['updateSettings', [{ dor: { ...configuration.settings.dor, milestone: !configuration.settings.dor.milestone } }]]),
    );
    expect(screen.getAllByText('Always active')).toHaveLength(2);
  });

  it('keeps the first of two quick switches in the second write, sent after the first', async () => {
    const settled: Array<() => void> = [];
    const updateSettings = vi.fn(() => new Promise<Settings>((resolve) => settled.push(() => resolve(configuration.settings))));
    const { client } = createFakeClient({ updateSettings });
    renderWithApp(<DorSection config={configuration} />, client);
    fireEvent.click(await screen.findByRole('switch', { name: 'Attached to a milestone' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Target repository set' }));
    await waitFor(() => expect(updateSettings).toHaveBeenCalledTimes(1));
    expect(updateSettings).toHaveBeenLastCalledWith({ dor: { ...configuration.settings.dor, milestone: true } });
    settled.shift()?.();
    await waitFor(() => expect(updateSettings).toHaveBeenCalledTimes(2));
    expect(updateSettings).toHaveBeenLastCalledWith({ dor: { ...configuration.settings.dor, milestone: true, repository: false } });
  });
});

describe('FieldsSection', () => {
  it('suggests a snake_case key from the name', () => {
    expect(keyFromName('Story size')).toBe('story_size');
    expect(keyFromName('Échéance client')).toBe('echeance_client');
    expect(keyFromName('2 points')).toBe('points');
  });

  it('creates a select field with its options', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(<FieldsSection config={configuration} />, client);
    fireEvent.click(await screen.findByRole('button', { name: 'New field' }));
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Story size' } });
    expect((screen.getByLabelText('Key') as HTMLInputElement).value).toBe('story_size');
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(calls.some(([method]) => method === 'createCustomField')).toBe(true));
    const [, args] = calls.find(([method]) => method === 'createCustomField') ?? [];
    expect(args).toEqual([
      { key: 'story_size', name: 'Story size', field_type: 'text', type_ids: [], required_for_ready: false, show_on_card: false },
    ]);
  });
});

describe('SettingsView', () => {
  it('lists every section in its navigation', async () => {
    const { client } = createFakeClient();
    renderWithApp(<SettingsView />, client);
    const nav = await screen.findByRole('navigation', { name: 'Settings sections' });
    expect(nav.querySelectorAll('a')).toHaveLength(10);
    expect(await screen.findByRole('heading', { name: 'Statuses' })).toBeTruthy();
  });
});

const remoteMember = { mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: false } as const;

describe('LabelsSection', () => {
  it('lets an admin edit the global labels and shows them read only to a member', async () => {
    const { client } = createFakeClient();
    const { unmount } = renderWithApp(<LabelsSection config={configuration} />, client);
    expect(await screen.findByLabelText('Rename tech-debt')).toBeTruthy();
    expect(screen.getByPlaceholderText('New label')).toBeTruthy();
    unmount();

    renderWithApp(
      <SessionContext.Provider value={remoteMember}>
        <LabelsSection config={configuration} />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByText('tech-debt')).toBeTruthy();
    expect(screen.queryByLabelText('Rename tech-debt')).toBeNull();
    expect(screen.queryByLabelText('Delete tech-debt')).toBeNull();
    expect(screen.queryByPlaceholderText('New label')).toBeNull();
  });
});

describe('GeneralSection', () => {
  it('lets only an admin rename the person', async () => {
    const { client } = createFakeClient();
    const { unmount } = renderWithApp(<GeneralSection config={configuration} />, client);
    expect(await screen.findByLabelText('Display name')).toBeTruthy();
    unmount();

    renderWithApp(
      <SessionContext.Provider value={remoteMember}>
        <GeneralSection config={configuration} />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByText('Sam Example')).toBeTruthy();
    expect(screen.queryByLabelText('Display name')).toBeNull();
  });
});

describe('SignalsSection', () => {
  it('brings the threshold back when the core refuses it', async () => {
    const { client } = createFakeClient({
      updateSettings: async () => {
        throw new Error('out of range');
      },
    });
    renderWithApp(<SignalsSection config={configuration} />, client);
    const days = (await screen.findByLabelText(/A ticket in progress stagnates after/)) as HTMLInputElement;
    fireEvent.change(days, { target: { value: '900' } });
    fireEvent.blur(days);
    await waitFor(() => expect(days.value).toBe('7'));
  });
});

describe('DataSection', () => {
  it('keeps the backups of this machine off a remote profile', async () => {
    const { client } = createFakeClient();
    renderWithApp(
      <SessionContext.Provider value={{ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: true }}>
        <DataSection />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByText('Trash')).toBeTruthy();
    expect(screen.queryByText('Automatic backups')).toBeNull();
  });

  it('shows them on the local workspace', async () => {
    const { client } = createFakeClient();
    renderWithApp(<DataSection />, client);
    expect(await screen.findByText('Automatic backups')).toBeTruthy();
  });
});

describe('IntegrationsSection', () => {
  it('names the remote profile in the MCP command, which would open the local workspace without it', async () => {
    const { client } = createFakeClient();
    renderWithApp(
      <SessionContext.Provider value={{ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: false }}>
        <IntegrationsSection />
      </SessionContext.Provider>,
      client,
    );
    expect(await screen.findByText('waypoint mcp --profile team')).toBeTruthy();
    expect(screen.getByText(/"--profile",\s*"team"/)).toBeTruthy();
  });

  it('shows the plain command on the local workspace', async () => {
    const { client } = createFakeClient();
    renderWithApp(<IntegrationsSection />, client);
    expect(await screen.findByText('waypoint mcp')).toBeTruthy();
  });
});

describe('PersonalSection', () => {
  const member = { mode: 'web', handle: 'alex', isAdmin: false, http: { baseUrl: '' }, signOut: async () => {} } as const;

  it('shows the choices of the caller and lets a member who is not an admin change them', async () => {
    const { client, calls } = createFakeClient();
    renderWithApp(
      <SessionContext.Provider value={member}>
        <PersonalSection />
      </SessionContext.Provider>,
      client,
    );
    const theme = await screen.findByRole('combobox', { name: 'Theme' });
    await waitFor(() => expect(theme.textContent).toBe('Light'));
    expect(screen.getByRole('combobox', { name: 'Language' }).textContent).toBe('English');

    fireEvent.keyDown(theme, { key: 'Enter' });
    fireEvent.keyDown(await screen.findByRole('option', { name: 'Dark' }), { key: 'Enter' });
    await waitFor(() => expect(calls).toContainEqual(['updateMyPreferences', [{ theme: 'dark' }]]));
    expect(calls.some(([method]) => method === 'updateSettings')).toBe(false);
  });

  it('follows the system until the caller chose', async () => {
    const { client } = createFakeClient({ myPreferences: async () => ({ theme: 'system', language: 'system' }) });
    renderWithApp(<PersonalSection />, client);
    const language = await screen.findByRole('combobox', { name: 'Language' });
    await waitFor(() => expect(language.textContent).toBe('System'));
  });
});
