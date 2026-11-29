// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { afterEach, describe, expect, it, vi } from 'vitest';

import { eventsUrl, httpTransport, login } from './http';
import { WaypointError } from './index';

function answer(status: number, body: unknown) {
  return new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

class FakeSocket {
  static opened: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((message: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  readonly url: string;
  readonly protocols: string[] | undefined;
  isClosed = false;

  constructor(url: string, protocols?: string[]) {
    this.url = url;
    this.protocols = protocols;
    FakeSocket.opened.push(this);
  }

  close() {
    this.isClosed = true;
  }
}

afterEach(() => {
  FakeSocket.opened = [];
  vi.useRealTimers();
});

describe('httpTransport', () => {
  it('posts each call to the rpc door with the CSRF header and the bearer', async () => {
    const fetch = vi.fn(async () => answer(200, { ok: true }));
    const transport = httpTransport({ baseUrl: 'https://waypoint.example.com/', token: 'wpt_demo', fetch });
    await expect(transport.call('get_ticket', { key: 'DEMO-1' })).resolves.toEqual({ ok: true });
    const [url, init] = fetch.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe('https://waypoint.example.com/api/rpc/get_ticket');
    expect(init.method).toBe('POST');
    expect(init.credentials).toBe('include');
    expect(init.body).toBe(JSON.stringify({ key: 'DEMO-1' }));
    expect(init.headers).toMatchObject({ 'X-Waypoint-Request': '1', Authorization: 'Bearer wpt_demo' });
  });

  it('turns a refusal into a WaypointError with the code of the core', async () => {
    const onUnauthorized = vi.fn();
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(answer(409, { code: 'already_claimed', message: 'DEMO-1 is already in progress' }))
      .mockResolvedValueOnce(answer(401, { code: 'unauthorized', message: 'sign in first' }));
    const transport = httpTransport({ baseUrl: '', fetch, onUnauthorized });
    const error = await transport.call('claim_ticket', { key: 'DEMO-1' }).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(WaypointError);
    expect((error as WaypointError).code).toBe('already_claimed');
    await transport.call('overview', {}).catch(() => undefined);
    expect(onUnauthorized).toHaveBeenCalledOnce();
  });

  it('turns an answer that is not JSON into a WaypointError, success or refusal', async () => {
    const html = (status: number) => new Response('<html>sign in to the proxy</html>', { status, headers: { 'Content-Type': 'text/html' } });
    const fetch = vi.fn().mockResolvedValueOnce(html(200)).mockResolvedValueOnce(html(502)).mockResolvedValueOnce(html(401));
    const transport = httpTransport({ baseUrl: 'https://waypoint.example.com', fetch });
    const success = await transport.call('overview', {}).catch((e: unknown) => e);
    expect(success).toBeInstanceOf(WaypointError);
    expect((success as WaypointError).code).toBe('internal');
    expect((success as WaypointError).message).toBe('the server answered with something that is not JSON');
    const refused = await transport.call('overview', {}).catch((e: unknown) => e);
    expect(refused).toBeInstanceOf(WaypointError);
    expect((refused as WaypointError).body).toEqual({ code: 'internal', message: 'the server answered HTTP 502' });
    const signedOut = await transport.call('overview', {}).catch((e: unknown) => e);
    expect((signedOut as WaypointError).code).toBe('unauthorized');
  });

  it('streams events, reconnects and resumes after the last id', async () => {
    vi.useFakeTimers();
    const seen: number[] = [];
    const fetch = vi.fn(async () => answer(200, 3));
    const transport = httpTransport({
      baseUrl: 'https://waypoint.example.com',
      token: 'wps_demo',
      fetch,
      WebSocket: FakeSocket as unknown as typeof WebSocket,
    });
    const stop = transport.subscribe((events) => seen.push(...events.map((e) => e.id)));
    await vi.waitFor(() => expect(FakeSocket.opened).toHaveLength(1));
    const first = FakeSocket.opened[0];
    expect(first?.url).toBe('wss://waypoint.example.com/api/events?after=3');
    expect(first?.protocols).toEqual(['waypoint', 'bearer.wps_demo']);
    first?.onmessage?.({ data: JSON.stringify([{ id: 7, entity_type: 'ticket', entity_id: 't', ticket_id: 't', project_id: null, kind: 'ticket.created' }]) });
    first?.onclose?.();
    await vi.advanceTimersByTimeAsync(600);
    expect(FakeSocket.opened[1]?.url).toBe('wss://waypoint.example.com/api/events?after=7');
    stop();
    expect(FakeSocket.opened[1]?.isClosed).toBe(true);
    expect(seen).toEqual([7]);
  });

  it('resumes from the id read at the start when the socket drops before any event', async () => {
    vi.useFakeTimers();
    const fetch = vi.fn(async () => answer(200, 12));
    const transport = httpTransport({ baseUrl: 'https://waypoint.example.com', fetch, WebSocket: FakeSocket as unknown as typeof WebSocket });
    const stop = transport.subscribe(() => {});
    await vi.waitFor(() => expect(FakeSocket.opened).toHaveLength(1));
    FakeSocket.opened[0]?.onclose?.();
    await vi.advanceTimersByTimeAsync(600);
    expect(FakeSocket.opened[1]?.url).toBe('wss://waypoint.example.com/api/events?after=12');
    stop();
  });

  it('reports an ended session instead of reconnecting forever', async () => {
    vi.useFakeTimers();
    const onUnauthorized = vi.fn();
    const fetch = vi
      .fn()
      .mockResolvedValueOnce(answer(200, 12))
      .mockResolvedValue(answer(401, { code: 'unauthorized', message: 'sign in first' }));
    const transport = httpTransport({ baseUrl: '', fetch, onUnauthorized, WebSocket: FakeSocket as unknown as typeof WebSocket });
    const stop = transport.subscribe(() => {});
    await vi.waitFor(() => expect(FakeSocket.opened).toHaveLength(1));
    FakeSocket.opened[0]?.onclose?.();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(onUnauthorized).toHaveBeenCalledOnce();
    expect(FakeSocket.opened).toHaveLength(1);
    stop();
  });
});

describe('login and eventsUrl', () => {
  it('signs in without a bearer and returns the session', async () => {
    const fetch = vi.fn(async () => answer(200, { handle: 'sam', is_admin: false, actor: null }));
    const session = await login({ baseUrl: 'https://waypoint.example.com', fetch }, 'sam', 'a long password');
    expect(session.handle).toBe('sam');
    const init = (fetch.mock.calls[0] as unknown as [string, RequestInit])[1];
    expect(init.headers).not.toHaveProperty('Authorization');
  });

  it('derives the stream address from the page when the base is empty', () => {
    expect(eventsUrl('', null, { protocol: 'https:', host: 'waypoint.example.com' })).toBe('wss://waypoint.example.com/api/events');
    expect(eventsUrl('http://localhost:8470', 3)).toBe('ws://localhost:8470/api/events?after=3');
  });
});
