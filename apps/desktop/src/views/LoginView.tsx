// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The sign-in to a waypoint-server: the web version sends the handle and the password itself and gets
// an HttpOnly session cookie; the desktop application hands them to the shell, which keeps the
// session of a profile. Either way the page keeps no token.

import { WaypointError } from '@waypoint/client';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Logo } from '@/components/Logo';
import { useAppearance } from '@/components/Preferences';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

export interface LoginViewProps {
  /** Signs in; a rejection is shown under the form. */
  signIn: (handle: string, password: string) => Promise<unknown>;
  onSignedIn: () => void;
  /** The words above the form, the generic sign-in by default. */
  title?: string;
  hint?: string;
  /** A way out under the form, such as going back to the local workspace. */
  secondary?: { label: string; onClick: () => void };
}

export function LoginView({ signIn, onSignedIn, title, hint, secondary }: LoginViewProps) {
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
      await signIn(handle.trim(), password);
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
          <h1 className="m-0 text-lg font-semibold">{title ?? t('login.title')}</h1>
          <p className="m-0 text-[13px] text-muted-foreground">{hint ?? t('login.hint')}</p>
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
        {secondary && (
          <Button type="button" variant="ghost" onClick={secondary.onClick}>
            {secondary.label}
          </Button>
        )}
      </form>
    </main>
  );
}
