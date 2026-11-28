// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Building blocks of the settings sections: a titled card, an inline name, a color swatch, a copy button.

import { Check, Copy } from 'lucide-react';
import { cn } from 'cn';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';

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

/** A name edited in place: saved on Enter or when the field loses the focus, restored on Escape. */
export function InlineName({
  value,
  label,
  onSave,
  className,
  maxLength = 40,
}: {
  value: string;
  label: string;
  onSave: (next: string) => void;
  className?: string;
  maxLength?: number;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    const next = draft.trim();
    if (next && next !== value) onSave(next);
    else setDraft(value);
  };
  return (
    <input
      aria-label={label}
      value={draft}
      maxLength={maxLength}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') event.currentTarget.blur();
        if (event.key === 'Escape') {
          setDraft(value);
          event.currentTarget.blur();
        }
      }}
      className={cn(
        'min-w-0 rounded-md border border-transparent bg-transparent px-1.5 py-0.5 text-[13px] hover:border-border focus:border-ring focus:outline-none',
        className,
      )}
    />
  );
}

/** A color chosen with the system picker; the swatch is the button. */
export function ColorSwatch({ value, label, onChange }: { value: string; label: string; onChange: (color: string) => void }) {
  return (
    <label className="relative inline-grid size-5 shrink-0 cursor-pointer place-items-center rounded-full" title={label}>
      <span aria-hidden="true" className="size-3 rounded-full ring-1 ring-border" style={{ background: value }} />
      <input
        type="color"
        aria-label={label}
        value={value.toLowerCase()}
        onChange={(event) => onChange(event.target.value.toUpperCase())}
        className="absolute inset-0 size-full cursor-pointer opacity-0"
      />
    </label>
  );
}

export function CopyButton({ text, label }: { text: string; label?: string }) {
  const { t } = useTranslation();
  const [isCopied, setCopied] = useState(false);
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      onClick={() => {
        void navigator.clipboard?.writeText(text).then(() => {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1500);
        });
      }}
      aria-label={label}
    >
      {isCopied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
      {isCopied ? t('common.actions.copied') : t('common.actions.copy')}
    </Button>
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

/** How long ago a moment was, in the words of the interface. */
export function useRelativeTime() {
  const { t } = useTranslation();
  return (iso: string | null, now = Date.now()) => {
    if (!iso) return '';
    const minutes = Math.floor((now - Date.parse(iso)) / 60_000);
    if (!Number.isFinite(minutes)) return '';
    if (minutes < 1) return t('common.justNow');
    if (minutes < 60) return t('common.minutesAgo', { count: minutes });
    if (minutes < 60 * 24) return t('common.hoursAgo', { count: Math.floor(minutes / 60) });
    return t('common.daysAgo', { count: Math.floor(minutes / (60 * 24)) });
  };
}
