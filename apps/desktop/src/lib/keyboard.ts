// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Keyboard helpers: single-key shortcuts never fire while the person types in a field, and a
// shortcut is shown as the keyboard of the machine draws it.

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

export function isMac(): boolean {
  return typeof navigator !== 'undefined' && /mac/i.test(navigator.platform || navigator.userAgent);
}

/** `CommandOrControl+Shift+Space` as the keyboard shows it: `⌘⇧Space` on a Mac, `Ctrl+Shift+Space` elsewhere. */
export function formatShortcut(accelerator: string, spaceWord: string, onMac: boolean = isMac()): string {
  const names: Record<string, [string, string]> = {
    commandorcontrol: ['⌘', 'Ctrl'],
    cmdorctrl: ['⌘', 'Ctrl'],
    command: ['⌘', 'Cmd'],
    cmd: ['⌘', 'Cmd'],
    control: ['⌃', 'Ctrl'],
    ctrl: ['⌃', 'Ctrl'],
    shift: ['⇧', 'Shift'],
    alt: ['⌥', 'Alt'],
    option: ['⌥', 'Alt'],
    space: [spaceWord, spaceWord],
  };
  const parts = accelerator
    .split('+')
    .filter(Boolean)
    .map((part) => {
      const known = names[part.toLowerCase()];
      return known ? known[onMac ? 0 : 1] : part.length === 1 ? part.toUpperCase() : part;
    });
  return onMac ? parts.join('') : parts.join('+');
}
