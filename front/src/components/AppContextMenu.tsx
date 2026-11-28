// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The context menu of the whole application, in place of the one of the webview: editing in a text
// field, copying a selection, and the main actions of the item under the pointer. An item declares
// itself with `data-ticket-key` or `data-context-project`; nothing else needs wiring.

import { useNavigate } from '@tanstack/react-router';
import { ClipboardPaste, Copy, ExternalLink, Link2, Scissors, Settings, TextSelect } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuTrigger,
} from '@/components/ui/context-menu';
import {
  copyText,
  editableFieldOf,
  isReadOnly,
  isTextControl,
  readText,
  replaceSelection,
  selectAll,
  selectedText,
  type EditableField,
} from '@/lib/clipboard';
import { useFormatShortcut } from '@/lib/keyboard';
import { useCapabilities } from '@/lib/session';

/** What was under the pointer when the menu opened. */
export interface MenuTarget {
  field: EditableField | null;
  /** The selection of the field, restored before an edit runs. */
  range: { start: number; end: number } | Range | null;
  selection: string;
  ticket: string | null;
  project: string | null;
}

export function menuTargetOf(target: EventTarget | null): MenuTarget {
  const element = target instanceof Element ? target : null;
  const field = editableFieldOf(target);
  const selection = selectedText(field);
  let range: MenuTarget['range'] = null;
  if (field && isTextControl(field)) range = { start: field.selectionStart ?? 0, end: field.selectionEnd ?? 0 };
  else if (field) {
    const current = globalThis.getSelection?.();
    range = current && current.rangeCount > 0 ? current.getRangeAt(0).cloneRange() : null;
  }
  return {
    field,
    range,
    selection,
    ticket: field ? null : (element?.closest<HTMLElement>('[data-ticket-key]')?.dataset.ticketKey ?? null),
    project: field ? null : (element?.closest<HTMLElement>('[data-context-project]')?.dataset.contextProject ?? null),
  };
}

const isEmpty = (target: MenuTarget) => !target.field && !target.selection.trim() && !target.ticket && !target.project;

// In a development build, Shift with the right click still opens the menu of the webview, and its
// Inspect entry with it.
const canReachDevtools = (event: MouseEvent) => import.meta.env.DEV && event.shiftKey;

/**
 * Keeps the menu of the webview shut: wherever the app offers no menu of its own, nothing opens.
 * Installed at page load, so the screens outside the router (sign-in) are covered too; returns its
 * removal.
 */
export function guardWebviewMenu(): () => void {
  const onContextMenu = (event: MouseEvent) => event.preventDefault();
  // Capture phase: a devtools click never reaches React, so the menu of the app does not open over it.
  const onCapture = (event: MouseEvent) => {
    if (canReachDevtools(event)) event.stopImmediatePropagation();
  };
  window.addEventListener('contextmenu', onCapture, true);
  document.addEventListener('contextmenu', onContextMenu);
  return () => {
    window.removeEventListener('contextmenu', onCapture, true);
    document.removeEventListener('contextmenu', onContextMenu);
  };
}

export function AppContextMenu({ children }: { children: React.ReactNode }) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const navigate = useNavigate();
  const { webAddress } = useCapabilities();
  const [target, setTarget] = useState<MenuTarget | null>(null);
  // An edit runs once the menu has given the focus back to its field.
  const pending = useRef<((field: EditableField) => void) | null>(null);

  useEffect(() => guardWebviewMenu(), []);

  const field = target?.field ?? null;
  const canEdit = field !== null && !isReadOnly(field);
  const hasSelection = (target?.selection.length ?? 0) > 0;

  const edit = (run: (field: EditableField) => void) => {
    pending.current = run;
  };

  const restore = (menuTarget: MenuTarget) => {
    const { field: element, range } = menuTarget;
    if (!element) return;
    element.focus();
    if (range instanceof Range) {
      const selection = globalThis.getSelection?.();
      selection?.removeAllRanges();
      selection?.addRange(range);
    } else if (range && isTextControl(element)) {
      element.setSelectionRange(range.start, range.end);
    }
  };

  const copy = async (text: string) => {
    if (!(await copyText(text))) return;
    toast.success(t('common.menu.copied'));
  };

  return (
    <ContextMenu>
      <ContextMenuTrigger
        asChild
        onContextMenu={(event) => {
          const next = menuTargetOf(event.target);
          // Nothing to offer: no menu at all, rather than an empty one or the one of the webview.
          if (isEmpty(next)) {
            event.preventDefault();
            return;
          }
          setTarget(next);
        }}
      >
        <div className="contents">{children}</div>
      </ContextMenuTrigger>
      <ContextMenuContent
        className="min-w-52"
        onCloseAutoFocus={(event) => {
          const run = pending.current;
          pending.current = null;
          if (!target?.field) return;
          event.preventDefault();
          restore(target);
          run?.(target.field);
        }}
      >
        {field && (
          <>
            <ContextMenuItem
              disabled={!canEdit || !hasSelection}
              onSelect={() =>
                edit((element) => {
                  void copyText(selectedText(element)).then((isCopied) => isCopied && replaceSelection(element, ''));
                })
              }
            >
              <Scissors aria-hidden="true" />
              {t('common.menu.cut')}
              <ContextMenuShortcut>{formatKeys('CommandOrControl+X')}</ContextMenuShortcut>
            </ContextMenuItem>
            <ContextMenuItem disabled={!hasSelection} onSelect={() => edit((element) => void copyText(selectedText(element)))}>
              <Copy aria-hidden="true" />
              {t('common.menu.copy')}
              <ContextMenuShortcut>{formatKeys('CommandOrControl+C')}</ContextMenuShortcut>
            </ContextMenuItem>
            <ContextMenuItem
              disabled={!canEdit}
              onSelect={() =>
                edit((element) => {
                  void readText().then((text) => {
                    if (text === null) toast.error(t('common.menu.pasteRefused'));
                    else replaceSelection(element, text);
                  });
                })
              }
            >
              <ClipboardPaste aria-hidden="true" />
              {t('common.menu.paste')}
              <ContextMenuShortcut>{formatKeys('CommandOrControl+V')}</ContextMenuShortcut>
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem onSelect={() => edit(selectAll)}>
              <TextSelect aria-hidden="true" />
              {t('common.menu.selectAll')}
              <ContextMenuShortcut>{formatKeys('CommandOrControl+A')}</ContextMenuShortcut>
            </ContextMenuItem>
          </>
        )}
        {!field && target?.selection.trim() && (
          <ContextMenuItem onSelect={() => void copy(target.selection)}>
            <Copy aria-hidden="true" />
            {t('common.menu.copy')}
            <ContextMenuShortcut>{formatKeys('CommandOrControl+C')}</ContextMenuShortcut>
          </ContextMenuItem>
        )}
        {!field && target?.selection.trim() && (target.ticket || target.project) && <ContextMenuSeparator />}
        {target?.ticket && (
          <TicketItems
            ticketKey={target.ticket}
            link={webAddress ? `${webAddress}#/tickets/${target.ticket}` : null}
            onOpen={(key) =>
              void navigate({
                to: '.',
                search: (previous: Record<string, unknown>) => ({ ...previous, ticket: key }),
                replace: true,
              })
            }
            onCopy={copy}
          />
        )}
        {target?.project && (
          <>
            <ContextMenuItem
              onSelect={() => void navigate({ to: '/projects/$key/$tab', params: { key: target.project ?? '', tab: 'board' } })}
            >
              <ExternalLink aria-hidden="true" />
              {t('common.menu.open')}
            </ContextMenuItem>
            <ContextMenuItem
              onSelect={() => void navigate({ to: '/projects/$key/$tab', params: { key: target.project ?? '', tab: 'settings' } })}
            >
              <Settings aria-hidden="true" />
              {t('common.menu.projectSettings')}
            </ContextMenuItem>
          </>
        )}
      </ContextMenuContent>
    </ContextMenu>
  );
}

function TicketItems({
  ticketKey,
  link,
  onOpen,
  onCopy,
}: {
  ticketKey: string;
  link: string | null;
  onOpen: (key: string) => void;
  onCopy: (text: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  return (
    <>
      <ContextMenuItem onSelect={() => onOpen(ticketKey)}>
        <ExternalLink aria-hidden="true" />
        {t('common.menu.open')}
        <ContextMenuShortcut className="tracking-normal">{ticketKey}</ContextMenuShortcut>
      </ContextMenuItem>
      <ContextMenuItem onSelect={() => void onCopy(ticketKey)}>
        <Copy aria-hidden="true" />
        {t('common.menu.copyKey')}
      </ContextMenuItem>
      {link && (
        <ContextMenuItem onSelect={() => void onCopy(link)}>
          <Link2 aria-hidden="true" />
          {t('common.menu.copyLink')}
        </ContextMenuItem>
      )}
    </>
  );
}
