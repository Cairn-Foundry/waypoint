// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The sign-in of the web version: a handle and a password against waypoint-server, which answers
// with an HttpOnly session cookie. The token of the answer is not kept by the page.

import { WaypointError } from '@waypoint/client';
import { login, type HttpOptions } from '@waypoint/client/http';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Logo } from '@/components/Logo';
import { useAppearance } from '@/components/Preferences';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

export function LoginView({ http, onSignedIn }: { http: HttpOptions; onSignedIn: () => void }) {
  const { t } = useTranslation();
  // Nobody is signed in yet: the page follows the system, and forgets the choice of whoever signed out.
  useAppearance('system', 'system');
  const [handle, setHandle] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [isSubmitting, setSubmitting] = useState(false);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setSubmitting(true);
    setError(null);
    try {
      await login(http, handle.trim(), password);
      setPassword('');
      onSignedIn();
    } catch (failure) {
      const isUnreachable = !(failure instanceof WaypointError) || failure.code === 'internal';
      setError(isUnreachable ? t('login.unreachable') : failure.message);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <main className="grid min-h-screen place-items-center bg-background px-4">
      <form onSubmit={submit} className="flex w-full max-w-[360px] flex-col gap-5 rounded-xl border bg-card p-7 shadow-sm">
        <div className="flex flex-col items-start gap-3">
          <Logo size={32} />
          <h1 className="m-0 text-lg font-semibold">{t('login.title')}</h1>
          <p className="m-0 text-[13px] text-muted-foreground">{t('login.hint')}</p>
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="login-handle">{t('login.handle')}</Label>
          <Input
            id="login-handle"
            name="username"
            autoComplete="username"
            autoCapitalize="none"
            spellCheck={false}
            required
            autoFocus
            value={handle}
            onChange={(event) => setHandle(event.target.value)}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="login-password">{t('login.password')}</Label>
          <Input
            id="login-password"
            name="password"
            type="password"
            autoComplete="current-password"
            required
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            aria-invalid={error ? true : undefined}
            aria-describedby={error ? 'login-error' : undefined}
          />
        </div>
        {error && (
          <p id="login-error" role="alert" className="m-0 text-[13px] text-late-text">
            {error}
          </p>
        )}
        <Button type="submit" disabled={isSubmitting || !handle.trim() || !password}>
          {isSubmitting ? t('login.submitting') : t('login.submit')}
        </Button>
      </form>
    </main>
  );
}
