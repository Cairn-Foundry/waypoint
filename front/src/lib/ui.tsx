// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The state of the shell of the interface that several views open: the palette, the ticket form,
// the open ticket panel.

import { useNavigate, useSearch } from '@tanstack/react-router';
import { createContext, useCallback, useContext } from 'react';

export interface NewTicketDefaults {
  project?: string;
  status?: string;
  milestone?: string;
  title?: string;
}

export interface Ui {
  openPalette: () => void;
  openNewTicket: (defaults?: NewTicketDefaults) => void;
}

export const UiContext = createContext<Ui>({ openPalette: () => {}, openNewTicket: () => {} });

export function useUi() {
  return useContext(UiContext);
}

/** The ticket shown in the side panel, carried by the address so it survives a reload. */
export function useOpenTicket() {
  const navigate = useNavigate();
  const search = useSearch({ strict: false }) as { ticket?: string };
  const open = useCallback(
    (key: string | null) => {
      void navigate({
        to: '.',
        search: (previous: Record<string, unknown>) => {
          const next = { ...previous };
          if (key) next.ticket = key;
          else delete next.ticket;
          return next;
        },
        replace: true,
      });
    },
    [navigate],
  );
  return { openKey: search.ticket ?? null, open };
}
