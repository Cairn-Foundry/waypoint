// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The bar of keyboard hints of a view, always pinned at the bottom of the content area: the layout
// keeps a slot there, and the view sends its hints into it.

import { createContext, useContext } from 'react';
import { createPortal } from 'react-dom';

import { Kbd } from '@/components/bits';

export interface KeyHint {
  /** The keys, each drawn as its own key cap. */
  keys: string[];
  label: string;
}

export const KeyHintsSlot = createContext<HTMLElement | null>(null);

export function KeyHints({ hints, label }: { hints: KeyHint[]; label: string }) {
  const slot = useContext(KeyHintsSlot);
  const bar = (
    <div
      role="note"
      aria-label={label}
      className="flex shrink-0 flex-wrap items-center gap-x-5 gap-y-1 border-t border-line bg-background px-6 py-2 text-xs text-muted-foreground"
    >
      {hints.map((hint) => (
        <span key={hint.label} className="flex items-center gap-1.5">
          {hint.keys.map((key) => (
            <Kbd key={key}>{key}</Kbd>
          ))}
          <span>{hint.label}</span>
        </span>
      ))}
    </div>
  );
  // Outside the layout (a test, a bare page) the bar stays where the view put it.
  return slot ? createPortal(bar, slot) : bar;
}
