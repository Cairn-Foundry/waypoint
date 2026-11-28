// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';

import { configuration, createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';
import { SettingsView } from '@/views/SettingsView';
import { DorSection } from '@/views/settings/DorSection';
import { keyFromName } from '@/views/settings/FieldDialog';
import { FieldsSection } from '@/views/settings/FieldsSection';
import { StatusesSection } from '@/views/settings/StatusesSection';

beforeAll(() => {
  // jsdom lacks what cmdk and Radix measure with.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  Element.prototype.scrollIntoView ??= () => {};
});

afterEach(cleanup);

describe('StatusesSection', () => {
  it('shows the six fixed categories with their statuses', async () => {
    const { client } = createFakeClient();
    renderWithApp(<StatusesSection config={configuration} />, client);
    for (const category of ['triage', 'draft', 'ready', 'in_progress', 'done', 'cancelled']) {
      expect(await screen.findByText(category)).toBeTruthy();
    }
    expect(screen.getByLabelText('Rename In review')).toBeTruthy();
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
    expect(nav.querySelectorAll('a')).toHaveLength(9);
    expect(await screen.findByRole('heading', { name: 'Statuses' })).toBeTruthy();
  });
});
