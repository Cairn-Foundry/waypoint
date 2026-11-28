// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The command palette (Cmd+K): go anywhere, run an action, find a ticket by key or by text.
// `>` keeps only the commands, `#` only the projects.

import { useNavigate } from '@tanstack/react-router';
import { Command as CommandPrimitive } from 'cmdk';
import {
  Zap,
  ArrowRight,
  FolderKanban,
  Home,
  Inbox,
  ListFilter,
  Map,
  Moon,
  Plus,
  Search,
  Settings,
  Sun,
  Trash2,
  type LucideIcon,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Kbd, ProjectSquare, StatusDot, TypeIcon } from '@/components/bits';
import { NewProjectDialog } from '@/components/NewProjectDialog';
import { useIsDark } from '@/components/Preferences';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { statusOf, typeOf } from '@/lib/config';
import { useAction, useConfiguration, useProjects, useSearch } from '@/lib/queries';
import { useOpenTicket, useUi } from '@/lib/ui';
import { isDesktop, shell } from '@/lib/shell';
import { SETTINGS_SECTIONS } from '@/views/settings/sections';

interface Entry {
  id: string;
  group: 'navigation' | 'projects' | 'actions' | 'settings';
  label: string;
  icon: LucideIcon | null;
  color?: string;
  hint?: string | undefined;
  run: () => void;
}

const TABS = ['board', 'list', 'lots', 'settings'] as const;

function useDebounced(value: string, delay: number) {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

export function CommandPalette({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { openNewTicket } = useUi();
  const { open: openTicket } = useOpenTicket();
  const isDark = useIsDark();
  const { data: config } = useConfiguration();
  const { data: projects } = useProjects();
  const [query, setQuery] = useState('');
  const [includeClosed, setIncludeClosed] = useState(false);
  const [isCreatingProject, setCreatingProject] = useState(false);
  const setTheme = useAction((client, theme: string) => client.updateSettings({ theme }));

  useEffect(() => {
    if (!open) setQuery('');
  }, [open]);

  const mode = query.startsWith('>') ? 'commands' : query.startsWith('#') ? 'projects' : 'all';
  const text = (mode === 'all' ? query : query.slice(1)).trim();
  const searchText = useDebounced(mode === 'all' ? text : '', 150);
  const { data: tickets } = useSearch(searchText, includeClosed);

  const close = () => onOpenChange(false);
  const go = (work: () => void) => () => {
    close();
    work();
  };

  const entries = useMemo<Entry[]>(() => {
    const list: Entry[] = [
      { id: 'home', group: 'navigation', label: t('palette.goHome'), icon: Home, hint: 'G O', run: go(() => void navigate({ to: '/' })) },
      { id: 'inbox', group: 'navigation', label: t('palette.goInbox'), icon: Inbox, hint: 'G I', run: go(() => void navigate({ to: '/inbox' })) },
      { id: 'roadmap', group: 'navigation', label: t('palette.goRoadmap'), icon: Map, hint: 'G R', run: go(() => void navigate({ to: '/roadmap' })) },
      { id: 'trash', group: 'navigation', label: t('palette.goTrash'), icon: Trash2, run: go(() => void navigate({ to: '/trash' })) },
      { id: 'new-ticket', group: 'actions', label: t('palette.newTicket'), icon: Plus, hint: 'C', run: go(() => openNewTicket()) },
      ...(isDesktop()
        ? [{ id: 'capture', group: 'actions' as const, label: t('palette.capture'), icon: Zap, hint: '⌘⇧Space', run: go(() => void shell.showCapture()) }]
        : []),
      { id: 'new-project', group: 'actions', label: t('palette.newProject'), icon: FolderKanban, run: go(() => setCreatingProject(true)) },
      {
        id: 'theme',
        group: 'actions',
        label: t('palette.toggleTheme', { theme: t(`palette.themes.${isDark ? 'light' : 'dark'}`) }),
        icon: isDark ? Sun : Moon,
        run: go(() => void setTheme.run(isDark ? 'light' : 'dark')),
      },
      {
        id: 'closed',
        group: 'actions',
        label: includeClosed ? t('palette.excludeClosed') : t('palette.includeClosed'),
        icon: ListFilter,
        hint: '⌥T',
        run: () => setIncludeClosed((value) => !value),
      },
    ];
    for (const project of projects ?? []) {
      for (const tab of TABS) {
        list.push({
          id: `project-${project.key}-${tab}`,
          group: 'projects',
          label: t('palette.projectTab', { project: project.name, tab: t(`palette.tabs.${tab}`) }),
          icon: null,
          color: project.color,
          hint: tab === 'board' ? project.key : undefined,
          run: go(() => void navigate({ to: '/projects/$key/$tab', params: { key: project.key, tab } })),
        });
      }
    }
    for (const section of SETTINGS_SECTIONS) {
      list.push({
        id: `settings-${section}`,
        group: 'settings',
        label: t(`settings.sections.${section}`),
        icon: Settings,
        run: go(() => void navigate({ to: '/settings/$section', params: { section } })),
      });
    }
    return list;
  }, [t, projects, isDark, includeClosed, navigate, openNewTicket]);

  const needle = text.toLowerCase();
  const visible = entries.filter((entry) => {
    if (mode === 'commands' && entry.group === 'projects') return false;
    if (mode === 'projects' && entry.group !== 'projects') return false;
    return !needle || entry.label.toLowerCase().includes(needle) || entry.hint?.toLowerCase().includes(needle);
  });
  const ticketResults = mode === 'all' && text ? (tickets ?? []) : [];
  const groups = (['navigation', 'projects', 'actions', 'settings'] as const)
    .map((group) => ({ group, items: visible.filter((entry) => entry.group === group).slice(0, group === 'projects' && !needle ? 8 : 40) }))
    .filter((group) => group.items.length > 0);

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
            onKeyDown={(event) => {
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
              {ticketResults.length > 0 && (
                <CommandPrimitive.Group heading={t('palette.groups.tickets')}>
                  {ticketResults.map((ticket) => {
                    const status = statusOf(config, ticket.status_id);
                    return (
                      <CommandPrimitive.Item
                        key={ticket.id}
                        value={`ticket-${ticket.key}`}
                        onSelect={go(() => openTicket(ticket.key))}
                        onKeyDown={(event) => {
                          if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
                            event.preventDefault();
                            close();
                            void navigate({ to: '/tickets/$key', params: { key: ticket.key } });
                          }
                        }}
                        className="flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-[13px] data-[selected=true]:bg-muted"
                      >
                        <TypeIcon type={typeOf(config, ticket.type_id)} size={20} />
                        <span className="font-mono text-[11px] text-muted-foreground">{ticket.key}</span>
                        <span className="flex-1 truncate">{ticket.title}</span>
                        {status && (
                          <span className="flex items-center gap-1.5 text-xs text-subtle">
                            <StatusDot color={status.color} />
                            {status.name}
                          </span>
                        )}
                      </CommandPrimitive.Item>
                    );
                  })}
                </CommandPrimitive.Group>
              )}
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
                <Kbd>⌘Enter</Kbd> {t('palette.hints.fullPage')}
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
