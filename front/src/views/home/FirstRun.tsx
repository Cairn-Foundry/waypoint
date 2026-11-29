// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The first screen of an empty workspace: create a project, plug the MCP in, learn the capture.

import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { Kbd } from '@/components/bits';
import { CopyButton } from '@/components/CopyButton';
import { Logo } from '@/components/Logo';
import { NewProjectDialog } from '@/components/NewProjectDialog';
import { Button } from '@/components/ui/button';
import { showError } from '@/lib/errors';
import { useCaptureShortcut } from '@/lib/keyboard';
import { mcpCommand } from '@/lib/integrations';
import { useCapabilities } from '@/lib/session';
import { shell } from '@/lib/shell';

function CopyCommand({ command }: { command: string }) {
  return (
    <div className="flex items-center gap-2 rounded-lg border bg-background py-1.5 pr-1.5 pl-3">
      <code className="min-w-0 flex-1 truncate font-mono text-[12.5px]">{command}</code>
      <CopyButton text={command} />
    </div>
  );
}

function Step({ number, title, children }: { number: number; title: string; children: React.ReactNode }) {
  return (
    <li className="flex gap-4 rounded-xl border bg-card p-5">
      <span className="grid size-7 shrink-0 place-items-center rounded-full bg-foreground text-[13px] font-semibold text-background">
        {number}
      </span>
      <div className="flex min-w-0 flex-1 flex-col gap-2.5">
        <h2 className="m-0 text-[15px] font-semibold">{title}</h2>
        {children}
      </div>
    </li>
  );
}

export function FirstRun() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const shortcut = useCaptureShortcut();
  const [isCreating, setCreating] = useState(false);
  const { canUseLocalWorkspace, mcpProfile } = useCapabilities();

  const importConfig = async () => {
    try {
      if ((await shell.loadConfig()) === null) return;
      void queryClient.invalidateQueries();
      toast.success(t('home.firstRun.imported'));
    } catch (error) {
      showError(error);
    }
  };

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-6 px-8 py-14">
      <header className="flex flex-col gap-3">
        <Logo size={40} />
        <h1 className="m-0 text-2xl font-semibold tracking-tight">{t('home.firstRun.title')}</h1>
        <p className="m-0 text-sm leading-relaxed text-muted-foreground">{t('home.firstRun.intro')}</p>
      </header>
      <ol className="m-0 flex list-none flex-col gap-3 p-0">
        <Step number={1} title={t('home.firstRun.step1Title')}>
          <p className="m-0 text-[13px] text-muted-foreground">{t('home.firstRun.step1Body')}</p>
          <div className="flex flex-wrap gap-2">
            <Button size="sm" onClick={() => setCreating(true)}>
              {t('home.firstRun.createProject')}
            </Button>
            {canUseLocalWorkspace && (
              <Button size="sm" variant="outline" onClick={() => void importConfig()}>
                {t('home.firstRun.importConfig')}
              </Button>
            )}
          </div>
        </Step>
        <Step number={2} title={t('home.firstRun.step2Title')}>
          <p className="m-0 text-[13px] text-muted-foreground">{t('home.firstRun.step2Body')}</p>
          <CopyCommand command={mcpCommand(mcpProfile)} />
        </Step>
        <Step number={3} title={t('home.firstRun.step3Title')}>
          <p className="m-0 text-[13px] text-muted-foreground">
            {t('home.firstRun.step3Body', { shortcut })} <Kbd>{shortcut}</Kbd>
          </p>
        </Step>
      </ol>
      <p className="m-0 text-[13px] leading-relaxed text-muted-foreground">{t('home.firstRun.then')}</p>
      <NewProjectDialog open={isCreating} onOpenChange={setCreating} />
    </div>
  );
}
