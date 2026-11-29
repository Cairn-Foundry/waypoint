// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import type { CustomField } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { configuration, createFakeClient, fullTicket } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { Properties } from './Properties';

const notes: CustomField = {
  id: 'f-notes',
  key: 'notes',
  name: 'Notes',
  field_type: 'long_text',
  options: [],
  type_ids: [],
  required_for_ready: false,
  show_on_card: false,
  position: 'D',
  archived_at: null,
};

describe('Properties', () => {
  it('keeps the lines of a long text field and saves it on Cmd+Enter', async () => {
    const { client, calls } = createFakeClient({
      configuration: async () => ({ ...configuration, custom_fields: [...configuration.custom_fields, notes] }),
    });
    renderWithApp(<Properties ticket={fullTicket()} onPick={() => {}} />, client);
    const field = await screen.findByLabelText('Notes');
    expect(field.tagName).toBe('TEXTAREA');
    act(() => field.focus());
    fireEvent.change(field, { target: { value: 'First line\nSecond line' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    expect(calls.some(([method]) => method === 'updateTicket')).toBe(false);
    fireEvent.keyDown(field, { key: 'Enter', metaKey: true });
    await waitFor(() =>
      expect(calls).toContainEqual(['updateTicket', ['DEMO-1', { custom_fields: { notes: 'First line\nSecond line' } }]]),
    );
  });
});
