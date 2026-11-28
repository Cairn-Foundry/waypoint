// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The few things only the desktop shell does: files, backups, the capture window, the CLI path, the
// file dialogs and the browser of the system. Every other module reaches the shell through here.

import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { BackupInfo, ExportResult } from '@waypoint/client';

export interface AppInfo {
  version: string;
  db_path: string;
  cli_path: string | null;
  backups: BackupInfo[];
  human_id: string;
  start_profile: string | null;
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const shell = {
  appInfo: () => invoke<AppInfo>('app_info'),
  /** Links the bundled CLI into the PATH; the caller confirms with the person first. */
  installCli: () => invoke<string>('install_cli'),
  backupNow: () => invoke<BackupInfo>('backup_now'),
  exportMarkdown: (directory: string, project: string | null, includeArchived: boolean) =>
    invoke<ExportResult>('export_markdown', { directory, project, includeArchived }),
  saveConfig: (path: string) => invoke<void>('save_config', { path }),
  loadConfig: (path: string) => invoke<unknown>('load_config', { path }),
  syncNow: () => invoke<void>('sync_now'),
  showCapture: () => invoke<void>('show_capture'),
  hideCapture: () => invoke<void>('hide_capture'),
  setCaptureShortcut: (accelerator: string) => invoke<void>('set_capture_shortcut', { accelerator }),
};

const JSON_FILES = [{ name: 'JSON', extensions: ['json'] }];

/** The file dialogs of the system; each answers null when the person cancels. */
export const dialogs = {
  pickDirectory: async () => {
    const path = await open({ directory: true, multiple: false });
    return typeof path === 'string' ? path : null;
  },
  pickJsonFile: async () => {
    const path = await open({ multiple: false, filters: JSON_FILES });
    return typeof path === 'string' ? path : null;
  },
  pickJsonTarget: (defaultPath: string) => save({ defaultPath, filters: JSON_FILES }),
};

/** In the shell a link opens in the browser of the system, never inside the window of the application. */
export function openInBrowser(event: { preventDefault: () => void }, href: string | null | undefined) {
  if (!href || !isDesktop()) return;
  event.preventDefault();
  void openUrl(href);
}

/** A remote profile as the page knows it: its token stays in the shell. */
export interface ProfileInfo {
  name: string;
  url: string;
}

export const profiles = {
  list: () => invoke<ProfileInfo[]>('list_profiles'),
  /** The shell signs in once and keeps the session; the password is never stored. */
  add: (name: string, url: string, handle: string, password: string) =>
    invoke<ProfileInfo>('add_profile', { name, url, handle, password }),
  remove: (name: string) => invoke<void>('remove_profile', { name }),
};

const PROFILE_KEY = 'waypoint.profile';

/** The profile this window works on; null for the local workspace. */
export function activeProfile(): string | null {
  try {
    return window.localStorage.getItem(PROFILE_KEY);
  } catch {
    return null;
  }
}

/** Switches the workspace of every window: the page starts again on the other client. */
export function switchProfile(name: string | null) {
  try {
    if (name) window.localStorage.setItem(PROFILE_KEY, name);
    else window.localStorage.removeItem(PROFILE_KEY);
  } catch {
    return;
  }
  window.location.reload();
}
