// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A color chosen in a popover drawn by the application, never the picker of the system: a set of
// swatches and a hex code for any other. Colors travel as uppercase `#RRGGBB`.

import { cn } from 'cn';
import { Check } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';

export const SWATCHES = [
  '#71717A', '#A1A1AA', '#DC2626', '#E11D48', '#DB2777', '#A855F7', '#7C3AED', '#2563EB',
  '#0EA5E9', '#0D9488', '#059669', '#16A34A', '#65A30D', '#F59E0B', '#EA580C', '#18181B',
];

const HEX = /^#?([0-9a-f]{6})$/i;

/** `#RRGGBB` from what the person typed, or null while it is not a color yet. */
export function parseHex(text: string): string | null {
  const match = HEX.exec(text.trim());
  return match ? `#${match[1]!.toUpperCase()}` : null;
}

export function ColorPicker({
  id,
  value,
  label,
  onChange,
  className,
  children,
}: {
  id?: string;
  value: string;
  label: string;
  onChange: (color: string) => void;
  /** The trigger; the current swatch by default. */
  className?: string;
  children?: React.ReactNode;
}) {
  const { t } = useTranslation();
  const [isOpen, setOpen] = useState(false);
  const [hex, setHex] = useState(value);
  useEffect(() => setHex(value), [value, isOpen]);
  const current = value.toUpperCase();

  const pick = (color: string) => {
    if (color !== current) onChange(color);
  };

  return (
    <Popover open={isOpen} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          id={id}
          type="button"
          aria-label={label}
          title={label}
          className={cn('inline-grid size-5 shrink-0 place-items-center rounded-full', className)}
        >
          {children ?? <span aria-hidden="true" className="size-3 rounded-full ring-1 ring-border" style={{ background: value }} />}
        </button>
      </PopoverTrigger>
      <PopoverContent className="flex w-auto flex-col gap-3 p-3" align="start">
        <div role="radiogroup" aria-label={t('common.color.pick')} className="grid grid-cols-8 gap-1.5">
          {SWATCHES.map((color) => {
            const isOn = color === current;
            return (
              <button
                key={color}
                type="button"
                role="radio"
                aria-checked={isOn}
                aria-label={color}
                title={color}
                onClick={() => {
                  pick(color);
                  setOpen(false);
                }}
                className={cn('grid size-6 place-items-center rounded-full ring-offset-2 ring-offset-popover', isOn && 'ring-2 ring-ring')}
                style={{ background: color }}
              >
                {isOn && <Check size={12} aria-hidden="true" className="text-white mix-blend-difference" />}
              </button>
            );
          })}
        </div>
        <form
          className="flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            // The popover is portaled out of the DOM, not out of the React tree: its submit would
            // still bubble to a form the picker sits in (a new label, a type) and save it.
            event.stopPropagation();
            const color = parseHex(hex);
            if (color) {
              pick(color);
              setOpen(false);
            }
          }}
        >
          <span aria-hidden="true" className="size-6 shrink-0 rounded-full ring-1 ring-border" style={{ background: parseHex(hex) ?? value }} />
          <Input
            aria-label={t('common.color.hex')}
            aria-invalid={parseHex(hex) === null || undefined}
            value={hex}
            maxLength={7}
            className="h-8 w-28 font-mono text-xs"
            onChange={(event) => {
              setHex(event.target.value);
              const color = parseHex(event.target.value);
              if (color) pick(color);
            }}
          />
        </form>
      </PopoverContent>
    </Popover>
  );
}
