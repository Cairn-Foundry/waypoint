// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The frame of the application: navigation, the active view, the ticket panel on the right, the
// palette and the new ticket form its global shortcuts open.

import { Outlet } from '@tanstack/react-router';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { KeyHintsSlot } from '@/components/KeyHints';
import { CommandPalette } from '@/components/palette/CommandPalette';
import { NewTicketDialog } from '@/components/NewTicketDialog';
import { Sidebar } from '@/components/sidebar/Sidebar';
import { StatusGateProvider } from '@/components/StatusGate';
import { TicketPanel } from '@/components/TicketPanel';
import { useGlobalShortcuts } from '@/components/use-global-shortcuts';
import { useActivitySync } from '@/lib/queries';
import { isDesktop, shell } from '@/lib/shell';
import { UiContext, useOpenTicket, type NewTicketDefaults, type Ui } from '@/lib/ui';

export function Layout() {
  useActivitySync();
  const { t } = useTranslation();
  const { openKey, open } = useOpenTicket();
  const [isPaletteOpen, setPaletteOpen] = useState(false);
  const [newTicket, setNewTicket] = useState<NewTicketDefaults | null>(null);
  const [hintSlot, setHintSlot] = useState<HTMLDivElement | null>(null);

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

  useGlobalShortcuts({
    togglePalette: () => setPaletteOpen((isOpen) => !isOpen),
    newTicket: (defaults) => setNewTicket(defaults),
  });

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
          <div className="flex min-w-0 flex-1 flex-col">
            <main id="main" tabIndex={-1} className="min-h-0 flex-1 overflow-auto outline-none">
              <KeyHintsSlot.Provider value={hintSlot}>
                <Outlet />
              </KeyHintsSlot.Provider>
            </main>
            <div ref={setHintSlot} className="contents" />
          </div>
          {openKey && <TicketPanel ticketKey={openKey} onClose={() => open(null)} />}
        </div>
        <CommandPalette open={isPaletteOpen} onOpenChange={setPaletteOpen} />
        <NewTicketDialog defaults={newTicket} onClose={() => setNewTicket(null)} />
      </StatusGateProvider>
    </UiContext.Provider>
  );
}
