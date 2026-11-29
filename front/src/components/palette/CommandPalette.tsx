// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The command palette (Cmd+K): go anywhere, run an action, find a ticket by key or by text.
// `>` keeps only the commands, `#` only the projects.

import { useNavigate } from '@tanstack/react-router';
import { Command as CommandPrimitive } from 'cmdk';
import { ArrowRight, Search } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Kbd, ProjectSquare } from '@/components/bits';
import { NewProjectDialog } from '@/components/NewProjectDialog';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { useDebounced } from '@/lib/hooks';
import { useFormatShortcut } from '@/lib/keyboard';
import { useSearch } from '@/lib/queries';

import { groupEntries, parseQuery, usePaletteEntries } from './entries';
import { TicketResults, ticketKeyOf } from './TicketResults';

export function CommandPalette({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const formatKeys = useFormatShortcut();
  const navigate = useNavigate();
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState('');
  const [includeClosed, setIncludeClosed] = useState(false);
  const [isCreatingProject, setCreatingProject] = useState(false);

  useEffect(() => {
    if (!open) setQuery('');
  }, [open]);

  const { mode, text } = parseQuery(query);
  const searchText = useDebounced(mode === 'all' ? text : '', 150);
  const { data: tickets, isPlaceholderData } = useSearch(searchText, includeClosed);

  const close = () => onOpenChange(false);
  const go = (work: () => void) => () => {
    close();
    work();
  };

  const entries = usePaletteEntries({
    go,
    isIncludingClosed: includeClosed,
    toggleClosed: () => setIncludeClosed((value) => !value),
    onNewProject: () => setCreatingProject(true),
  });
  // Only the answer to the text typed now: the palette stays mounted, and an Enter within the
  // debounce would otherwise open a result of the previous search.
  const isCurrentSearch = mode === 'all' && text !== '' && searchText === text && !isPlaceholderData;
  const ticketResults = isCurrentSearch ? (tickets ?? []) : [];
  const groups = groupEntries(entries, mode, text);

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent showCloseButton={false} className="top-[18%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-[640px]">
          <DialogTitle className="sr-only">{t('palette.title')}</DialogTitle>
          <DialogDescription className="sr-only">{t('palette.description')}</DialogDescription>
          <CommandPrimitive
            shouldFilter={false}
            loop
            label={t('palette.title')}
            value={selected}
            onValueChange={setSelected}
            onKeyDown={(event) => {
              const selectedKey = ticketKeyOf(selected);
              if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && selectedKey) {
                // Prevented, cmdk skips its own Enter, which would open the side panel instead.
                event.preventDefault();
                go(() => void navigate({ to: '/tickets/$key', params: { key: selectedKey } }))();
                return;
              }
              if (event.altKey && event.code === 'KeyT') {
                event.preventDefault();
                setIncludeClosed((value) => !value);
              }
            }}
            className="flex flex-col"
          >
            <div className="flex items-center gap-3 border-b px-4">
              <Search size={17} className="text-muted-foreground" aria-hidden="true" />
              <CommandPrimitive.Input
                autoFocus
                value={query}
                onValueChange={setQuery}
                placeholder={t('palette.placeholder')}
                aria-label={t('palette.placeholder')}
                className="h-13 flex-1 bg-transparent text-[15px] outline-none placeholder:text-muted-foreground"
              />
              <Kbd>Esc</Kbd>
            </div>
            <CommandPrimitive.List className="max-h-[420px] overflow-y-auto p-2 [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:pt-2 [&_[cmdk-group-heading]]:pb-1 [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-muted-foreground">
              <CommandPrimitive.Empty className="px-3 py-8 text-center text-[13px] text-muted-foreground">
                {t('palette.empty', { query: text })}
              </CommandPrimitive.Empty>
              <TicketResults tickets={ticketResults} go={go} />
              {groups.map(({ group, items }) => (
                <CommandPrimitive.Group key={group} heading={t(`palette.groups.${group}`)}>
                  {items.map((entry) => (
                    <CommandPrimitive.Item
                      key={entry.id}
                      value={entry.id}
                      onSelect={entry.run}
                      className="flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-[13px] data-[selected=true]:bg-muted"
                    >
                      <span className="grid size-5 place-items-center text-subtle">
                        {entry.icon ? <entry.icon size={15} aria-hidden="true" /> : entry.color ? <ProjectSquare color={entry.color} /> : <ArrowRight size={15} aria-hidden="true" />}
                      </span>
                      <span className="flex-1 truncate">{entry.label}</span>
                      {entry.hint && <span className="font-mono text-[11px] text-muted-foreground">{entry.hint}</span>}
                    </CommandPrimitive.Item>
                  ))}
                </CommandPrimitive.Group>
              ))}
            </CommandPrimitive.List>
            <div className="flex flex-wrap items-center gap-4 border-t bg-background px-4 py-2 text-xs text-muted-foreground">
              <span className="flex items-center gap-1">
                <Kbd>↑</Kbd> <Kbd>↓</Kbd> {t('palette.hints.navigate')}
              </span>
              <span className="flex items-center gap-1">
                <Kbd>Enter</Kbd> {t('palette.hints.open')}
              </span>
              <span className="flex items-center gap-1">
                <Kbd>{formatKeys('CommandOrControl+Enter')}</Kbd> {t('palette.hints.fullPage')}
              </span>
              <span className="ml-auto flex items-center gap-1">
                <Kbd>&gt;</Kbd> {t('palette.hints.filters')} <Kbd>#</Kbd> {t('palette.hints.projects')}
              </span>
            </div>
          </CommandPrimitive>
        </DialogContent>
      </Dialog>
      <NewProjectDialog open={isCreatingProject} onOpenChange={setCreatingProject} />
    </>
  );
}
