// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { createClient, type Transport } from './index';

function recording() {
  const calls: Array<[string, Record<string, unknown>]> = [];
  const transport: Transport = {
    call: async (method, params) => {
      calls.push([method, params]);
      return null;
    },
    subscribe: () => () => {},
  };
  return { calls, client: createClient(transport) };
}

describe('createClient', () => {
  it('names each method as the core does and drops absent options', async () => {
    const { calls, client } = recording();
    await client.setStatus('DEMO-1', 'Ready');
    await client.releaseTicket('DEMO-1');
    await client.updateTicket('DEMO-1', { title: 'New title' });
    expect(calls).toEqual([
      ['set_status', { key: 'DEMO-1', status: 'Ready', force: false }],
      ['release_ticket', { key: 'DEMO-1' }],
      ['update_ticket', { id: 'DEMO-1', patch: { title: 'New title' } }],
    ]);
  });

  it('keeps an explicit null, which clears a value', async () => {
    const { calls, client } = recording();
    await client.moveMilestone('m-1', null);
    expect(calls[0]).toEqual(['move_milestone', { id: 'm-1', after: null }]);
  });
});
