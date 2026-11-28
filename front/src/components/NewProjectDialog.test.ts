// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { suggestKey } from '@/components/NewProjectDialog';

describe('suggestKey', () => {
  it('takes the initials of several words, the start of one', () => {
    expect(suggestKey('Sample Kitchen Game')).toBe('SKG');
    expect(suggestKey('Demo')).toBe('DEMO');
    expect(suggestKey('Éditions du jour')).toBe('EDJ');
  });
});
