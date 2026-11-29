// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The workspace of the desktop application: the local one or a remote profile. Switching restarts
// the page on the other client; the password goes to the shell once and the session stays there. A
// profile added for an agent holds a token the server opens to MCP only: it is shown as such, with a
// sign-in that replaces the token with a session.

import { useQueryClient } from '@tanstack/react-query';
import { Check, ChevronsUpDown, Laptop, Server } from 'lucide-react';
import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { showError } from '@/lib/errors';
import { keys, useProfiles } from '@/lib/queries';
import { useSession } from '@/lib/session';
import { profiles, switchProfile, type ProfileInfo } from '@/lib/shell';

export function ProfileSwitcher({ className }: { className?: string }) {
  const { t } = useTranslation();
  const session = useSession();
  const { data: list } = useProfiles();
  const [isManaging, setManaging] = useState(false);
  const [signInTarget, setSignInTarget] = useState<ProfileInfo | null>(null);
  const manage = (target: ProfileInfo | null) => {
    setSignInTarget(target);
    setManaging(true);
  };
  const current = session.mode === 'remote' ? session.profile : null;

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={t('sidebar.switchProfile')}
            title={t('sidebar.switchProfile')}
            className={className ?? 'grid size-[30px] place-items-center rounded-lg hover:bg-card'}
          >
            <ChevronsUpDown size={15} aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="top" align="start" className="min-w-56">
          <DropdownMenuItem onSelect={() => current !== null && switchProfile(null)}>
            <Laptop aria-hidden="true" />
            <span className="flex-1">{t('profiles.local')}</span>
            {current === null && <Check aria-hidden="true" />}
          </DropdownMenuItem>
          {(list ?? []).map((profile) => (
            <DropdownMenuItem
              key={profile.name}
              onSelect={() => {
                if (!profile.can_open) manage(profile);
                else if (current !== profile.name) switchProfile(profile.name);
              }}
            >
              <Server aria-hidden="true" />
              <span className="flex min-w-0 flex-1 flex-col">
                <span>
                  {profile.name}
                  {!profile.can_open && <AgentOnlyBadge />}
                </span>
                <span className="truncate text-[11px] text-muted-foreground">{profile.url}</span>
              </span>
              {current === profile.name && <Check aria-hidden="true" />}
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => manage(null)}>{t('profiles.manage')}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {/* Keyed by its target, the form starts over filled for the profile to sign in. */}
      <ProfilesDialog
        key={signInTarget?.name ?? ''}
        open={isManaging}
        onOpenChange={setManaging}
        current={current}
        signInTarget={signInTarget}
      />
    </>
  );
}

function AgentOnlyBadge() {
  const { t } = useTranslation();
  return <span className="ml-1.5 text-[11px] font-normal text-muted-foreground">({t('profiles.agentOnly')})</span>;
}

function ProfilesDialog({
  open,
  onOpenChange,
  current,
  signInTarget,
}: {
  open: boolean;
  onOpenChange: (isOpen: boolean) => void;
  current: string | null;
  /** A profile to sign in again: the form opens filled with its name and address. */
  signInTarget: ProfileInfo | null;
}) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { data: list } = useProfiles();
  const [name, setName] = useState(signInTarget?.name ?? '');
  const [url, setUrl] = useState(signInTarget?.url ?? 'https://');
  const handleInput = useRef<HTMLInputElement>(null);
  const [handle, setHandle] = useState('');
  const [password, setPassword] = useState('');
  const [isAdding, setAdding] = useState(false);
  const isSignInAgain = (list ?? []).some((profile) => profile.name === name.trim());

  const signInAgain = (profile: ProfileInfo) => {
    setName(profile.name);
    setUrl(profile.url);
    handleInput.current?.focus();
  };

  const add = async (event: React.FormEvent) => {
    event.preventDefault();
    setAdding(true);
    try {
      const added = await profiles.add(name.trim(), url.trim(), handle.trim(), password);
      toast.success(t(isSignInAgain ? 'profiles.signedIn' : 'profiles.added', { name: added.name }));
      setName('');
      setUrl('https://');
      setHandle('');
      setPassword('');
      // The profile in use now holds another session, perhaps of another member: the page starts
      // again on it, or the admin right and the current member shown would stay those of the old one.
      if (added.name === current) switchProfile(current);
      else void queryClient.invalidateQueries({ queryKey: keys.profiles });
    } catch (error) {
      showError(error);
    } finally {
      setAdding(false);
    }
  };

  const remove = async (profile: string) => {
    try {
      await profiles.remove(profile);
      toast.success(t('profiles.removed', { name: profile }));
      if (profile === current) switchProfile(null);
      else void queryClient.invalidateQueries({ queryKey: keys.profiles });
    } catch (error) {
      showError(error);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-[480px]">
        <DialogHeader>
          <DialogTitle>{t('profiles.title')}</DialogTitle>
          <DialogDescription>{t('profiles.hint')}</DialogDescription>
        </DialogHeader>
        {!list || list.length === 0 ? (
          <p className="m-0 text-[13px] text-muted-foreground">{t('profiles.none')}</p>
        ) : (
          <ul className="m-0 flex list-none flex-col divide-y rounded-[10px] border p-0">
            {(list ?? []).map((profile) => (
              <li key={profile.name} className="flex items-center gap-3 px-3 py-2 text-[13px]">
                <Server size={15} className="text-subtle" aria-hidden="true" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="font-medium">
                    {profile.name}
                    {profile.name === current && <span className="ml-1.5 text-xs font-normal text-muted-foreground">({t('profiles.active')})</span>}
                    {!profile.can_open && <AgentOnlyBadge />}
                  </span>
                  <span className="truncate text-xs text-muted-foreground">{profile.url}</span>
                  {!profile.can_open && <span className="text-xs text-muted-foreground">{t('profiles.agentOnlyHint')}</span>}
                </span>
                {!profile.can_open ? (
                  <Button type="button" variant="outline" size="sm" onClick={() => signInAgain(profile)}>
                    {t('profiles.signIn')}
                  </Button>
                ) : profile.name !== current && (
                  <Button type="button" variant="outline" size="sm" onClick={() => switchProfile(profile.name)}>
                    {t('profiles.open')}
                  </Button>
                )}
                <Button type="button" variant="outline" size="sm" onClick={() => void remove(profile.name)}>
                  {t('profiles.remove')}
                </Button>
              </li>
            ))}
          </ul>
        )}
        <form onSubmit={add} className="flex flex-col gap-3 border-t pt-4">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="profile-name">{t('profiles.name')}</Label>
            <Input
              id="profile-name"
              value={name}
              maxLength={40}
              placeholder={t('profiles.namePlaceholder')}
              autoCapitalize="none"
              spellCheck={false}
              onChange={(event) => setName(event.target.value.toLowerCase())}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="profile-url">{t('profiles.url')}</Label>
            <Input id="profile-url" type="url" value={url} spellCheck={false} onChange={(event) => setUrl(event.target.value)} />
          </div>
          <div className="flex gap-3">
            <div className="flex flex-1 flex-col gap-1.5">
              <Label htmlFor="profile-handle">{t('login.handle')}</Label>
              <Input
                id="profile-handle"
                ref={handleInput}
                autoFocus={signInTarget !== null}
                value={handle}
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                onChange={(event) => setHandle(event.target.value)}
              />
            </div>
            <div className="flex flex-1 flex-col gap-1.5">
              <Label htmlFor="profile-password">{t('login.password')}</Label>
              <Input
                id="profile-password"
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
              />
            </div>
          </div>
          <Button type="submit" disabled={isAdding || !name.trim() || !url.trim() || !handle.trim() || !password}>
            {isAdding ? t('profiles.adding') : isSignInAgain ? t('profiles.signIn') : t('profiles.add')}
          </Button>
        </form>
      </DialogContent>
    </Dialog>
  );
}
