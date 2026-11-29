// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The ticket panel: it opens on the right of any view, resizable from its left edge, without leaving it.

import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { EmptyState } from '@/components/EmptyState';
import { TicketDetail } from '@/components/ticket/TicketDetail';
import { isNotFound } from '@/lib/errors';
import { useTicket } from '@/lib/queries';
import { readStored, writeStored } from '@/lib/storage';

const WIDTH_KEY = 'waypoint.panel-width';
const MIN_WIDTH = 360;
const MAX_WIDTH = 900;

function storedWidth(): number {
  const value = Number(readStored(WIDTH_KEY));
  return Number.isFinite(value) && value >= MIN_WIDTH ? Math.min(value, MAX_WIDTH) : 440;
}

export function TicketPanel({ ticketKey, onClose }: { ticketKey: string; onClose: () => void }) {
  const { t } = useTranslation();
  const { data: ticket, error, isError } = useTicket(ticketKey);
  // A ticket the core no longer finds (deleted, by anyone) is gone, even with a copy in the cache.
  const isGone = isNotFound(error);
  const [width, setWidth] = useState(storedWidth);
  const drag = useRef<{ x: number; width: number } | null>(null);

  useEffect(() => {
    writeStored(WIDTH_KEY, String(width));
  }, [width]);

  const onPointerMove = (event: React.PointerEvent) => {
    if (!drag.current) return;
    setWidth(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, drag.current.width + drag.current.x - event.clientX)));
  };

  return (
    <aside
      aria-label={t('ticket.panel', { key: ticketKey })}
      className="relative flex h-full shrink-0 flex-col overflow-y-auto border-l bg-card px-[22px] py-5"
      style={{ width }}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={t('ticket.resize')}
        aria-valuenow={width}
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={MAX_WIDTH}
        tabIndex={0}
        className="absolute top-0 left-0 z-10 h-full w-1.5 cursor-col-resize hover:bg-ready/30 focus-visible:bg-ready/30"
        onPointerDown={(event) => {
          drag.current = { x: event.clientX, width };
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerMove={onPointerMove}
        onPointerUp={() => (drag.current = null)}
        onKeyDown={(event) => {
          if (event.key === 'ArrowLeft') setWidth((w) => Math.min(MAX_WIDTH, w + 24));
          if (event.key === 'ArrowRight') setWidth((w) => Math.max(MIN_WIDTH, w - 24));
        }}
      />
      {/* Keyed by ticket so a draft of one ticket never carries over to the next. */}
      {ticket && !isGone ? (
        <TicketDetail key={ticket.id} ticket={ticket} variant="panel" onClose={onClose} />
      ) : isError ? (
        <EmptyState title={t('ticket.notFound')} />
      ) : (
        <p className="text-sm text-muted-foreground">{t('common.loading')}</p>
      )}
    </aside>
  );
}
