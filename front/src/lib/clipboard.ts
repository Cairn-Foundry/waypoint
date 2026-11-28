// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The clipboard and the editing of a text field from a menu: the Clipboard API first, the older
// editing commands of the document when the webview refuses it.

/** A field the edit menu acts on: a text input, a textarea or an editable region. */
export type EditableField = HTMLInputElement | HTMLTextAreaElement | HTMLElement;

const TEXT_INPUTS = new Set(['text', 'search', 'url', 'email', 'tel', 'password', '']);

/** The field under an element, if it holds editable text. */
export function editableFieldOf(target: EventTarget | null): EditableField | null {
  if (!(target instanceof Element)) return null;
  const field = target.closest<HTMLElement>('input, textarea, [contenteditable]');
  if (!field) return null;
  if (field instanceof HTMLInputElement) return TEXT_INPUTS.has(field.type) ? field : null;
  if (field instanceof HTMLTextAreaElement) return field;
  return field.isContentEditable ? field : null;
}

export function isTextControl(field: EditableField): field is HTMLInputElement | HTMLTextAreaElement {
  return field instanceof HTMLInputElement || field instanceof HTMLTextAreaElement;
}

export function isReadOnly(field: EditableField): boolean {
  return isTextControl(field) ? field.readOnly || field.disabled : !field.isContentEditable;
}

/** The text selected inside a field, or in the page when there is no field. */
export function selectedText(field: EditableField | null): string {
  if (field && isTextControl(field)) {
    if (field instanceof HTMLInputElement && field.type === 'password') return '';
    return field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0);
  }
  return globalThis.getSelection?.()?.toString() ?? '';
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // An older webview: a hidden textarea and the copy command.
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.append(area);
    area.select();
    const isCopied = document.execCommand?.('copy') ?? false;
    area.remove();
    return isCopied;
  }
}

/** The text of the clipboard, or null when the webview does not let the page read it. */
export async function readText(): Promise<string | null> {
  try {
    return await navigator.clipboard.readText();
  } catch {
    return null;
  }
}

/**
 * Replaces the selection of the focused field with `text`. The insert command keeps the undo
 * history and fires the input event a controlled field listens to; where it is missing, the value is
 * set through the native setter so React still sees the change.
 */
export function replaceSelection(field: EditableField, text: string): void {
  const command = text === '' ? 'delete' : 'insertText';
  if (document.execCommand?.(command, false, text)) return;
  if (!isTextControl(field)) return;
  const start = field.selectionStart ?? field.value.length;
  const end = field.selectionEnd ?? start;
  const next = field.value.slice(0, start) + text + field.value.slice(end);
  const prototype = field instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
  Object.getOwnPropertyDescriptor(prototype, 'value')?.set?.call(field, next);
  field.setSelectionRange(start + text.length, start + text.length);
  field.dispatchEvent(new Event('input', { bubbles: true }));
}

export function selectAll(field: EditableField): void {
  if (isTextControl(field)) field.select();
  else document.execCommand?.('selectAll');
}
