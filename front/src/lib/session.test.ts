// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { capabilitiesOf } from '@/lib/session';

describe('capabilitiesOf', () => {
  it('gives the files of the machine to the local workspace only', () => {
    expect(capabilitiesOf({ mode: 'desktop' })).toMatchObject({ canUseLocalWorkspace: true, canSwitchProfile: true, signOut: null });
    expect(capabilitiesOf({ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: true })).toMatchObject({
      canUseLocalWorkspace: false,
      canSwitchProfile: true,
      isConfigReadOnly: false,
      webAddress: 'https://waypoint.example.com/',
    });
    expect(capabilitiesOf({ mode: 'desktop' }).webAddress).toBeNull();
    expect(capabilitiesOf({ mode: 'desktop' }).serverHttp).toBeNull();
    expect(capabilitiesOf({ mode: 'desktop' }).mcpProfile).toBeNull();
    expect(capabilitiesOf({ mode: 'remote', profile: 'team', url: 'https://waypoint.example.com', isAdmin: false }).mcpProfile).toBe('team');
  });

  it('keeps the configuration read only for a remote member who is not an admin', () => {
    const remote = { mode: 'remote' as const, profile: 'team', url: 'https://waypoint.example.com' };
    expect(capabilitiesOf({ ...remote, isAdmin: false }).isConfigReadOnly).toBe(true);
    expect(capabilitiesOf({ ...remote, isAdmin: true }).isConfigReadOnly).toBe(false);
  });

  it('signs a web member out and keeps the configuration for admins', () => {
    const signOut = async () => {};
    const web = { mode: 'web' as const, handle: 'sam-example', http: { baseUrl: '' }, signOut };
    expect(capabilitiesOf({ ...web, isAdmin: false })).toEqual({
      canUseLocalWorkspace: false,
      canSwitchProfile: false,
      isConfigReadOnly: true,
      signOut,
      webAddress: `${location.origin}${location.pathname}`,
      serverHttp: { baseUrl: '' },
      mcpProfile: null,
    });
    expect(capabilitiesOf({ ...web, isAdmin: true }).isConfigReadOnly).toBe(false);
  });
});
