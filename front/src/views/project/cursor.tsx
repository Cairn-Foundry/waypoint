// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The keyboard cursor of the board and the list: J / K move it, Enter opens the ticket under it,
// S T P A L M open the picker of that ticket (or of the open one when there is no cursor).

import type { TicketSummary } from '@waypoint/client';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { KeyHints } from '@/components/KeyHints';
import { PICKER_KEYS, pickedTicket, TicketPicker, type PickerKind } from '@/components/ticket/pickers';
import { useWindowKeydown } from '@/lib/hooks';
import { isOnControl, isTyping, moveCursor, useFormatShortcut } from '@/lib/keyboard';
import { useOpenTicket } from '@/lib/ui';

/** The keys of the cursor, in the hint bar of the board and of the list. */
export function TicketCursorHints() {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  return (
    <KeyHints
      label={t('common.keys.hints')}
      hints={[
        { keys: ['J', 'K'], label: t('project.board.keys.move') },
        { keys: [formatKeys('Enter')], label: t('project.board.keys.open') },
        { keys: Object.keys(PICKER_KEYS).map((key) => key.toUpperCase()), label: t('project.board.keys.change') },
      ]}
    />
  );
}

export function useTicketCursor(tickets: TicketSummary[]) {
  const { openKey, open } = useOpenTicket();
  const [cursor, setCursor] = useState<string | null>(null);
  const [picker, setPicker] = useState<PickerKind | null>(null);
  useWindowKeydown((event) => {
    if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey) return;
    if (document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"]')) return;
    const key = event.key;
    if (key === 'j' || key === 'k') {
      event.preventDefault();
      setCursor((current) => {
        const next = moveCursor(tickets.map((ticket) => ticket.key), current ?? openKey, key === 'j' ? 1 : -1);
        if (next) document.querySelector(`[data-ticket-key="${next}"]`)?.scrollIntoView({ block: 'nearest' });
        return next;
      });
      return;
    }
    if (key === 'Enter' && cursor && !isOnControl(event)) {
      event.preventDefault();
      open(cursor);
      return;
    }
    if (key === 'Escape' && cursor && !openKey) {
      setCursor(null);
      return;
    }
    const kind = PICKER_KEYS[key.toLowerCase()];
    // Only for a ticket on screen: the picker of a hidden one would never show, nor close.
    const current = cursor ?? openKey;
    if (kind && current && tickets.some((ticket) => ticket.key === current)) {
      event.preventDefault();
      setPicker(kind);
    }
  });

  const target = tickets.find((ticket) => ticket.key === (cursor ?? openKey));
  const pickerElement = (
    <TicketPicker kind={target ? picker : null} ticket={target ? pickedTicket(target) : null} onClose={() => setPicker(null)} />
  );
  return { cursor, setCursor, pickerElement };
}
