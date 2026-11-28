// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Keyboard helpers: single-key shortcuts never fire while the person types in a field, and a
// shortcut is shown as the keyboard of the machine draws it.

import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';

import { useConfiguration } from '@/lib/queries';

export function isTyping(event: KeyboardEvent): boolean {
  const target = event.target;
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable || !!target.closest('.cm-editor');
}

/**
 * J / K / Enter over a list of ticket keys: moves a cursor and opens the ticket under it.
 * Returns the key under the cursor.
 */
export function moveCursor(keys: string[], current: string | null, step: 1 | -1): string | null {
  if (keys.length === 0) return null;
  const index = current ? keys.indexOf(current) : -1;
  const next = index === -1 ? (step === 1 ? 0 : keys.length - 1) : Math.min(keys.length - 1, Math.max(0, index + step));
  return keys[next] ?? null;
}

/** What the platform is read from: a `navigator`, or a stand-in in the tests. */
export interface PlatformSource {
  userAgentData?: { platform?: string };
  platform?: string;
  userAgent?: string;
}

/** Whether the machine is an Apple one, whose keyboard has Command and Option instead of Ctrl and Alt. */
export function isMac(source: PlatformSource | undefined = globalThis.navigator): boolean {
  if (!source) return false;
  const platform = source.userAgentData?.platform || source.platform || source.userAgent || '';
  return /mac|iphone|ipad/i.test(platform);
}

// Each key as a Mac draws it, as a Mac names it aloud, and as Windows and Linux name it.
const KEY_NAMES: Record<string, [string, string, string]> = {
  commandorcontrol: ['⌘', 'Command', 'Ctrl'],
  cmdorctrl: ['⌘', 'Command', 'Ctrl'],
  command: ['⌘', 'Command', 'Super'],
  cmd: ['⌘', 'Command', 'Super'],
  super: ['⌘', 'Command', 'Super'],
  meta: ['⌘', 'Command', 'Super'],
  control: ['⌃', 'Control', 'Ctrl'],
  ctrl: ['⌃', 'Control', 'Ctrl'],
  shift: ['⇧', 'Shift', 'Shift'],
  alt: ['⌥', 'Option', 'Alt'],
  option: ['⌥', 'Option', 'Alt'],
  enter: ['↵', 'Return', 'Enter'],
  return: ['↵', 'Return', 'Enter'],
  delete: ['⌫', 'Delete', 'Del'],
  backspace: ['⌫', 'Delete', 'Backspace'],
};

export interface ShortcutOptions {
  /** The word for the space bar, in the language of the interface. */
  space?: string;
  isMac?: boolean;
  /** Words rather than symbols, for an aria label or a title. */
  isSpoken?: boolean;
}

/**
 * An accelerator as the keyboard of the machine shows it: `CommandOrControl+Shift+Space` is
 * `⌘⇧Space` on a Mac (`Command+Shift+Space` spoken), `Ctrl+Shift+Space` on Windows and Linux.
 */
export function formatShortcut(accelerator: string, options: ShortcutOptions = {}): string {
  const { space = 'Space', isMac: onMac = isMac(), isSpoken = false } = options;
  const column = onMac ? (isSpoken ? 1 : 0) : 2;
  const parts = accelerator
    .split('+')
    .filter(Boolean)
    .map((part) => {
      const lower = part.toLowerCase();
      if (lower === 'space') return space;
      const known = KEY_NAMES[lower];
      return known ? known[column] : part.length === 1 ? part.toUpperCase() : part;
    });
  return onMac && !isSpoken ? parts.join('') : parts.join('+');
}

/** `formatShortcut` with the word for the space bar of the interface language. */
export function useFormatShortcut(): (accelerator: string, options?: Omit<ShortcutOptions, 'space'>) => string {
  const { t } = useTranslation();
  const space = t('common.keys.space');
  return useCallback((accelerator, options) => formatShortcut(accelerator, { ...options, space }), [space]);
}

const DEFAULT_CAPTURE_SHORTCUT = 'CommandOrControl+Shift+Space';

/** The global capture shortcut of the settings, as the keyboard shows it. */
export function useCaptureShortcut(): string {
  const format = useFormatShortcut();
  const { data } = useConfiguration();
  return format(data?.settings.capture_shortcut ?? DEFAULT_CAPTURE_SHORTCUT);
}
