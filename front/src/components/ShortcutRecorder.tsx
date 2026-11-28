// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A field that records a key combination rather than asking the person to spell an accelerator:
// focus it, press the combination, it is saved. Escape cancels, Backspace goes back to the default.

import { cn } from 'cn';
import { useId, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';

import { errorMessage } from '@/lib/errors';
import { isMac, recordShortcut, useFormatShortcut } from '@/lib/keyboard';

export interface ShortcutRecorderProps {
  /** The accelerator saved, `CommandOrControl+Shift+Up` style. */
  value: string;
  /** What Backspace or Delete puts back. */
  defaultValue: string;
  /** Saves a recorded accelerator; a rejection is shown under the field and the value stays. */
  onChange: (accelerator: string) => Promise<void> | void;
  label: string;
  isMacOverride?: boolean;
  className?: string;
}

export function ShortcutRecorder({ value, defaultValue, onChange, label, isMacOverride, className }: ShortcutRecorderProps) {
  const { t } = useTranslation();
  const format = useFormatShortcut();
  const onMac = isMacOverride ?? isMac();
  const [isRecording, setIsRecording] = useState(false);
  const [held, setHeld] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const problemId = useId();

  const stop = () => {
    setIsRecording(false);
    setHeld('');
  };

  const save = async (accelerator: string) => {
    stop();
    if (accelerator === value) return;
    setIsSaving(true);
    try {
      await onChange(accelerator);
    } catch (error) {
      setProblem(t('common.shortcut.refused', { reason: errorMessage(error) }));
    } finally {
      setIsSaving(false);
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (!isRecording) {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        setIsRecording(true);
        setProblem(null);
      }
      return;
    }
    const recorded = recordShortcut(event, onMac);
    if (recorded.kind === 'leave') {
      stop();
      return;
    }
    // While recording, no key reaches the shortcuts of the application or the browser.
    event.preventDefault();
    event.stopPropagation();
    switch (recorded.kind) {
      case 'modifiers':
        setHeld(recorded.accelerator);
        setProblem(null);
        break;
      case 'cancel':
        stop();
        setProblem(null);
        break;
      case 'reset':
        void save(defaultValue);
        break;
      case 'needsModifier':
        setProblem(t('common.shortcut.needsModifier'));
        break;
      case 'unsupported':
        setProblem(t('common.shortcut.unsupported'));
        break;
      case 'accelerator':
        setProblem(null);
        void save(recorded.accelerator);
        break;
    }
  };

  const shown = isRecording ? (held ? format(held, { isMac: onMac }) : t('common.shortcut.recording')) : format(value, { isMac: onMac });

  return (
    <div className={cn('flex flex-col gap-1', className)}>
      <button
        type="button"
        aria-label={`${label}: ${format(value, { isMac: onMac, isSpoken: true })}`}
        aria-describedby={problem ? problemId : undefined}
        aria-pressed={isRecording}
        disabled={isSaving}
        onFocus={() => {
          setIsRecording(true);
          setProblem(null);
        }}
        onClick={() => setIsRecording(true)}
        onBlur={stop}
        onKeyDown={onKeyDown}
        onKeyUp={(event) => {
          if (isRecording) setHeld(modifiersOf(event, onMac));
        }}
        className={cn(
          'flex h-8 w-64 items-center rounded-md border border-input bg-transparent px-3 text-left font-mono text-xs shadow-xs outline-none',
          'focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50',
          isRecording && !held && 'text-muted-foreground',
        )}
      >
        {shown}
      </button>
      {isRecording && <span className="text-xs text-muted-foreground">{t('common.shortcut.hint')}</span>}
      {problem && (
        <span id={problemId} role="alert" className="text-xs text-destructive">
          {problem}
        </span>
      )}
    </div>
  );
}

/** The modifiers still held once a key is released, as an accelerator prefix. */
function modifiersOf(event: KeyboardEvent<HTMLButtonElement>, onMac: boolean): string {
  const recorded = recordShortcut(
    { code: 'ShiftLeft', metaKey: event.metaKey, ctrlKey: event.ctrlKey, altKey: event.altKey, shiftKey: event.shiftKey },
    onMac,
  );
  return recorded.kind === 'modifiers' ? recorded.accelerator : '';
}
