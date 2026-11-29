// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { WaypointError } from '@waypoint/client';
import { QueryCache, QueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { describe, expect, it, vi } from 'vitest';

import { errorMessage, showReadError } from '@/lib/errors';

vi.mock('sonner', () => ({ toast: { error: vi.fn() } }));

describe('errorMessage', () => {
  it('reads the message of the core, of a shell command and of anything thrown', () => {
    expect(errorMessage(new WaypointError({ code: 'not_found', message: 'DEMO-9 does not exist' }))).toBe('DEMO-9 does not exist');
    expect(errorMessage({ code: 'internal', message: 'the export folder is read-only' })).toBe('the export folder is read-only');
    expect(errorMessage(new Error('offline'))).toBe('offline');
    expect(errorMessage('refused')).toBe('refused');
  });
});

describe('showReadError', () => {
  it('shows one toast for the reads that fail with the same message', async () => {
    const queryClient = new QueryClient({
      queryCache: new QueryCache({ onError: showReadError }),
      defaultOptions: { queries: { retry: false } },
    });
    const offline = () => Promise.reject(new Error('offline'));
    await Promise.allSettled([
      queryClient.fetchQuery({ queryKey: ['overview'], queryFn: offline }),
      queryClient.fetchQuery({ queryKey: ['projects'], queryFn: offline }),
    ]);
    const calls = vi.mocked(toast.error).mock.calls;
    expect(calls).toHaveLength(2);
    expect(calls.map(([, options]) => options?.id)).toEqual(['read:offline', 'read:offline']);
  });

  it('leaves a ticket or a project that is gone to the screen that says so', async () => {
    vi.mocked(toast.error).mockClear();
    const queryClient = new QueryClient({
      queryCache: new QueryCache({ onError: showReadError }),
      defaultOptions: { queries: { retry: false } },
    });
    const gone = () => Promise.reject(new WaypointError({ code: 'not_found', message: 'DEMO-9 is in the trash' }));
    await Promise.allSettled([
      queryClient.fetchQuery({ queryKey: ['ticket', 'DEMO-9'], queryFn: gone }),
      queryClient.fetchQuery({ queryKey: ['activity', 'DEMO-9'], queryFn: gone }),
      queryClient.fetchQuery({ queryKey: ['project', 'DEMO'], queryFn: gone }),
    ]);
    expect(toast.error).not.toHaveBeenCalled();
    await queryClient.fetchQuery({ queryKey: ['milestones', 'DEMO'], queryFn: gone }).catch(() => {});
    expect(toast.error).toHaveBeenCalledTimes(1);
  });
});
