// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { WebRoot } from '@/app/WebRoot';

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('WebRoot', () => {
  it('asks for a sign-in when the server does not know the cookie', async () => {
    const fetch = vi.fn(async () =>
      new Response(JSON.stringify({ code: 'unauthorized', message: 'no session' }), {
        status: 401,
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    vi.stubGlobal('fetch', fetch);
    render(<WebRoot />);
    expect(await screen.findByLabelText('Handle')).toBeTruthy();
    expect(fetch).toHaveBeenCalledWith('/api/auth/me', expect.objectContaining({ method: 'GET', credentials: 'include' }));
  });

  it('says the server is unreachable on a network failure, and tries again on request', async () => {
    const fetch = vi.fn(async () => {
      throw new TypeError('Failed to fetch');
    });
    vi.stubGlobal('fetch', fetch);
    render(<WebRoot />);
    expect(await screen.findByText('The server cannot be reached. Check the connection, then try again.')).toBeTruthy();
    expect(screen.queryByLabelText('Handle')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
  });
});
