// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The transport of a remote profile and of the web version: the rpc door of waypoint-server over
// HTTP, and its activity stream over a WebSocket that reconnects and resumes where it stopped.

import type { Actor, ActivityEvent } from './contract';
import { WaypointError, isErrorBody, type Transport, type Unsubscribe } from './index';

export interface HttpOptions {
  /** The address of the server, e.g. `https://waypoint.example.com`; empty for the same origin. */
  baseUrl: string;
  /** A session or personal access token; without one the session cookie of the browser is used. */
  token?: string;
  /** Replaceable in tests. */
  fetch?: typeof fetch;
  WebSocket?: typeof WebSocket;
  /** Called when the server says the credential is no longer valid. */
  onUnauthorized?: () => void;
}

export interface Session {
  actor: Actor | null;
  handle: string;
  is_admin: boolean;
}

/** Proves to the server that a request comes from this page, not from another site riding the cookie. */
export const CSRF_HEADER = 'X-Waypoint-Request';

function trimmed(baseUrl: string) {
  return baseUrl.replace(/\/+$/, '');
}

function headers(token: string | undefined): Record<string, string> {
  const out: Record<string, string> = { 'Content-Type': 'application/json', [CSRF_HEADER]: '1' };
  if (token) out.Authorization = `Bearer ${token}`;
  return out;
}

/** The JSON of an answer, or `undefined` when it cannot be read or is not JSON (a proxy page, a cut body). */
async function readJson(response: Response): Promise<unknown> {
  try {
    return JSON.parse(await response.text()) as unknown;
  } catch {
    return undefined;
  }
}

async function failure(response: Response): Promise<WaypointError> {
  const body = await readJson(response);
  if (isErrorBody(body)) return new WaypointError(body);
  return new WaypointError({
    code: response.status === 401 ? 'unauthorized' : 'internal',
    message: `the server answered HTTP ${response.status}`,
  });
}

async function request<T>(options: HttpOptions, path: string, init: RequestInit): Promise<T> {
  const run = options.fetch ?? fetch;
  let response: Response;
  try {
    response = await run(`${trimmed(options.baseUrl)}${path}`, { credentials: 'include', ...init });
  } catch (error) {
    throw new WaypointError({ code: 'internal', message: `the server cannot be reached: ${String(error)}` });
  }
  if (!response.ok) {
    if (response.status === 401) options.onUnauthorized?.();
    throw await failure(response);
  }
  if (response.status === 204 || response.status === 202) return undefined as T;
  // A success that is not JSON is an error with a code, like every other failure, never a raw
  // SyntaxError the page cannot place.
  const body = await readJson(response);
  if (body === undefined) {
    throw new WaypointError({ code: 'internal', message: 'the server answered with something that is not JSON' });
  }
  return body as T;
}

/** The WebSocket address of the activity stream, from an http(s) base or the page itself. */
export function eventsUrl(baseUrl: string, after: number | null, location?: { protocol: string; host: string }): string {
  const base = trimmed(baseUrl);
  const origin = base
    ? base.replace(/^http/, 'ws')
    : `${location?.protocol === 'https:' ? 'wss:' : 'ws:'}//${location?.host ?? 'localhost'}`;
  return `${origin}/api/events${after !== null ? `?after=${after}` : ''}`;
}

export function httpTransport(options: HttpOptions): Transport {
  return {
    call(method, params) {
      return request(options, `/api/rpc/${encodeURIComponent(method)}`, {
        method: 'POST',
        headers: headers(options.token),
        body: JSON.stringify(params),
      });
    },
    subscribe(onChange): Unsubscribe {
      const Socket = options.WebSocket ?? WebSocket;
      let socket: WebSocket | null = null;
      let last: number | null = null;
      let delay = 500;
      let timer: ReturnType<typeof setTimeout> | null = null;
      let isClosed = false;

      const retry = () => {
        if (isClosed) return;
        timer = setTimeout(() => void connect(), delay);
        delay = Math.min(delay * 2, 30_000);
      };

      // Each (re)connection first asks the rpc door where the stream stands. It gives the id to resume
      // from when no event came yet, so nothing written during an outage is missed, and a browser
      // cannot read the status of a refused WebSocket: an ended session shows here as a 401.
      const connect = async () => {
        if (isClosed) return;
        try {
          const current = await request<number>(options, '/api/rpc/last_activity_id', {
            method: 'POST',
            headers: headers(options.token),
            body: '{}',
          });
          last ??= current;
        } catch (error) {
          if (error instanceof WaypointError && error.code === 'unauthorized') return;
          retry();
          return;
        }
        if (isClosed) return;
        const location = typeof window !== 'undefined' ? window.location : undefined;
        const url = eventsUrl(options.baseUrl, last, location);
        // A browser cannot set headers on a WebSocket: a token travels in the protocol list instead.
        socket = options.token ? new Socket(url, ['waypoint', `bearer.${options.token}`]) : new Socket(url);
        socket.onopen = () => {
          delay = 500;
        };
        socket.onmessage = (message) => {
          const events = JSON.parse(String(message.data)) as ActivityEvent[];
          const tail = events.at(-1);
          if (tail) last = tail.id;
          onChange(events);
        };
        socket.onclose = () => {
          socket = null;
          retry();
        };
      };

      void connect();
      return () => {
        isClosed = true;
        if (timer) clearTimeout(timer);
        socket?.close();
      };
    },
  };
}

/** Signs in; the session rides the HttpOnly cookie, never the answer a script reads. */
export function login(options: HttpOptions, handle: string, password: string): Promise<Session> {
  return request(options, '/api/auth/login', {
    method: 'POST',
    headers: headers(undefined),
    body: JSON.stringify({ handle, password }),
  });
}

export function logout(options: HttpOptions): Promise<void> {
  return request(options, '/api/auth/logout', { method: 'POST', headers: headers(options.token) });
}

export function me(options: HttpOptions): Promise<Session> {
  return request(options, '/api/auth/me', { method: 'GET', headers: headers(options.token) });
}

/** A personal access token as listed: its secret is shown once, at creation, and never again. */
export interface TokenInfo {
  id: string;
  name: string;
  created_at: string;
  last_used_at: string | null;
}

export function listTokens(options: HttpOptions): Promise<TokenInfo[]> {
  return request(options, '/api/tokens', { method: 'GET', headers: headers(options.token) });
}

export function createToken(options: HttpOptions, name: string): Promise<TokenInfo & { token: string }> {
  return request(options, '/api/tokens', {
    method: 'POST',
    headers: headers(options.token),
    body: JSON.stringify({ name }),
  });
}

export function revokeToken(options: HttpOptions, id: string): Promise<void> {
  return request(options, `/api/tokens/${encodeURIComponent(id)}`, { method: 'DELETE', headers: headers(options.token) });
}
