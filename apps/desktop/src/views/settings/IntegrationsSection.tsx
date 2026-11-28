// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// How to plug an agent: the MCP command for Claude Code, the JSON for other clients, the clients seen.

import { isErrorBody } from '@waypoint/client';
import { Bot } from 'lucide-react';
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
import { errorMessage, useActorActivity } from '@/lib/queries';
import { useSession } from '@/lib/session';
import { shell } from '@/lib/shell';

import { useAppInfo } from './app-info';
import { CopyButton, SettingsSection, useRelativeTime } from './parts';
import { ServerIntegrations } from './ServerIntegrations';

export const MCP_COMMAND = 'claude mcp add waypoint -- waypoint mcp';
export const MCP_JSON = JSON.stringify({ mcpServers: { waypoint: { command: 'waypoint', args: ['mcp'] } } }, null, 2);

export function IntegrationsSection() {
  const { t } = useTranslation();
  const session = useSession();
  const { data: info } = useAppInfo();
  const { data: activity } = useActorActivity();
  const since = useRelativeTime();
  const [isConfirming, setConfirming] = useState(false);
  const install = async () => {
    try {
      const path = await shell.installCli();
      toast.success(t('settings.integrations.installed', { path }));
    } catch (error) {
      toast.error(isErrorBody(error) ? error.message : errorMessage(error));
    }
  };
  const agents = (activity ?? []).filter((entry) => entry.actor.kind === 'agent');

  return (
    <SettingsSection id="integrations" title={t('settings.integrations.title')} hint={session.mode === 'web' ? undefined : t('settings.integrations.worksClosed')}>
      {session.mode === 'web' ? (
        <ServerIntegrations http={session.http} />
      ) : (
        <>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.claudeCode')}</span>
        <div className="flex items-center gap-2">
          <code className="flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs whitespace-nowrap">{MCP_COMMAND}</code>
          <CopyButton text={MCP_COMMAND} />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.otherClients')}</span>
        <div className="flex items-start gap-2">
          <pre className="m-0 flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs">{MCP_JSON}</pre>
          <CopyButton text={MCP_JSON} />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.cliPath')}</span>
        {info?.cli_path ? (
          <>
            <div className="flex items-center gap-2">
              <code className="flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs whitespace-nowrap">{info.cli_path}</code>
              <CopyButton text={info.cli_path} />
              <Button type="button" size="sm" onClick={() => setConfirming(true)}>
                {t('settings.integrations.install')}
              </Button>
            </div>
            <p className="m-0 text-xs text-muted-foreground">{t('settings.integrations.cliHint')}</p>
          </>
        ) : (
          <p className="m-0 text-xs text-muted-foreground">{t('settings.integrations.cliMissing')}</p>
        )}
      </div>
        </>
      )}
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.recentClients')}</span>
        {agents.length === 0 ? (
          <p className="m-0 text-[13px] text-muted-foreground">{t('settings.integrations.noClients')}</p>
        ) : (
          <ul className="m-0 flex list-none flex-col divide-y rounded-[10px] border p-0">
            {agents.map((entry) => (
              <li key={entry.actor.id} className="flex items-center gap-3 px-3 py-2 text-[13px]">
                <Bot size={15} className="text-agent" aria-hidden="true" />
                <span className="flex-1 font-mono text-xs">{entry.actor.handle}</span>
                <span className="text-xs text-subtle">{t('settings.integrations.actions', { count: entry.actions })}</span>
                <span className="w-28 text-right text-xs text-muted-foreground">
                  {entry.last_seen_at ? since(entry.last_seen_at) : t('settings.integrations.never')}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <AlertDialog open={isConfirming} onOpenChange={setConfirming}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('settings.integrations.installTitle')}</AlertDialogTitle>
            <AlertDialogDescription>{t('settings.integrations.installBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                setConfirming(false);
                void install();
              }}
            >
              {t('settings.integrations.install')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </SettingsSection>
  );
}
