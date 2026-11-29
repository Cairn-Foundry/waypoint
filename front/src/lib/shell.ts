// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The few things only the desktop shell does: files, backups, the capture window, the CLI path, the
// file dialogs and the browser of the system. Every other module reaches the shell through here.

import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { toWaypointError, type BackupInfo, type ExportResult } from '@waypoint/client';

import { readStored, writeStored } from '@/lib/storage';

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
  // The shell opens the dialog of each file command itself, so the page never names a path to
  // write or read: each answers null (or false) when the person cancels.
  exportMarkdown: (project: string | null, includeArchived: boolean) =>
    invoke<ExportResult | null>('export_markdown', { project, includeArchived }),
  saveConfig: () => invoke<boolean>('save_config'),
  loadConfig: () => invoke<unknown>('load_config'),
  syncNow: () => invoke<void>('sync_now'),
  showCapture: () => invoke<void>('show_capture'),
  hideCapture: () => invoke<void>('hide_capture'),
  setCaptureShortcut: (accelerator: string) => invoke<void>('set_capture_shortcut', { accelerator }),
};

/** The folder dialog of the system, for a path the page only shows; null when the person cancels. */
export const dialogs = {
  pickDirectory: async () => {
    const path = await open({ directory: true, multiple: false });
    return typeof path === 'string' ? path : null;
  },
};

/** The address itself when it is a web one, the only kind a link of the interface opens; null otherwise. */
export function webUrl(url: string | null | undefined): string | null {
  return url && /^https?:\/\//i.test(url) ? url : null;
}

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
  /** False when the profile holds only an agent token, which the server opens to MCP alone. */
  can_open: boolean;
}

export const profiles = {
  list: () => invoke<ProfileInfo[]>('list_profiles'),
  /**
   * The shell signs in once and keeps the session; the password is never stored. Adding under the
   * name of an existing profile signs that one in again. A refusal keeps the code of the server.
   */
  add: (name: string, url: string, handle: string, password: string) =>
    invoke<ProfileInfo>('add_profile', { name, url, handle, password }).catch((error: unknown) => {
      throw toWaypointError(error);
    }),
  remove: (name: string) => invoke<void>('remove_profile', { name }),
  /** The member behind a profile, as the server knows them now: an admin right can change there. */
  member: (name: string) =>
    invoke<{ handle: string; is_admin: boolean }>('profile_member', { profile: name }).catch((error: unknown) => {
      throw toWaypointError(error);
    }),
};

const PROFILE_KEY = 'waypoint.profile';

/** The profile this window works on; null for the local workspace. */
export function activeProfile(): string | null {
  return readStored(PROFILE_KEY);
}

const STARTED_KEY = 'waypoint.started';

/**
 * True on the first start of this window only. `WAYPOINT_PROFILE` picks the workspace of that
 * start; a reload after a switch keeps the switch. Without session storage, every start is a first.
 */
export function isFirstStart(): boolean {
  try {
    if (window.sessionStorage.getItem(STARTED_KEY)) return false;
    window.sessionStorage.setItem(STARTED_KEY, '1');
  } catch {
    // Storage refused: the start profile applies as before.
  }
  return true;
}

/** Switches the workspace of every window: the page starts again on the other client. */
export function switchProfile(name: string | null) {
  // Without storage the restarted page would land on the same workspace: stay instead.
  if (writeStored(PROFILE_KEY, name || null)) window.location.reload();
}
