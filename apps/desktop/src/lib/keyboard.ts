// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Keyboard helpers: single-key shortcuts never fire while the person types in a field.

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
