// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The detail of one ticket, shared by the side panel and the full page: the same parts, laid out in
// one column in the panel and in two on the page.

import type { Ticket } from '@waypoint/client';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { isClosedCategory } from '@/lib/config';
import { useWindowKeydown } from '@/lib/hooks';
import { isOverlayOpen, isSequenceKey, isTyping } from '@/lib/keyboard';
import { useCurrentActor } from '@/lib/queries';

import { ActivityFeed } from './ActivityFeed';
import { Checklist } from './Checklist';
import { DescriptionSection } from './DescriptionSection';
import { DorBox } from './DorBox';
import { PICKER_KEYS, pickedTicket, TicketPicker, type PickerKind } from './pickers';
import { Properties } from './Properties';
import { TicketHeader } from './TicketHeader';
import { TicketFacts, TicketTiles } from './TicketOverview';
import { TitleEditor } from './TitleEditor';

/** S T P A L M open the pickers of this ticket, unless a board or list behind holds a cursor of its own. */
function usePickerKeys(onPick: (kind: PickerKind) => void) {
  useWindowKeydown((event) => {
    if (isTyping(event) || event.metaKey || event.ctrlKey || event.altKey) return;
    if (document.querySelector('[data-ticket-cursor]') || isOverlayOpen() || isSequenceKey(event)) return;
    const kind = PICKER_KEYS[event.key.toLowerCase()];
    if (kind) {
      event.preventDefault();
      onPick(kind);
    }
  });
}

export function TicketDetail({
  ticket,
  variant,
  onClose,
}: {
  ticket: Ticket;
  variant: 'panel' | 'page';
  onClose?: () => void;
}) {
  const { t } = useTranslation();
  const [picker, setPicker] = useState<PickerKind | null>(null);
  const { data: human } = useCurrentActor();
  usePickerKeys(setPicker);

  const header = <TicketHeader ticket={ticket} variant={variant} onClose={onClose} onPick={setPicker} />;

  const body = (
    <>
      <DescriptionSection ticket={ticket} />
      <Checklist ticketKey={ticket.key} kind="criterion" items={ticket.checklist} />
      <Checklist ticketKey={ticket.key} kind="subtask" items={ticket.checklist} />
      <ActivityFeed ticket={ticket} humanId={human?.id} />
    </>
  );

  const side = (
    <>
      <TicketTiles ticket={ticket} />
      <Properties ticket={ticket} onPick={setPicker} />
      {!isClosedCategory(ticket.category) && <DorBox report={ticket.dor} />}
      <TicketFacts ticket={ticket} />
    </>
  );

  return (
    <>
      {variant === 'panel' ? (
        <div className="flex flex-col gap-[18px]">
          {header}
          <TitleEditor ticket={ticket} isLarge={false} />
          {side}
          {body}
        </div>
      ) : (
        <div className="flex flex-wrap gap-8">
          <article className="flex min-w-0 flex-[999_1_520px] flex-col gap-6">
            {header}
            <TitleEditor ticket={ticket} isLarge />
            {body}
          </article>
          <aside aria-label={t('ticket.customFields')} className="flex flex-[1_1_300px] flex-col gap-4 self-start rounded-xl border bg-card p-4 lg:max-w-[360px]">
            {side}
          </aside>
        </div>
      )}
      <TicketPicker kind={picker} ticket={picker ? pickedTicket(ticket) : null} onClose={() => setPicker(null)} />
    </>
  );
}
