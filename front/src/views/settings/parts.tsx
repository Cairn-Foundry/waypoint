// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Building blocks of the settings sections: a titled card, an inline name, a color swatch, a line of
// code to copy, a labelled row.

import { cn } from 'cn';
import { useEffect, useRef, useState } from 'react';

import { ColorPicker } from '@/components/ColorPicker';
import { CopyButton } from '@/components/CopyButton';
import { Input } from '@/components/ui/input';

export function SettingsSection({
  id,
  title,
  hint,
  actions,
  children,
}: {
  id: string;
  title: string;
  hint?: React.ReactNode;
  actions?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section aria-labelledby={`${id}-h`} className="flex flex-col gap-4 rounded-[14px] border bg-card p-5">
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <h2 id={`${id}-h`} className="m-0 text-[15px] font-semibold">
          {title}
        </h2>
        {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
        {actions && <div className="ml-auto flex items-center gap-2">{actions}</div>}
      </div>
      {children}
    </section>
  );
}

/**
 * A name edited in place: saved on Enter or when the field loses the focus, restored on Escape. It
 * is the shared input; `isBare` hides its frame until hover or focus, for a name inside a row.
 * `onSave` resolves to undefined when the core refused, as `useAction` does: the name comes back.
 */
export function InlineName({
  value,
  label,
  onSave,
  className,
  maxLength = 40,
  isBare = true,
}: {
  value: string;
  label: string;
  onSave: (next: string) => Promise<unknown>;
  className?: string;
  maxLength?: number;
  isBare?: boolean;
}) {
  const [draft, setDraft] = useState(value);
  // Escape blurs before its reset renders: the blur must know the edit was dropped, not read the old draft.
  const isCancelled = useRef(false);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (isCancelled.current) {
      isCancelled.current = false;
      setDraft(value);
      return;
    }
    const next = draft.trim();
    if (next && next !== value) {
      void onSave(next).then((result) => {
        if (result === undefined) setDraft(value);
      });
    } else setDraft(value);
  };
  return (
    <Input
      aria-label={label}
      value={draft}
      maxLength={maxLength}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') event.currentTarget.blur();
        if (event.key === 'Escape') {
          isCancelled.current = true;
          setDraft(value);
          event.currentTarget.blur();
        }
      }}
      className={cn(
        isBare && 'h-7 border-transparent bg-transparent px-1.5 text-[13px] shadow-none hover:border-input dark:bg-transparent',
        className,
      )}
    />
  );
}

/** A color chosen in the in-app picker; the swatch is the button. */
export function ColorSwatch({ value, label, onChange }: { value: string; label: string; onChange: (color: string) => void }) {
  return <ColorPicker value={value} label={label} onChange={onChange} />;
}

/** A command on one line with its copy button, and any action that goes with it. */
export function CodeLine({ text, children }: { text: string; children?: React.ReactNode }) {
  return (
    <div className="flex items-center gap-2">
      <code className="flex-1 overflow-x-auto rounded-lg border bg-muted px-3 py-2 font-mono text-xs whitespace-nowrap">{text}</code>
      <CopyButton text={text} />
      {children}
    </div>
  );
}

/** A labelled row: what the setting is on the left, its control on the right. */
export function SettingRow({ title, hint, children }: { title: string; hint?: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="flex flex-wrap items-center gap-3 border-t pt-3 first:border-t-0 first:pt-0">
      <span className="flex min-w-60 flex-1 flex-col gap-0.5">
        <span className="text-[13px] font-medium">{title}</span>
        {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
      </span>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  );
}
