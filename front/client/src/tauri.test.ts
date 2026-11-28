// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));

const { remoteTransport } = await import('./tauri');
const { WaypointError } = await import('./index');

afterEach(() => {
  invoke.mockReset();
  vi.useRealTimers();
});

describe('remoteTransport', () => {
  it('names the profile and never carries a token', async () => {
    invoke.mockResolvedValue({ ok: true });
    await remoteTransport('team').call('get_ticket', { key: 'DEMO-1' });
    expect(invoke).toHaveBeenCalledWith('remote_rpc', { profile: 'team', method: 'get_ticket', params: { key: 'DEMO-1' } });
  });

  it('turns a refusal of the server into a WaypointError', async () => {
    invoke.mockRejectedValue({ code: 'unauthorized', message: 'the token is revoked' });
    const error = await remoteTransport('team').call('overview', {}).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(WaypointError);
    expect((error as InstanceType<typeof WaypointError>).code).toBe('unauthorized');
  });

  it('reports an ended session, and only that', async () => {
    const onUnauthorized = vi.fn();
    const transport = remoteTransport('team', { onUnauthorized });
    invoke.mockRejectedValueOnce({ code: 'not_found', message: 'no ticket DEMO-9' });
    await transport.call('get_ticket', { key: 'DEMO-9' }).catch(() => undefined);
    expect(onUnauthorized).not.toHaveBeenCalled();
    invoke.mockRejectedValueOnce({ code: 'unauthorized', message: 'this session or token is not valid' });
    await transport.call('overview', {}).catch(() => undefined);
    expect(onUnauthorized).toHaveBeenCalledTimes(1);
  });

  it('polls the activity after the last id it saw and survives a failed tick', async () => {
    vi.useFakeTimers();
    const seen: number[][] = [];
    invoke
      .mockResolvedValueOnce(10) // last_activity_id
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValueOnce([{ id: 11 }, { id: 12 }])
      .mockResolvedValue([]);
    const stop = remoteTransport('team', { pollMs: 100 }).subscribe((events) => seen.push(events.map((e) => e.id)));
    await vi.advanceTimersByTimeAsync(350);
    stop();
    expect(seen).toEqual([[11, 12]]);
    const afters = invoke.mock.calls
      .filter(([, args]) => (args as { method: string }).method === 'activity_since')
      .map(([, args]) => (args as { params: { after: number } }).params.after);
    expect(afters.slice(0, 3)).toEqual([10, 10, 12]);
  });
});
