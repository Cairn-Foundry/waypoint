// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import type { CustomField } from '@waypoint/client';
import { screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { configuration, createFakeClient, human, summary } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';

import { TicketCard } from './TicketCard';

const field = (key: string, fieldType: CustomField['field_type']): CustomField => ({
  id: `f-${key}`,
  key,
  name: key,
  field_type: fieldType,
  options: [],
  type_ids: [],
  required_for_ready: false,
  show_on_card: true,
  position: 'D',
  archived_at: null,
});

describe('TicketCard', () => {
  it('names the person of an actor field and words a checkbox field', async () => {
    const { client } = createFakeClient({
      configuration: async () => ({
        ...configuration,
        custom_fields: [field('reviewer', 'actor'), field('urgent', 'checkbox')],
      }),
    });
    renderWithApp(<TicketCard ticket={summary({ card_fields: { reviewer: human.id, urgent: true } })} />, client);
    expect(await screen.findByText('Sam Example')).toBeTruthy();
    expect(screen.getByTitle('urgent').textContent).toBe('Yes');
    expect(screen.queryByText(human.id)).toBeNull();
  });
});
