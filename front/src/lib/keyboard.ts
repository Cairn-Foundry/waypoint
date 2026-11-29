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

/** Whether a dialog, a confirmation, a menu or an open select holds the keyboard: a single-key shortcut of
 * the page behind leaves it alone, as a letter typed there picks an option. */
export function isOverlayOpen(): boolean {
  return !!document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]');
}

let isSequenceOpen = false;

/** Marks the start or the end of a two-key sequence (G then a letter) of the global shortcuts. */
export function setSequencePending(isPending: boolean) {
  isSequenceOpen = isPending;
}

/** Whether this key ends a two-key sequence, which a shortcut of the page must not also take. Listeners
 * run in the order they were added: either the sequence is still open, or its end was already claimed. */
export function isSequenceKey(event: KeyboardEvent): boolean {
  return isSequenceOpen || event.defaultPrevented;
}

/** A control that answers Enter itself (a button, a link, a switch...): a shortcut on Enter leaves it alone. */
export function isOnControl(event: KeyboardEvent): boolean {
  const target = event.target;
  if (!(target instanceof Element)) return false;
  return !!target.closest(
    'button, a[href], summary, [role="button"], [role="link"], [role="switch"], [role="checkbox"], [role="radio"], [role="tab"], [role="option"], [role="menuitem"]',
  );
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
  up: ['↑', 'Up Arrow', 'Up'],
  down: ['↓', 'Down Arrow', 'Down'],
  left: ['←', 'Left Arrow', 'Left'],
  right: ['→', 'Right Arrow', 'Right'],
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

/** The default of the core, for a configuration not loaded yet. */
export const DEFAULT_CAPTURE_SHORTCUT = 'CommandOrControl+Shift+Up';

/** The global capture shortcut of the settings, as the keyboard shows it. */
export function useCaptureShortcut(): string {
  const format = useFormatShortcut();
  const { data } = useConfiguration();
  return format(data?.settings.capture_shortcut ?? DEFAULT_CAPTURE_SHORTCUT);
}

/** The part of a keydown a recorded shortcut reads: physical keys, so the layout of the keyboard never matters. */
export interface RecordedKey {
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export type RecordedShortcut =
  /** A full accelerator, as the shell registers it. */
  | { kind: 'accelerator'; accelerator: string }
  /** Only modifiers so far: the modifiers held, to show while the person goes on. */
  | { kind: 'modifiers'; accelerator: string }
  /** A key alone: a global shortcut needs at least one modifier. */
  | { kind: 'needsModifier' }
  | { kind: 'cancel' }
  | { kind: 'reset' }
  /** Tab alone leaves the field, as everywhere else. */
  | { kind: 'leave' }
  | { kind: 'unsupported' };

const MODIFIER_CODES = /^(Shift|Control|Alt|Meta|OS)(Left|Right)?$/;

// The `event.code` names the shell knows under a shorter or a different name.
const NAMED_CODES: Record<string, string> = {
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
};

const PLAIN_CODES = new Set([
  'Space', 'Enter', 'Tab', 'Backspace', 'Delete', 'Insert', 'Home', 'End', 'PageUp', 'PageDown',
  'Minus', 'Equal', 'BracketLeft', 'BracketRight', 'Backslash', 'Semicolon', 'Quote', 'Backquote',
  'Comma', 'Period', 'Slash',
]);

/** The key of an accelerator for one `event.code`; null for a key the shell cannot register. */
function acceleratorKey(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter?.[1]) return letter[1];
  const digit = /^(?:Digit|Numpad)([0-9])$/.exec(code);
  if (digit?.[1]) return code.startsWith('Numpad') ? `Num${digit[1]}` : digit[1];
  const fn = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (fn) return code;
  return NAMED_CODES[code] ?? (PLAIN_CODES.has(code) ? code : null);
}

/**
 * One keydown of a shortcut being recorded, read as an accelerator of the shell: Command on a Mac
 * and Ctrl elsewhere become `CommandOrControl`, so the setting means the same on every machine.
 */
export function recordShortcut(event: RecordedKey, onMac: boolean = isMac()): RecordedShortcut {
  const modifiers: string[] = [];
  if (onMac ? event.metaKey : event.ctrlKey) modifiers.push('CommandOrControl');
  if (onMac ? event.ctrlKey : event.metaKey) modifiers.push(onMac ? 'Control' : 'Super');
  if (event.altKey) modifiers.push('Alt');
  if (event.shiftKey) modifiers.push('Shift');
  if (MODIFIER_CODES.test(event.code)) return { kind: 'modifiers', accelerator: modifiers.join('+') };
  if (event.code === 'Escape') return { kind: 'cancel' };
  if (modifiers.length === 0) {
    if (event.code === 'Backspace' || event.code === 'Delete') return { kind: 'reset' };
    if (event.code === 'Tab') return { kind: 'leave' };
  }
  const key = acceleratorKey(event.code);
  if (!key) return { kind: 'unsupported' };
  if (modifiers.length === 0) return { kind: 'needsModifier' };
  return { kind: 'accelerator', accelerator: [...modifiers, key].join('+') };
}
