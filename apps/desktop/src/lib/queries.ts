// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The cache of the front: one query per read of the core, refreshed by the activity stream.

import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from '@tanstack/react-query';
import { WaypointError, type ActivityEvent, type TicketFilter, type WaypointClient } from '@waypoint/client';
import { useEffect } from 'react';
import { toast } from 'sonner';

import { useClient } from '@/lib/client';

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
  actorActivity: ['actor-activity'] as const,
  search: (text: string, includeClosed: boolean) => ['search', text, includeClosed] as const,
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
    placeholderData: keepPreviousData,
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

/** Refreshes what an activity batch may have changed. Configuration changes reach every view. */
export function invalidateFor(queryClient: QueryClient, events: ActivityEvent[]) {
  if (events.length === 0) return;
  const touchesConfig = events.some((e) =>
    ['status', 'ticket_type', 'custom_field', 'label', 'settings'].includes(e.entity_type),
  );
  if (touchesConfig) void queryClient.invalidateQueries({ queryKey: keys.configuration });
  void queryClient.invalidateQueries({ predicate: (query) => query.queryKey[0] !== 'configuration' });
}

/** Listens to the activity stream of the shell and keeps the cache fresh. */
export function useActivitySync() {
  const client = useClient();
  const queryClient = useQueryClient();
  useEffect(() => client.subscribe((events) => invalidateFor(queryClient, events)), [client, queryClient]);
}

/** The message a refused call shows: the core already words it for a person. */
export function errorMessage(error: unknown): string {
  if (error instanceof WaypointError) return error.message;
  return error instanceof Error ? error.message : String(error);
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
      toast.error(errorMessage(error));
    },
  });
  return {
    run: (...args: TArgs) => mutation.mutateAsync(args).catch(() => undefined),
    isPending: mutation.isPending,
  };
}
