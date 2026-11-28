// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { WaypointError } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { errorMessage } from '@/lib/errors';

describe('errorMessage', () => {
  it('reads the message of the core, of a shell command and of anything thrown', () => {
    expect(errorMessage(new WaypointError({ code: 'not_found', message: 'DEMO-9 does not exist' }))).toBe('DEMO-9 does not exist');
    expect(errorMessage({ code: 'internal', message: 'the export folder is read-only' })).toBe('the export folder is read-only');
    expect(errorMessage(new Error('offline'))).toBe('offline');
    expect(errorMessage('refused')).toBe('refused');
  });
});
