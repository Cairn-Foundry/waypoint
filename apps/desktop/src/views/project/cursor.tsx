// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The keyboard cursor of the board and the list: J / K move it, Enter opens the ticket under it,
// S T P A L M open the picker of that ticket (or of the open one when there is no cursor).

import type { TicketSummary } from '@waypoint/client';
import { useEffect, useState } from 'react';

import { PICKER_KEYS, TicketPicker, type PickedTicket, type PickerKind } from '@/components/ticket/pickers';
import { isTyping, moveCursor } from '@/lib/keyboard';
import { useOpenTicket } from '@/lib/ui';

export function pickedFromSummary(ticket: TicketSummary): PickedTicket {
  return {
    key: ticket.key,
    project_key: ticket.project_key,
    status_id: ticket.status_id,
    type_id: ticket.type_id,
    priority: ticket.priority,
    milestone_id: ticket.milestone_id,
    assigneeIds: ticket.assignees.map((a) => a.id),
    labelIds: ticket.label_ids,
  };
}

export function useTicketCursor(tickets: TicketSummary[]) {
  const { openKey, open } = useOpenTicket();
  const [cursor, setCursor] = useState<string | null>(null);
  const [picker, setPicker] = useState<PickerKind | null>(null);
  const keys = tickets.map((ticket) => ticket.key);
  const keyList = keys.join('|');

  useEffect(() => {
    const order = keyList ? keyList.split('|') : [];
    const onKey = (event: KeyboardEvent) => {
      if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey) return;
      if (document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"]')) return;
      const key = event.key;
      if (key === 'j' || key === 'k') {
        event.preventDefault();
        setCursor((current) => {
          const next = moveCursor(order, current ?? openKey, key === 'j' ? 1 : -1);
          if (next) document.querySelector(`[data-ticket-key="${next}"]`)?.scrollIntoView({ block: 'nearest' });
          return next;
        });
        return;
      }
      if (key === 'Enter' && cursor) {
        event.preventDefault();
        open(cursor);
        return;
      }
      if (key === 'Escape' && cursor && !openKey) {
        setCursor(null);
        return;
      }
      const kind = PICKER_KEYS[key.toLowerCase()];
      if (kind && (cursor ?? openKey)) {
        event.preventDefault();
        setPicker(kind);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [keyList, cursor, openKey, open]);

  const target = tickets.find((ticket) => ticket.key === (cursor ?? openKey));
  const pickerElement = (
    <TicketPicker kind={target ? picker : null} ticket={target ? pickedFromSummary(target) : null} onClose={() => setPicker(null)} />
  );
  return { cursor, setCursor, pickerElement };
}
