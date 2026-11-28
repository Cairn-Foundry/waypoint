// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The toolbar shared by the board and the list: active filters as chips, a menu to add one, the
// text search (`/` focuses it), and the extra controls of each view.

import type { Priority, ProjectDetail } from '@waypoint/client';
import { Plus, Search, X } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { isTyping } from '@/lib/keyboard';
import { useActors, useConfiguration } from '@/lib/queries';
import { PRIORITIES } from '@/components/ticket/pickers';

import { emptyFilters, hasFilters, type Filters } from './filters';

const chip = 'inline-flex h-8 items-center gap-1.5 rounded-lg border bg-card px-2.5 text-xs font-medium';

export function ProjectToolbar({
  detail,
  filters,
  onFilters,
  children,
}: {
  detail: ProjectDetail;
  filters: Filters;
  onFilters: (filters: Filters) => void;
  children?: React.ReactNode;
}) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const { data: actors } = useActors();
  const search = useRef<HTMLInputElement>(null);
  const set = (patch: Partial<Filters>) => onFilters({ ...filters, ...patch });

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === '/' && !isTyping(event) && !document.querySelector('[role="dialog"]')) {
        event.preventDefault();
        search.current?.focus();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const types = config?.types.filter((x) => !x.archived_at) ?? [];
  const milestones = detail.milestones.filter((m) => !m.archived_at);
  const active: Array<{ name: string; value: string; clear: Partial<Filters> }> = [];
  if (filters.type) active.push({ name: t('project.toolbar.type'), value: types.find((x) => x.id === filters.type)?.name ?? '', clear: { type: null } });
  if (filters.priority) active.push({ name: t('project.toolbar.priority'), value: t(`common.priorities.${filters.priority}`), clear: { priority: null } });
  if (filters.label) active.push({ name: t('project.toolbar.label'), value: detail.labels.find((l) => l.id === filters.label)?.name ?? '', clear: { label: null } });
  if (filters.assignee) active.push({ name: t('project.toolbar.assignee'), value: actors?.find((a) => a.id === filters.assignee)?.display_name ?? '', clear: { assignee: null } });
  if (filters.milestone) active.push({ name: t('project.toolbar.milestone'), value: milestones.find((m) => m.id === filters.milestone)?.name ?? '', clear: { milestone: null } });
  if (filters.blocked !== null) active.push({ name: t('common.blocked'), value: filters.blocked ? t('project.toolbar.blocked') : t('project.toolbar.notBlocked'), clear: { blocked: null } });

  return (
    <div className="flex flex-wrap items-center gap-2">
      {active.map((filter) => (
        <span key={filter.name} className={chip}>
          {filter.name} : {filter.value}
          <button
            type="button"
            aria-label={t('project.toolbar.removeFilter', { name: filter.name })}
            className="grid size-4 place-items-center rounded text-muted-foreground hover:bg-muted"
            onClick={() => set(filter.clear)}
          >
            <X size={12} aria-hidden="true" />
          </button>
        </span>
      ))}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button type="button" className={`${chip} border-dashed text-subtle`}>
            <Plus size={13} aria-hidden="true" />
            {t('project.toolbar.filter')}
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start">
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>{t('project.toolbar.type')}</DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
              {types.map((type) => (
                <DropdownMenuItem key={type.id} onSelect={() => set({ type: type.id })}>
                  {type.name}
                </DropdownMenuItem>
              ))}
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>{t('project.toolbar.priority')}</DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
              {PRIORITIES.map((priority: Priority) => (
                <DropdownMenuItem key={priority} onSelect={() => set({ priority })}>
                  {t(`common.priorities.${priority}`)}
                </DropdownMenuItem>
              ))}
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          {detail.labels.length > 0 && (
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>{t('project.toolbar.label')}</DropdownMenuSubTrigger>
              <DropdownMenuSubContent>
                {detail.labels.map((label) => (
                  <DropdownMenuItem key={label.id} onSelect={() => set({ label: label.id })}>
                    {label.name}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          )}
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>{t('project.toolbar.assignee')}</DropdownMenuSubTrigger>
            <DropdownMenuSubContent>
              {(actors ?? []).map((actor) => (
                <DropdownMenuItem key={actor.id} onSelect={() => set({ assignee: actor.id })}>
                  {actor.display_name}
                </DropdownMenuItem>
              ))}
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          {milestones.length > 0 && (
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>{t('project.toolbar.milestone')}</DropdownMenuSubTrigger>
              <DropdownMenuSubContent>
                {milestones.map((milestone) => (
                  <DropdownMenuItem key={milestone.id} onSelect={() => set({ milestone: milestone.id })}>
                    {milestone.name}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          )}
          <DropdownMenuItem onSelect={() => set({ blocked: true })}>{t('project.toolbar.blocked')}</DropdownMenuItem>
          <DropdownMenuItem onSelect={() => set({ blocked: false })}>{t('project.toolbar.notBlocked')}</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {hasFilters(filters) && (
        <button type="button" className="text-xs text-muted-foreground hover:text-foreground" onClick={() => onFilters(emptyFilters)}>
          {t('project.toolbar.clear')}
        </button>
      )}
      {children}
      <label className="ml-auto flex h-8 w-60 items-center gap-2 rounded-lg border bg-card px-2.5 text-xs">
        <Search size={13} aria-hidden="true" className="text-muted-foreground" />
        <span className="sr-only">{t('project.toolbar.search')}</span>
        <input
          ref={search}
          type="search"
          placeholder={t('common.search')}
          className="min-w-0 flex-1 bg-transparent outline-none"
          value={filters.text}
          onChange={(event) => set({ text: event.target.value })}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              event.stopPropagation();
              (event.target as HTMLInputElement).blur();
            }
          }}
        />
        <kbd className="font-mono text-[11px] text-muted-foreground">/</kbd>
      </label>
    </div>
  );
}

export const toolbarChip = chip;
