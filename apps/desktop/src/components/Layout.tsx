// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The frame of the application: navigation, the active view, the ticket panel on the right, and the
// global keyboard shortcuts (palette, new ticket, the G sequences, Escape).

import { Outlet, useLocation, useNavigate } from '@tanstack/react-router';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { CommandPalette } from '@/components/CommandPalette';
import { NewTicketDialog } from '@/components/NewTicketDialog';
import { Sidebar } from '@/components/Sidebar';
import { StatusGateProvider } from '@/components/StatusGate';
import { TicketPanel } from '@/components/TicketPanel';
import { isTyping } from '@/lib/keyboard';
import { useActivitySync, useProjects } from '@/lib/queries';
import { isDesktop, shell } from '@/lib/shell';
import { UiContext, useOpenTicket, type NewTicketDefaults, type Ui } from '@/lib/ui';

export function Layout() {
  useActivitySync();
  const { t } = useTranslation();
  const navigate = useNavigate();
  const location = useLocation();
  const { openKey, open } = useOpenTicket();
  const { data: projects } = useProjects();
  const [isPaletteOpen, setPaletteOpen] = useState(false);
  const [newTicket, setNewTicket] = useState<NewTicketDefaults | null>(null);
  const pendingG = useRef<number | null>(null);

  const currentProject = location.pathname.match(/^\/projects\/([A-Z]+)\//)?.[1];

  const ui = useMemo<Ui>(
    () => ({
      openPalette: () => setPaletteOpen(true),
      openNewTicket: (defaults) => setNewTicket(defaults ?? {}),
    }),
    [],
  );

  useEffect(() => {
    if (!isDesktop()) return;
    const onFocus = () => void shell.syncNow();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen((isOpen) => !isOpen);
        return;
      }
      if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey) return;
      if (pendingG.current !== null) {
        window.clearTimeout(pendingG.current);
        pendingG.current = null;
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
        pendingG.current = window.setTimeout(() => (pendingG.current = null), 1200);
        return;
      }
      if (event.key === 'c' && !document.querySelector('[role="dialog"]')) {
        event.preventDefault();
        setNewTicket(currentProject ? { project: currentProject } : {});
        return;
      }
      if (event.key === 'Escape' && openKey && !document.querySelector('[role="dialog"], [role="menu"], [role="listbox"]')) {
        open(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [navigate, currentProject, projects, openKey, open]);

  return (
    <UiContext.Provider value={ui}>
      <StatusGateProvider>
        <a
          href="#main"
          onClick={(event) => {
            event.preventDefault();
            document.getElementById('main')?.focus();
          }}
          className="sr-only z-50 rounded-lg bg-card px-3 py-2 text-sm font-medium shadow-md focus:not-sr-only focus:fixed focus:top-2 focus:left-2"
        >
          {t('sidebar.skipToContent')}
        </a>
        <div className="flex h-full overflow-hidden">
          <Sidebar />
          <main id="main" tabIndex={-1} className="min-w-0 flex-1 overflow-auto outline-none">
            <Outlet />
          </main>
          {openKey && <TicketPanel ticketKey={openKey} onClose={() => open(null)} />}
        </div>
        <CommandPalette open={isPaletteOpen} onOpenChange={setPaletteOpen} />
        <NewTicketDialog defaults={newTicket} onClose={() => setNewTicket(null)} />
      </StatusGateProvider>
    </UiContext.Provider>
  );
}
