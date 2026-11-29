// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// How to plug an agent: the command any MCP client runs, the same as JSON, the clients seen.

import { Bot } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { ConfirmDialog } from '@/components/ConfirmDialog';
import { CopyButton } from '@/components/CopyButton';
import { Button } from '@/components/ui/button';
import { relativeTime } from '@/lib/dates';
import { showError } from '@/lib/errors';
import { mcpCommand, mcpJson } from '@/lib/integrations';
import { useActorActivity, useAppInfo } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';
import { shell } from '@/lib/shell';

import { CodeLine, SettingsSection } from './parts';
import { ServerIntegrations } from './ServerIntegrations';

export function IntegrationsSection() {
  const { t } = useTranslation();
  const { serverHttp, mcpProfile } = useCapabilities();
  const json = mcpJson(mcpProfile);
  const { data: info } = useAppInfo();
  const { data: activity } = useActorActivity();
  const [isConfirming, setConfirming] = useState(false);
  const install = async () => {
    try {
      const path = await shell.installCli();
      toast.success(t('settings.integrations.installed', { path }));
    } catch (error) {
      showError(error);
    }
  };
  const agents = (activity ?? []).filter((entry) => entry.actor.kind === 'agent');

  return (
    <SettingsSection id="integrations" title={t('settings.integrations.title')} hint={
        serverHttp
          ? undefined
          : mcpProfile
            ? t('settings.integrations.worksClosedRemote', { profile: mcpProfile })
            : t('settings.integrations.worksClosed')
      }>
      {serverHttp ? (
        <ServerIntegrations http={serverHttp} />
      ) : (
        <>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.command')}</span>
        <CodeLine text={mcpCommand(mcpProfile)} />
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.json')}</span>
        <div className="flex items-start gap-2">
          <pre className="m-0 flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs">{json}</pre>
          <CopyButton text={json} />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium text-muted-foreground">{t('settings.integrations.cliPath')}</span>
        {info?.cli_path ? (
          <>
            <CodeLine text={info.cli_path}>
              <Button type="button" size="sm" onClick={() => setConfirming(true)}>
                {t('settings.integrations.install')}
              </Button>
            </CodeLine>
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
                  {entry.last_seen_at ? relativeTime(entry.last_seen_at, t) : t('settings.integrations.never')}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <ConfirmDialog
        open={isConfirming}
        onOpenChange={setConfirming}
        title={t('settings.integrations.installTitle')}
        description={t('settings.integrations.installBody')}
        confirmLabel={t('settings.integrations.install')}
        onConfirm={() => {
          setConfirming(false);
          void install();
        }}
      />
    </SettingsSection>
  );
}
