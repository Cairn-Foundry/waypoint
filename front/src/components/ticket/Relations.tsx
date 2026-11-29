// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Dependencies (depends on, blocks) and external links (merge requests, documents) of a ticket.

import type { LinkKind, Ticket, TicketRef } from '@waypoint/client';
import { ExternalLink, GitMerge, Link2, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { OptionSelect } from '@/components/OptionSelect';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { isClosedCategory } from '@/lib/config';
import { useDebounced } from '@/lib/hooks';
import { useAction, useSearch } from '@/lib/queries';
import { openInBrowser, webUrl } from '@/lib/shell';
import { useOpenTicket } from '@/lib/ui';

function TicketChip({ reference, onRemove, removeLabel }: { reference: TicketRef; onRemove?: () => void; removeLabel?: string }) {
  const { open } = useOpenTicket();
  const isClosed = isClosedCategory(reference.category);
  return (
    <span className="inline-flex max-w-full items-center gap-1 rounded-md bg-muted py-0.5 pr-1 pl-2 text-xs">
      <button type="button" className="flex min-w-0 items-center gap-1.5" title={reference.title} onClick={() => open(reference.key)}>
        <span className={isClosed ? 'font-mono text-muted-foreground line-through' : 'font-mono'}>{reference.key}</span>
        <span className="truncate text-subtle">{reference.title}</span>
      </button>
      {onRemove && (
        <button type="button" aria-label={removeLabel} className="grid size-5 place-items-center rounded hover:bg-card" onClick={onRemove}>
          <X size={12} aria-hidden="true" />
        </button>
      )}
    </span>
  );
}

function DependencyAdder({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const [isOpen, setOpen] = useState(false);
  const [text, setText] = useState('');
  const searchText = useDebounced(text, 150);
  const { data: found, isPlaceholderData } = useSearch(searchText, false);
  // Only the answer to the text typed now: never the previous search under an emptied or changed input.
  const isCurrentSearch = text.trim() !== '' && searchText === text && !isPlaceholderData;
  const add = useAction((client, dependsOn: string) => client.addDependency(ticket.key, dependsOn));
  const taken = new Set([ticket.key, ...ticket.depends_on.map((d) => d.key)]);
  return (
    <Popover open={isOpen} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" aria-label={t('ticket.addDependency')} title={t('ticket.addDependency')} className="grid size-6 place-items-center rounded-md border border-dashed text-muted-foreground hover:bg-muted">
          <Plus size={12} aria-hidden="true" />
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-80 p-0" align="start">
        <Command shouldFilter={false}>
          <CommandInput placeholder={t('ticket.dependencyKey')} value={text} onValueChange={setText} />
          <CommandList>
            <CommandEmpty>{t('ticket.pickers.empty')}</CommandEmpty>
            {(isCurrentSearch ? (found ?? []) : [])
              .filter((candidate) => !taken.has(candidate.key))
              .map((candidate) => (
                <CommandItem
                  key={candidate.id}
                  value={candidate.key}
                  onSelect={() => {
                    void add.run(candidate.key);
                    setOpen(false);
                    setText('');
                  }}
                >
                  <span className="font-mono text-xs text-muted-foreground">{candidate.key}</span>
                  <span className="truncate">{candidate.title}</span>
                </CommandItem>
              ))}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

export function Dependencies({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const remove = useAction((client, dependsOn: string) => client.removeDependency(ticket.key, dependsOn));
  return (
    <>
      <dt className="text-muted-foreground">{t('ticket.dependsOn')}</dt>
      <dd className="m-0 flex flex-wrap items-center gap-1.5">
        {ticket.depends_on.map((dependency) => (
          <TicketChip
            key={dependency.key}
            reference={dependency}
            removeLabel={t('ticket.removeDependency', { key: dependency.key })}
            onRemove={() => void remove.run(dependency.key)}
          />
        ))}
        <DependencyAdder ticket={ticket} />
      </dd>
      {ticket.blocks.length > 0 && (
        <>
          <dt className="text-muted-foreground">{t('ticket.blocks')}</dt>
          <dd className="m-0 flex flex-wrap gap-1.5">
            {ticket.blocks.map((blocked) => (
              <TicketChip key={blocked.key} reference={blocked} />
            ))}
          </dd>
        </>
      )}
    </>
  );
}

const LINK_KINDS: LinkKind[] = ['merge_request', 'document', 'other'];

export function Links({ ticket }: { ticket: Ticket }) {
  const { t } = useTranslation();
  const [isAdding, setAdding] = useState(false);
  const [url, setUrl] = useState('');
  const [title, setTitle] = useState('');
  const [kind, setKind] = useState<LinkKind>('merge_request');
  const add = useAction((client) => client.addLink(ticket.key, url.trim(), kind, title.trim() || undefined), {
    onSuccess: () => {
      setAdding(false);
      setUrl('');
      setTitle('');
    },
  });
  const remove = useAction((client, id: string) => client.removeLink(id));
  return (
    <>
      <dt className="text-muted-foreground">{t('ticket.links')}</dt>
      <dd className="m-0 flex flex-col items-start gap-1.5">
        {ticket.links.map((link) => {
          const target = webUrl(link.url);
          const label = link.title || link.url;
          return (
            <span key={link.id} className="group inline-flex max-w-full items-center gap-1.5 text-xs">
              {link.kind === 'merge_request' ? <GitMerge size={13} aria-hidden="true" /> : <Link2 size={13} aria-hidden="true" />}
              <a
                href={target ?? undefined}
                target="_blank"
                rel="noreferrer noopener"
                className="truncate text-ready-text underline-offset-2 hover:underline"
                title={link.url}
                onClick={(event) => openInBrowser(event, target)}
              >
                {label}
              </a>
              <ExternalLink size={11} className="text-muted-foreground" aria-hidden="true" />
              <button
                type="button"
                aria-label={t('ticket.removeLink', { title: label })}
                className="grid size-5 place-items-center rounded opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 hover:bg-muted"
                onClick={() => void remove.run(link.id)}
              >
                <X size={12} aria-hidden="true" />
              </button>
            </span>
          );
        })}
        {isAdding ? (
          <form
            className="flex w-full flex-col gap-1.5"
            onSubmit={(event) => {
              event.preventDefault();
              if (webUrl(url.trim())) void add.run();
            }}
          >
            <Input autoFocus type="url" aria-label="URL" placeholder={t('ticket.linkUrl')} className="h-8" value={url} onChange={(e) => setUrl(e.target.value)} />
            <div className="flex gap-1.5">
              <Input aria-label={t('ticket.linkTitle')} placeholder={t('ticket.linkTitle')} className="h-8 flex-1" value={title} onChange={(e) => setTitle(e.target.value)} />
              <OptionSelect
                aria-label={t('ticket.links')}
                size="sm"
                className="text-xs"
                value={kind}
                onValueChange={(next) => setKind(next as LinkKind)}
                options={LINK_KINDS.map((k) => ({ value: k, label: t(`ticket.linkKinds.${k}`) }))}
              />
            </div>
            <div className="flex gap-1.5">
              <Button type="submit" size="xs" disabled={!webUrl(url.trim()) || add.isPending}>
                {t('common.actions.add')}
              </Button>
              <Button type="button" size="xs" variant="ghost" onClick={() => setAdding(false)}>
                {t('common.actions.cancel')}
              </Button>
            </div>
          </form>
        ) : (
          <button type="button" className="text-xs text-muted-foreground hover:text-foreground" onClick={() => setAdding(true)}>
            + {t('ticket.addLink')}
          </button>
        )}
      </dd>
    </>
  );
}
