// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The cache of the front: one query per read of the core, refreshed by the activity stream.
//
// To add a read: a key in `keys` (its first element names it), then a `use...` hook below. Writes go
// through `useAction`, which refreshes every read; the activity stream refreshes them again when the
// MCP or the CLI writes. Only the configuration waits for a change of its own entities.

import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from '@tanstack/react-query';
import type { ActivityEvent, TicketFilter, WaypointClient } from '@waypoint/client';
import { listTokens, type HttpOptions } from '@waypoint/client/http';
import { useEffect } from 'react';

import { useClient } from '@/lib/client';
import { showError } from '@/lib/errors';
import { isDesktop, profiles, shell } from '@/lib/shell';

export const keys = {
  overview: ['overview'] as const,
  configuration: ['configuration'] as const,
  projects: (includeArchived: boolean) => ['projects', includeArchived] as const,
  project: (key: string) => ['project', key] as const,
  milestones: (project: string | undefined) => ['milestones', project ?? '*'] as const,
  tickets: (filter: TicketFilter) => ['tickets', filter] as const,
  ticket: (key: string) => ['ticket', key] as const,
  activity: (key: string) => ['activity', key] as const,
  actors: ['actors'] as const,
  currentActor: ['current-actor'] as const,
  myPreferences: ['my-preferences'] as const,
  actorActivity: ['actor-activity'] as const,
  search: (text: string, includeClosed: boolean) => ['search', text, includeClosed] as const,
  // Not reads of the core: the shell and the auth routes of the server answer them.
  appInfo: ['app-info'] as const,
  profiles: ['profiles'] as const,
  tokens: ['tokens'] as const,
};

export function useOverview() {
  const client = useClient();
  return useQuery({ queryKey: keys.overview, queryFn: () => client.overview() });
}

export function useConfiguration() {
  const client = useClient();
  return useQuery({ queryKey: keys.configuration, queryFn: () => client.configuration(), staleTime: 60_000 });
}

export function useProjects(includeArchived = false) {
  const client = useClient();
  return useQuery({ queryKey: keys.projects(includeArchived), queryFn: () => client.listProjects(includeArchived) });
}

export function useProject(key: string) {
  const client = useClient();
  return useQuery({ queryKey: keys.project(key), queryFn: () => client.getProject(key), enabled: key.length > 0 });
}

export function useMilestones(project?: string) {
  const client = useClient();
  return useQuery({ queryKey: keys.milestones(project), queryFn: () => client.listMilestones(project) });
}

/** Every ticket matching a filter: pages are fetched until the end, lists stay complete. */
export function useTickets(filter: TicketFilter, enabled = true) {
  const client = useClient();
  return useQuery({
    queryKey: keys.tickets(filter),
    queryFn: async () => {
      const first = await client.listTickets({ ...filter, limit: 1000 });
      const items = [...first.items];
      let cursor = first.next_cursor;
      while (cursor) {
        const page = await client.listTickets({ ...filter, limit: 1000, cursor });
        items.push(...page.items);
        cursor = page.next_cursor;
      }
      return items;
    },
    // A new filter of the same project keeps its cards meanwhile; another project never shows them.
    placeholderData: (previous, previousQuery) =>
      previousQuery?.queryKey[1].project === filter.project ? previous : undefined,
    enabled,
  });
}

export function useTicket(key: string | null) {
  const client = useClient();
  return useQuery({
    queryKey: keys.ticket(key ?? ''),
    queryFn: () => client.getTicket(key ?? ''),
    enabled: !!key,
  });
}

export function useTicketActivity(key: string | null) {
  const client = useClient();
  return useQuery({
    queryKey: keys.activity(key ?? ''),
    queryFn: () => client.ticketActivity(key ?? ''),
    enabled: !!key,
  });
}

export function useActors() {
  const client = useClient();
  return useQuery({ queryKey: keys.actors, queryFn: () => client.actors() });
}

/** The actor this front acts as; compare ids with it, never pick "the" human of a shared workspace. */
export function useCurrentActor() {
  const client = useClient();
  return useQuery({ queryKey: keys.currentActor, queryFn: () => client.currentActor(), staleTime: Infinity });
}

/** The theme and the language of the caller, never those of another member. */
export function useMyPreferences() {
  const client = useClient();
  return useQuery({ queryKey: keys.myPreferences, queryFn: () => client.myPreferences() });
}

export function useActorActivity() {
  const client = useClient();
  return useQuery({ queryKey: keys.actorActivity, queryFn: () => client.actorActivity() });
}

export function useSearch(text: string, includeClosed: boolean) {
  const client = useClient();
  return useQuery({
    queryKey: keys.search(text, includeClosed),
    queryFn: () => client.search(text, includeClosed, 20),
    enabled: text.trim().length > 0,
    placeholderData: keepPreviousData,
  });
}

/** The facts only the desktop shell knows (paths, backups); nothing outside the shell. */
export function useAppInfo() {
  return useQuery({ queryKey: keys.appInfo, queryFn: () => shell.appInfo(), enabled: isDesktop() });
}

/** The remote profiles the shell keeps. */
export function useProfiles() {
  return useQuery({ queryKey: keys.profiles, queryFn: () => profiles.list() });
}

/** The personal access tokens of the member signed in to the web version. */
export function useTokens(http: HttpOptions) {
  return useQuery({ queryKey: keys.tokens, queryFn: () => listTokens(http) });
}

/** Refreshes what an activity batch may have changed. Configuration changes reach every view. */
export function invalidateFor(queryClient: QueryClient, events: ActivityEvent[]) {
  if (events.length === 0) return;
  const touchesConfig = events.some((e) =>
    ['status', 'ticket_type', 'custom_field', 'label', 'settings'].includes(e.entity_type),
  );
  if (touchesConfig) void queryClient.invalidateQueries({ queryKey: keys.configuration });
  void queryClient.invalidateQueries({ predicate: (query) => query.queryKey[0] !== keys.configuration[0] });
}

/** Listens to the activity stream of the shell and keeps the cache fresh. */
export function useActivitySync() {
  const client = useClient();
  const queryClient = useQueryClient();
  useEffect(() => client.subscribe((events) => invalidateFor(queryClient, events)), [client, queryClient]);
}

/**
 * A write of the core. On success every read is refreshed (the activity stream would do it a second
 * later; this keeps the screen instant). On failure a toast says why, unless `onError` handles it.
 */
export function useAction<TArgs extends unknown[], TResult>(
  run: (client: WaypointClient, ...args: TArgs) => Promise<TResult>,
  options: { onSuccess?: (result: TResult) => void; onError?: (error: unknown) => boolean | void } = {},
) {
  const client = useClient();
  const queryClient = useQueryClient();
  const mutation = useMutation({
    mutationFn: (args: TArgs) => run(client, ...args),
    onSuccess: (result) => {
      void queryClient.invalidateQueries();
      options.onSuccess?.(result);
    },
    onError: (error) => {
      if (options.onError?.(error) === true) return;
      showError(error);
    },
  });
  return {
    run: (...args: TArgs) => mutation.mutateAsync(args).catch(() => undefined),
    isPending: mutation.isPending,
  };
}
