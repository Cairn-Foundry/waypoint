// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The data of the workspace: markdown export, portable configuration, backups, trash.

import { useQueryClient } from '@tanstack/react-query';
import { Link } from '@tanstack/react-router';
import { open, save } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { Button } from '@/components/ui/button';
import { errorMessage } from '@/lib/queries';
import { useSession } from '@/lib/session';
import { shell } from '@/lib/shell';

import { appInfoKey, useAppInfo } from './app-info';
import { SettingRow, SettingsSection } from './parts';

export function DataSection() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const { data: info } = useAppInfo();
  // The files, backups and export act on the local workspace: not on a server.
  const canUseFiles = useSession().mode === 'desktop';

  const guarded = async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (error) {
      toast.error(errorMessage(error));
    }
  };

  const exportMarkdown = () =>
    guarded(async () => {
      const directory = await open({ directory: true, multiple: false });
      if (typeof directory !== 'string') return;
      const result = await shell.exportMarkdown(directory, null, false);
      toast.success(t('settings.data.exported', { count: result.files, directory: result.directory }));
    });

  const exportConfig = () =>
    guarded(async () => {
      const path = await save({ defaultPath: 'waypoint.config.json', filters: [{ name: 'JSON', extensions: ['json'] }] });
      if (!path) return;
      await shell.saveConfig(path);
      toast.success(t('settings.data.configSaved'));
    });

  const importConfig = () =>
    guarded(async () => {
      const path = await open({ multiple: false, filters: [{ name: 'JSON', extensions: ['json'] }] });
      if (typeof path !== 'string') return;
      await shell.loadConfig(path);
      await queryClient.invalidateQueries();
      toast.success(t('settings.data.configImported'));
    });

  const backupNow = () =>
    guarded(async () => {
      await shell.backupNow();
      await queryClient.invalidateQueries({ queryKey: appInfoKey });
      toast.success(t('settings.data.backedUp'));
    });

  const backups = info?.backups ?? [];
  const desktopOnly = canUseFiles ? undefined : t('settings.data.desktopOnly');

  return (
    <SettingsSection id="data" title={t('settings.sections.data')}>
      <SettingRow title={t('settings.data.export')} hint={t('settings.data.exportHint')}>
        <Button type="button" variant="outline" size="sm" disabled={!canUseFiles} title={desktopOnly} onClick={() => void exportMarkdown()}>
          {t('settings.data.exportAction')}
        </Button>
      </SettingRow>
      <SettingRow title={t('settings.data.config')} hint={<span className="font-mono">waypoint.config.json</span>}>
        <Button type="button" variant="outline" size="sm" disabled={!canUseFiles} title={desktopOnly} onClick={() => void importConfig()}>
          {t('settings.data.importAction')}
        </Button>
        <Button type="button" variant="outline" size="sm" disabled={!canUseFiles} title={desktopOnly} onClick={() => void exportConfig()}>
          {t('settings.data.exportConfigAction')}
        </Button>
      </SettingRow>
      <SettingRow
        title={t('settings.data.backups')}
        hint={backups.length > 0 ? t('settings.data.backupsHint', { count: backups.length }) : t('settings.data.noBackup')}
      >
        <Button type="button" variant="outline" size="sm" disabled={!canUseFiles} title={desktopOnly} onClick={() => void backupNow()}>
          {t('settings.data.backupNow')}
        </Button>
      </SettingRow>
      {backups.length > 0 && (
        <ul className="m-0 -mt-1 flex list-none flex-col gap-1 p-0 font-mono text-[11px] text-muted-foreground">
          {backups.map((backup) => (
            <li key={backup.path} className="flex gap-3">
              <span>{backup.created_at}</span>
              <span>{Math.max(1, Math.round(backup.size_bytes / 1024))} KB</span>
            </li>
          ))}
        </ul>
      )}
      <p className="m-0 text-xs text-muted-foreground">{t('settings.data.restoreHint')}</p>
      {info && (
        <SettingRow title={t('settings.data.database')}>
          <code className="rounded-md bg-muted px-2 py-1 font-mono text-[11px] break-all">{info.db_path}</code>
        </SettingRow>
      )}
      <SettingRow title={t('settings.data.trash')} hint={t('settings.data.trashHint')}>
        <Button asChild variant="outline" size="sm">
          <Link to="/trash">{t('settings.data.openTrash')}</Link>
        </Button>
      </SettingRow>
    </SettingsSection>
  );
}
