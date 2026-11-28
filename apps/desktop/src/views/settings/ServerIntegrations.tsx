// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The integrations of the web version: how an agent reaches this server, and the personal access
// tokens of the member. A new token is shown once and kept only in this component's state.

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { createToken, listTokens, revokeToken, type HttpOptions, type TokenInfo } from '@waypoint/client/http';
import { KeyRound } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { errorMessage } from '@/lib/queries';

import { CopyButton, useRelativeTime } from './parts';

const tokensKey = ['tokens'] as const;

function CodeLine({ text }: { text: string }) {
  return (
    <div className="flex items-center gap-2">
      <code className="flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs whitespace-nowrap">{text}</code>
      <CopyButton text={text} />
    </div>
  );
}

/** The commands that connect an MCP client to this server, for the origin the page is served from. */
export function serverCommands(origin: string) {
  return {
    profile: [`waypoint profile add team ${origin}`, 'claude mcp add waypoint-team -- waypoint mcp --profile team'],
    direct: `${origin}/mcp`,
  };
}

export function ServerIntegrations({ http }: { http: HttpOptions }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const since = useRelativeTime();
  const [name, setName] = useState('');
  const [secret, setSecret] = useState<string | null>(null);
  const [revoking, setRevoking] = useState<TokenInfo | null>(null);
  const { data: tokens } = useQuery({ queryKey: tokensKey, queryFn: () => listTokens(http) });
  const commands = serverCommands(window.location.origin);

  const create = useMutation({
    mutationFn: (tokenName: string) => createToken(http, tokenName),
    onSuccess: (created) => {
      setSecret(created.token);
      setName('');
      void queryClient.invalidateQueries({ queryKey: tokensKey });
    },
    onError: (error) => toast.error(errorMessage(error)),
  });
  const revoke = useMutation({
    mutationFn: (id: string) => revokeToken(http, id),
    onSuccess: () => {
      toast.success(t('settings.integrations.server.revoked'));
      void queryClient.invalidateQueries({ queryKey: tokensKey });
    },
    onError: (error) => toast.error(errorMessage(error)),
  });

  return (
    <>
      <p className="m-0 text-[13px] text-muted-foreground">{t('settings.integrations.server.hint')}</p>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.server.profile')}</span>
        {commands.profile.map((line) => (
          <CodeLine key={line} text={line} />
        ))}
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.server.direct')}</span>
        <CodeLine text={commands.direct} />
      </div>

      <div className="flex flex-col gap-2">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.server.tokens')}</span>
        <form
          className="flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (name.trim()) create.mutate(name.trim());
          }}
        >
          <Input
            aria-label={t('settings.integrations.server.tokenName')}
            placeholder={t('settings.integrations.server.tokenPlaceholder')}
            value={name}
            maxLength={80}
            onChange={(event) => setName(event.target.value)}
            className="h-8 flex-1"
          />
          <Button type="submit" size="sm" disabled={!name.trim() || create.isPending}>
            {t('settings.integrations.server.create')}
          </Button>
        </form>
        {secret && (
          <div role="status" className="flex flex-col gap-1.5 rounded-lg border border-ready/40 bg-ready-soft p-3">
            <span className="text-xs font-medium">{t('settings.integrations.server.created')}</span>
            <CodeLine text={secret} />
          </div>
        )}
        {tokens && tokens.length === 0 ? (
          <p className="m-0 text-[13px] text-muted-foreground">{t('settings.integrations.server.noTokens')}</p>
        ) : (
          <ul className="m-0 flex list-none flex-col divide-y rounded-[10px] border p-0">
            {(tokens ?? []).map((token) => (
              <li key={token.id} className="flex items-center gap-3 px-3 py-2 text-[13px]">
                <KeyRound size={15} className="text-subtle" aria-hidden="true" />
                <span className="min-w-0 flex-1 truncate">{token.name}</span>
                <span className="text-xs text-muted-foreground">
                  {t('settings.integrations.server.createdAt', { when: since(token.created_at) })}
                  {' - '}
                  {token.last_used_at
                    ? t('settings.integrations.server.usedAt', { when: since(token.last_used_at) })
                    : t('settings.integrations.server.neverUsed')}
                </span>
                <Button type="button" variant="outline" size="sm" onClick={() => setRevoking(token)}>
                  {t('settings.integrations.server.revoke')}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <AlertDialog open={!!revoking} onOpenChange={(isOpen) => !isOpen && setRevoking(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('settings.integrations.server.revokeTitle', { name: revoking?.name ?? '' })}</AlertDialogTitle>
            <AlertDialogDescription>{t('settings.integrations.server.revokeBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                if (revoking) revoke.mutate(revoking.id);
                setRevoking(null);
              }}
            >
              {t('settings.integrations.server.revoke')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}
