// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// An in-memory WaypointClient for the tests of the front. Every name and value here is invented.
// Reads answer from the fixtures below; every call is recorded so a test checks what the view sent.

import type {
  Actor,
  ActorRef,
  Configuration,
  Milestone,
  Overview,
  Project,
  ProjectDetail,
  Ticket,
  TicketSummary,
  WaypointClient,
} from '@waypoint/client';

export const human: Actor = {
  id: 'a-human',
  kind: 'human',
  handle: 'sam-example',
  display_name: 'Sam Example',
  created_at: '2026-11-01T09:00:00.000Z',
};

export const agent: Actor = {
  id: 'a-agent',
  kind: 'agent',
  handle: 'demo-agent',
  display_name: 'demo-agent',
  created_at: '2026-11-02T09:00:00.000Z',
};

export const ref = (actor: Actor): ActorRef => ({
  id: actor.id,
  kind: actor.kind,
  handle: actor.handle,
  display_name: actor.display_name,
});

const status = (id: string, category: Configuration['statuses'][number]['category'], name: string, color: string, position: string, isDefault = true) => ({
  id,
  category,
  name,
  color,
  position,
  is_default: isDefault,
  archived_at: null,
});

export const configuration: Configuration = {
  statuses: [
    status('s-triage', 'triage', 'Inbox', '#71717A', 'B'),
    status('s-draft', 'draft', 'To refine', '#F59E0B', 'D'),
    status('s-ready', 'ready', 'Ready', '#2563EB', 'F'),
    status('s-progress', 'in_progress', 'In progress', '#7C3AED', 'H'),
    status('s-review', 'in_progress', 'In review', '#7C3AED', 'J', false),
    status('s-done', 'done', 'Done', '#16A34A', 'L'),
    status('s-cancelled', 'cancelled', 'Cancelled', '#A1A1AA', 'N'),
  ],
  types: [
    { id: 't-feature', name: 'Feature', icon: 'star', color: '#0D9488', template: '## Context\n', position: 'B', archived_at: null },
    { id: 't-bug', name: 'Bug', icon: 'bug', color: '#DC2626', template: '## Observed\n', position: 'D', archived_at: null },
  ],
  custom_fields: [
    {
      id: 'f-effort',
      key: 'effort',
      name: 'Effort',
      field_type: 'select',
      options: [
        { id: 'o-s', name: 'S', color: '#71717A' },
        { id: 'o-m', name: 'M', color: '#71717A' },
      ],
      type_ids: [],
      required_for_ready: false,
      show_on_card: true,
      position: 'B',
      archived_at: null,
    },
  ],
  labels: [
    { id: 'l-ui', project_id: 'p-demo', name: 'interface', color: '#0EA5E9' },
    { id: 'l-global', project_id: null, name: 'tech-debt', color: '#A855F7' },
  ],
  settings: {
    dor: { description: true, acceptance_criterion: true, repository: true, milestone: false },
    stale_ticket_days: 7,
    stale_project_days: 14,
    capture_shortcut: 'CommandOrControl+Shift+Space',
  },
  limits: { statuses_per_category: 6, ticket_types: 10, active_custom_fields: 20, fields_on_card: 4 },
  active_dor_rules: ['project', 'description', 'acceptance_criterion', 'repository', 'required_fields'],
};

export const project: Project = {
  id: 'p-demo',
  key: 'DEMO',
  name: 'Demo app',
  description: 'A sample project.',
  color: '#0EA5E9',
  icon: 'folder',
  default_type_id: null,
  is_favorite: false,
  archived_at: null,
  created_at: '2026-11-01T09:00:00.000Z',
  repositories: [
    { id: 'r-app', project_id: 'p-demo', name: 'demo-app', remote_url: 'https://git.example.com/demo/app.git', local_path: null, default_branch: 'main' },
  ],
  counts: { triage: 0, draft: 1, ready: 1, in_progress: 1, done: 0, cancelled: 0 },
  last_activity_at: '2026-11-27T10:00:00.000Z',
  is_stale: false,
};

export const milestone: Milestone = {
  id: 'm-first',
  project_id: 'p-demo',
  project_key: 'DEMO',
  name: 'First cut',
  goal: 'A usable first version.',
  start_date: '2026-11-01',
  target_date: '2026-12-15',
  state: 'active',
  position: 'B',
  archived_at: null,
  progress: { done: 1, total: 3 },
  is_late: false,
};

export function summary(overrides: Partial<TicketSummary> = {}): TicketSummary {
  return {
    id: 'tk-1',
    key: 'DEMO-1',
    title: 'Order queue for the tables',
    project_id: 'p-demo',
    project_key: 'DEMO',
    type_id: 't-feature',
    status_id: 's-ready',
    category: 'ready',
    priority: 'high',
    milestone_id: 'm-first',
    repository_id: 'r-app',
    assignees: [],
    label_ids: ['l-ui'],
    is_blocked: false,
    is_stale: false,
    is_dor_met: true,
    criteria_done: 0,
    criteria_total: 2,
    subtasks_done: 0,
    subtasks_total: 0,
    card_fields: { effort: 'o-m' },
    position: 'V',
    created_at: '2026-11-20T09:00:00.000Z',
    updated_at: '2026-11-27T09:00:00.000Z',
    status_changed_at: '2026-11-27T09:00:00.000Z',
    ...overrides,
  };
}

export const tickets: TicketSummary[] = [
  summary(),
  summary({ id: 'tk-2', key: 'DEMO-2', title: 'Sound effects', status_id: 's-draft', category: 'draft', priority: 'low', position: 'V', label_ids: [] }),
  summary({
    id: 'tk-3',
    key: 'DEMO-3',
    title: 'Save the game at the end of a round',
    status_id: 's-progress',
    category: 'in_progress',
    priority: 'urgent',
    assignees: [ref(agent)],
    position: 'X',
    milestone_id: null,
  }),
];

export function fullTicket(overrides: Partial<Ticket> = {}): Ticket {
  return {
    id: 'tk-1',
    key: 'DEMO-1',
    title: 'Order queue for the tables',
    description: '## Context\n\nTables wait in line.',
    project_id: 'p-demo',
    project_key: 'DEMO',
    type_id: 't-feature',
    status_id: 's-ready',
    category: 'ready',
    priority: 'high',
    milestone_id: 'm-first',
    repository: project.repositories[0] ?? null,
    blocked_manual: false,
    blocked_reason: null,
    is_blocked: false,
    is_stale: false,
    position: 'V',
    created_by: ref(human),
    created_at: '2026-11-20T09:00:00.000Z',
    updated_at: '2026-11-27T09:00:00.000Z',
    status_changed_at: '2026-11-27T09:00:00.000Z',
    started_at: null,
    completed_at: null,
    deleted_at: null,
    assignees: [],
    labels: [configuration.labels[0]!],
    checklist: [
      { id: 'c-1', kind: 'criterion', text: 'Orders show in arrival order', checked: true, position: 'B' },
      { id: 'c-2', kind: 'criterion', text: 'An impatient table moves up', checked: false, position: 'D' },
      { id: 'c-3', kind: 'subtask', text: 'Model the queue', checked: false, position: 'F' },
    ],
    depends_on: [],
    blocks: [{ key: 'DEMO-3', title: 'Save the game at the end of a round', category: 'in_progress' }],
    links: [{ id: 'k-1', kind: 'merge_request', url: 'https://git.example.com/demo/app/-/merge_requests/4', title: 'MR 4' }],
    custom_fields: { effort: 'o-m' },
    dor: {
      is_met: true,
      checks: configuration.active_dor_rules.map((rule) => ({ rule, is_met: true, missing_fields: [] })),
    },
    comments: [
      { id: 'cm-1', author: ref(agent), body: 'Picked up the context.', created_at: '2026-11-27T10:00:00.000Z', edited_at: null },
    ],
    aliases: [],
    ...overrides,
  };
}

const overview: Overview = {
  projects: [{ project, active_milestone: milestone, heat: Array(14).fill(0), next_ready: tickets[0] ?? null }],
  ready: [tickets[0]!],
  in_progress: [tickets[2]!],
  watch: [],
  inbox_count: 0,
  milestones: [milestone],
};

const detail: ProjectDetail = { project, milestones: [milestone], labels: configuration.labels };

export type Call = [method: string, args: unknown[]];

/** A WaypointClient over the fixtures. Writes are recorded in `calls` and answer with a ticket. */
export function createFakeClient(overrides: Partial<WaypointClient> = {}) {
  const calls: Call[] = [];
  const reads: Partial<WaypointClient> = {
    overview: async () => overview,
    configuration: async () => configuration,
    listProjects: async () => [project],
    getProject: async () => detail,
    listMilestones: async () => [milestone],
    listTickets: async () => ({ items: tickets, next_cursor: null, total: tickets.length }),
    getTicket: async (key) => fullTicket({ key }),
    ticketActivity: async () => [
      {
        id: 1,
        actor: ref(human),
        entity_type: 'ticket',
        entity_id: 'tk-1',
        ticket_id: 'tk-1',
        project_id: 'p-demo',
        kind: 'ticket.created',
        payload: {},
        created_at: '2026-11-20T09:00:00.000Z',
      },
    ],
    search: async () => tickets,
    actors: async () => [human, agent],
    currentActor: async () => human,
    myPreferences: async () => ({ theme: 'light', language: 'en' }),
    actorActivity: async () => [],
    subscribe: () => () => {},
  };
  const client = new Proxy({} as WaypointClient, {
    get(_target, name: string) {
      const own = (overrides as Record<string, unknown>)[name] ?? (reads as Record<string, unknown>)[name];
      return (...args: unknown[]) => {
        calls.push([name, args]);
        if (typeof own === 'function') return (own as (...a: unknown[]) => unknown)(...args);
        return Promise.resolve(fullTicket());
      };
    },
  });
  return { client, calls };
}
