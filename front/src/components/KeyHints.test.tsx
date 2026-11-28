// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { render, screen } from '@testing-library/react';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';

import { KeyHints, KeyHintsSlot } from '@/components/KeyHints';

const hints = [
  { keys: ['J', 'K'], label: 'move' },
  { keys: ['E'], label: 'rename' },
];

function Frame() {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  return (
    <>
      <main>
        <KeyHintsSlot.Provider value={slot}>
          <section aria-label="view">
            <KeyHints label="Keyboard shortcuts" hints={hints} />
          </section>
        </KeyHintsSlot.Provider>
      </main>
      <div data-testid="slot" ref={setSlot} />
    </>
  );
}

describe('KeyHints', () => {
  it('lands in the slot at the bottom of the layout, not under the view', () => {
    render(<Frame />);
    const bar = screen.getByRole('note', { name: 'Keyboard shortcuts' });
    expect(screen.getByTestId('slot').contains(bar)).toBe(true);
    expect(screen.getByRole('region', { name: 'view' }).contains(bar)).toBe(false);
    expect([...bar.querySelectorAll('kbd')].map((kbd) => kbd.textContent)).toEqual(['J', 'K', 'E']);
    expect(bar.textContent).toContain('rename');
  });

  it('stays in place outside the layout', () => {
    render(
      <section aria-label="view">
        <KeyHints label="Keyboard shortcuts" hints={hints} />
      </section>,
    );
    expect(screen.getByRole('region', { name: 'view' }).contains(screen.getByRole('note'))).toBe(true);
  });
});
