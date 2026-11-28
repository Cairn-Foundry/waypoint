// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A markdown text edited with CodeMirror 6, with a switch to its rendered preview.

import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { markdown } from '@codemirror/lang-markdown';
import { EditorState } from '@codemirror/state';
import { EditorView, keymap, placeholder as placeholderExtension } from '@codemirror/view';
import { cn } from 'cn';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Markdown } from '@/components/Markdown';

const theme = EditorView.theme({
  '&': { fontSize: '13px', backgroundColor: 'transparent', color: 'var(--foreground)' },
  '.cm-content': { fontFamily: 'var(--font-mono)', padding: '8px 0', caretColor: 'var(--foreground)' },
  '.cm-line': { padding: '0 10px' },
  '&.cm-focused': { outline: 'none' },
  '.cm-placeholder': { color: 'var(--muted-foreground)' },
  '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': { backgroundColor: 'var(--ready-soft) !important' },
});

/** The raw CodeMirror editor, uncontrolled: `onChange` reports each edit, `onSubmit` fires on Cmd+Enter. */
export function MarkdownInput({
  value,
  onChange,
  onSubmit,
  label,
  placeholder,
  autoFocus = false,
  minHeight = 160,
}: {
  value: string;
  onChange: (value: string) => void;
  onSubmit?: () => void;
  label: string;
  placeholder?: string;
  autoFocus?: boolean;
  minHeight?: number;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const handlers = useRef({ onChange, onSubmit });
  handlers.current = { onChange, onSubmit };

  useEffect(() => {
    if (!host.current) return;
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          history(),
          keymap.of([
            { key: 'Mod-Enter', run: () => (handlers.current.onSubmit?.(), true) },
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          markdown(),
          EditorView.lineWrapping,
          theme,
          placeholderExtension(placeholder ?? ''),
          EditorView.contentAttributes.of({ 'aria-label': label, 'aria-multiline': 'true' }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) handlers.current.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = editor;
    if (autoFocus) editor.focus();
    return () => editor.destroy();
    // The editor owns its text once mounted; a new `value` from outside resets it in the effect below.
  }, []);

  useEffect(() => {
    const editor = view.current;
    if (editor && editor.state.doc.toString() !== value) {
      editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value } });
    }
  }, [value]);

  return <div ref={host} className="rounded-lg border bg-card" style={{ minHeight }} />;
}

/** Write / Preview switch over a markdown text. */
export function MarkdownField({
  value,
  onChange,
  onSubmit,
  label,
  placeholder,
  autoFocus,
}: {
  value: string;
  onChange: (value: string) => void;
  onSubmit?: () => void;
  label: string;
  placeholder?: string;
  autoFocus?: boolean;
}) {
  const { t } = useTranslation();
  const [isPreview, setPreview] = useState(false);
  const tab = (active: boolean) =>
    cn('rounded-md px-2.5 py-1 text-xs font-medium', active ? 'bg-card shadow-[0_0_0_1px_var(--border)]' : 'text-muted-foreground');
  return (
    <div className="flex flex-col gap-2">
      <div className="flex gap-1 self-start rounded-lg bg-muted p-0.5">
        <button type="button" aria-pressed={!isPreview} className={tab(!isPreview)} onClick={() => setPreview(false)}>
          {t('ticket.write')}
        </button>
        <button type="button" aria-pressed={isPreview} className={tab(isPreview)} onClick={() => setPreview(true)}>
          {t('ticket.preview')}
        </button>
      </div>
      {isPreview ? (
        <div className="min-h-40 rounded-lg border bg-card px-3 py-2">
          {value.trim() ? <Markdown text={value} /> : <p className="text-sm text-muted-foreground">{t('ticket.noDescription')}</p>}
        </div>
      ) : (
        <MarkdownInput
          value={value}
          onChange={onChange}
          label={label}
          {...(onSubmit ? { onSubmit } : {})}
          {...(placeholder ? { placeholder } : {})}
          {...(autoFocus ? { autoFocus } : {})}
        />
      )}
    </div>
  );
}
