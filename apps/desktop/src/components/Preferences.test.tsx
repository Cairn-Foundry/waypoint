// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { Preferences } from '@/components/Preferences';
import i18n from '@/i18n';
import { createFakeClient } from '@/test/fake-client';
import { renderWithApp } from '@/test/render';
import { LoginView } from '@/views/LoginView';

describe('Preferences', () => {
  afterEach(async () => {
    document.documentElement.classList.remove('dark');
    await i18n.changeLanguage('en');
  });

  it('applies the theme and the language of the caller', async () => {
    const { client } = createFakeClient({ myPreferences: async () => ({ theme: 'dark', language: 'fr' }) });
    renderWithApp(<Preferences />, client);
    await waitFor(() => expect(document.documentElement.classList.contains('dark')).toBe(true));
    await waitFor(() => expect(document.documentElement.lang).toBe('fr'));
  });

  it('lets the sign-in screen follow the system, whatever the last member chose', async () => {
    document.documentElement.classList.add('dark');
    await i18n.changeLanguage('fr');
    const { client } = createFakeClient();
    renderWithApp(<LoginView signIn={async () => undefined} onSignedIn={() => {}} />, client);
    await waitFor(() => expect(document.documentElement.classList.contains('dark')).toBe(false));
    expect(document.documentElement.lang).toBe('en');
  });
});
