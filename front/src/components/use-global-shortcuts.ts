// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The shortcuts of the whole application: Cmd+K the palette, C a new ticket (in the project shown),
// G then I / O / R / P to go to the inbox, the overview, the roadmap or a project, Escape closes the
// ticket panel. Single keys never fire while the person types.

import { useLocation, useNavigate } from '@tanstack/react-router';
import { useRef } from 'react';

import { useWindowKeydown } from '@/lib/hooks';
import { isOverlayOpen, isTyping, setSequencePending } from '@/lib/keyboard';
import { useProjects } from '@/lib/queries';
import { useOpenTicket, type NewTicketDefaults } from '@/lib/ui';

/** How long a G waits for the key that names where to go. */
const G_SEQUENCE_MS = 1200;

export function useGlobalShortcuts({
  togglePalette,
  newTicket,
}: {
  togglePalette: () => void;
  newTicket: (defaults: NewTicketDefaults) => void;
}) {
  const navigate = useNavigate();
  const location = useLocation();
  const { openKey, open } = useOpenTicket();
  const { data: projects } = useProjects();
  const pendingG = useRef<number | null>(null);
  const currentProject = location.pathname.match(/^\/projects\/([A-Z]+)\//)?.[1];

  useWindowKeydown((event) => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      togglePalette();
      return;
    }
    if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey || isOverlayOpen()) return;
    if (pendingG.current !== null) {
      window.clearTimeout(pendingG.current);
      pendingG.current = null;
      setSequencePending(false);
      const key = event.key.toLowerCase();
      if (key === 'i') void navigate({ to: '/inbox' });
      else if (key === 'o') void navigate({ to: '/' });
      else if (key === 'r') void navigate({ to: '/roadmap' });
      else if (key === 'p') {
        const first = currentProject ?? projects?.[0]?.key;
        if (first) void navigate({ to: '/projects/$key/$tab', params: { key: first, tab: 'board' } });
      }
      event.preventDefault();
      return;
    }
    if (event.key === 'g') {
      setSequencePending(true);
      pendingG.current = window.setTimeout(() => {
        pendingG.current = null;
        setSequencePending(false);
      }, G_SEQUENCE_MS);
      return;
    }
    if (event.key === 'c') {
      event.preventDefault();
      newTicket(currentProject ? { project: currentProject } : {});
      return;
    }
    if (event.key === 'Escape' && openKey) {
      open(null);
    }
  });
}
