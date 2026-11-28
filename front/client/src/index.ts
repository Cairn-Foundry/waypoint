// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The only way the front reaches the core. A transport carries the calls: Tauri IPC on the desktop,
// HTTP for a remote profile or the web version; the methods and their types stay the same.

import type {
  ActivityEvent,
  ActorActivity,
  Actor,
  CaptureInput,
  ChecklistKind,
  ConfigFile,
  Configuration,
  CustomField,
  CustomFieldPatch,
  ErrorBody,
  Label,
  LabelPatch,
  LinkKind,
  Milestone,
  MilestonePatch,
  MoveTicket,
  NewCustomField,
  NewLabel,
  NewMilestone,
  NewProject,
  NewRepository,
  NewStatus,
  NewTicket,
  NewTicketType,
  Overview,
  Page,
  Preferences,
  PreferencesPatch,
  Project,
  ProjectDetail,
  ProjectPatch,
  Repository,
  RepositoryPatch,
  Settings,
  SettingsPatch,
  Status,
  StatusPatch,
  Ticket,
  TicketFilter,
  TicketPatch,
  TicketSummary,
  TicketType,
  TicketTypePatch,
  Activity,
} from './contract';

export type * from './contract';

export type Unsubscribe = () => void;

/** Carries one call of the core and the stream of changes. */
export interface Transport {
  call(method: string, params: Record<string, unknown>): Promise<unknown>;
  subscribe(onChange: (events: ActivityEvent[]) => void): Unsubscribe;
}

/** A refused call: the stable code of the core and its message. */
export class WaypointError extends Error {
  readonly body: ErrorBody;

  constructor(body: ErrorBody) {
    super(body.message);
    this.name = 'WaypointError';
    this.body = body;
  }

  get code() {
    return this.body.code;
  }
}

export function isErrorBody(value: unknown): value is ErrorBody {
  return typeof value === 'object' && value !== null && 'code' in value && 'message' in value;
}

/** Any rejection as a WaypointError: a body of the core keeps its code, anything else is `internal`. */
export function toWaypointError(error: unknown): WaypointError {
  if (error instanceof WaypointError) return error;
  if (isErrorBody(error)) return new WaypointError(error);
  return new WaypointError({ code: 'internal', message: String(error) });
}

export interface WaypointClient {
  overview(): Promise<Overview>;
  configuration(): Promise<Configuration>;
  listProjects(includeArchived?: boolean): Promise<Project[]>;
  getProject(key: string): Promise<ProjectDetail>;
  listMilestones(project?: string): Promise<Milestone[]>;
  listTickets(filter: TicketFilter): Promise<Page<TicketSummary>>;
  getTicket(key: string): Promise<Ticket>;
  ticketActivity(key: string): Promise<Activity[]>;
  search(text: string, includeClosed?: boolean, limit?: number): Promise<TicketSummary[]>;
  actors(): Promise<Actor[]>;
  /** The actor this client acts as: the signed-in member on a server, the local human on the desktop. */
  currentActor(): Promise<Actor>;
  /** The theme and the language of the caller alone; nobody else reads or changes them. */
  myPreferences(): Promise<Preferences>;
  actorActivity(): Promise<ActorActivity[]>;
  exportConfig(): Promise<ConfigFile>;

  capture(input: CaptureInput): Promise<Ticket>;
  createProject(input: NewProject): Promise<Project>;
  updateProject(key: string, patch: ProjectPatch): Promise<Project>;
  archiveProject(key: string, archived: boolean): Promise<Project>;
  addRepository(project: string, repository: NewRepository): Promise<Repository>;
  updateRepository(id: string, patch: RepositoryPatch): Promise<Repository>;
  removeRepository(id: string): Promise<void>;
  createMilestone(input: NewMilestone): Promise<Milestone>;
  updateMilestone(id: string, patch: MilestonePatch): Promise<Milestone>;
  archiveMilestone(id: string, archived: boolean): Promise<Milestone>;
  moveMilestone(id: string, after: string | null): Promise<Milestone>;
  createTickets(project: string, tickets: NewTicket[]): Promise<Ticket[]>;
  updateTicket(key: string, patch: TicketPatch): Promise<Ticket>;
  setStatus(key: string, status: string, options?: { force?: boolean; reason?: string }): Promise<Ticket>;
  moveTicket(input: MoveTicket): Promise<Ticket>;
  claimTicket(key: string): Promise<Ticket>;
  releaseTicket(key: string, reason?: string): Promise<Ticket>;
  addComment(key: string, body: string): Promise<Ticket>;
  editComment(id: string, body: string): Promise<Ticket>;
  deleteComment(id: string): Promise<Ticket>;
  addChecklistItem(key: string, kind: ChecklistKind, text: string): Promise<Ticket>;
  updateChecklistItem(
    key: string,
    itemId: string,
    change: { text?: string; checked?: boolean; after?: string | null },
  ): Promise<Ticket>;
  removeChecklistItem(key: string, itemId: string): Promise<Ticket>;
  addLink(key: string, url: string, kind: LinkKind, title?: string): Promise<Ticket>;
  removeLink(id: string): Promise<Ticket>;
  addDependency(key: string, dependsOn: string): Promise<Ticket>;
  removeDependency(key: string, dependsOn: string): Promise<Ticket>;
  deleteTicket(key: string): Promise<void>;
  restoreTicket(key: string): Promise<Ticket>;
  emptyTrash(): Promise<number>;

  createStatus(input: NewStatus): Promise<Status>;
  updateStatus(id: string, patch: StatusPatch): Promise<Status>;
  moveStatus(id: string, after: string | null): Promise<Status>;
  createTicketType(input: NewTicketType): Promise<TicketType>;
  updateTicketType(id: string, patch: TicketTypePatch): Promise<TicketType>;
  createCustomField(input: NewCustomField): Promise<CustomField>;
  updateCustomField(id: string, patch: CustomFieldPatch): Promise<CustomField>;
  deleteCustomField(id: string): Promise<void>;
  removeFieldOption(fieldId: string, optionId: string, replacement: string | null): Promise<CustomField>;
  createLabel(input: NewLabel): Promise<Label>;
  updateLabel(id: string, patch: LabelPatch): Promise<Label>;
  deleteLabel(id: string): Promise<void>;
  updateSettings(patch: SettingsPatch): Promise<Settings>;
  importConfig(file: ConfigFile): Promise<Configuration>;
  renameActor(id: string, displayName: string): Promise<Actor>;
  updateMyPreferences(patch: PreferencesPatch): Promise<Preferences>;

  /** Called with the activity written by anyone (this app, the MCP, the CLI) since the last call. */
  subscribe(onChange: (events: ActivityEvent[]) => void): Unsubscribe;
}

/** Drops the keys whose value is `undefined`, so an absent option never reaches the core as `null`. */
function compact(params: Record<string, unknown>): Record<string, unknown> {
  return Object.fromEntries(Object.entries(params).filter(([, value]) => value !== undefined));
}

export function createClient(transport: Transport): WaypointClient {
  const call = <T>(method: string, params: Record<string, unknown> = {}) =>
    transport.call(method, compact(params)) as Promise<T>;
  return {
    overview: () => call('overview'),
    configuration: () => call('configuration'),
    listProjects: (includeArchived = false) => call('list_projects', { include_archived: includeArchived }),
    getProject: (key) => call('get_project', { key }),
    listMilestones: (project) => call('list_milestones', { project }),
    listTickets: (filter) => call('list_tickets', { ...filter }),
    getTicket: (key) => call('get_ticket', { key }),
    ticketActivity: (key) => call('ticket_activity', { key }),
    search: (text, includeClosed = false, limit = 20) =>
      call('search', { text, include_closed: includeClosed, limit }),
    actors: () => call('actors'),
    currentActor: () => call('current_actor'),
    myPreferences: () => call('my_preferences'),
    actorActivity: () => call('actor_activity'),
    exportConfig: () => call('export_config'),

    capture: (input) => call('capture', { ...input }),
    createProject: (input) => call('create_project', { ...input }),
    updateProject: (key, patch) => call('update_project', { id: key, patch }),
    archiveProject: (key, archived) => call('archive_project', { key, archived }),
    addRepository: (project, repository) => call('add_repository', { project, repository }),
    updateRepository: (id, patch) => call('update_repository', { id, patch }),
    removeRepository: (id) => call('remove_repository', { id }),
    createMilestone: (input) => call('create_milestone', { ...input }),
    updateMilestone: (id, patch) => call('update_milestone', { id, patch }),
    archiveMilestone: (id, archived) => call('archive_milestone', { id, archived }),
    moveMilestone: (id, after) => call('move_milestone', { id, after }),
    createTickets: (project, tickets) => call('create_tickets', { project, tickets }),
    updateTicket: (key, patch) => call('update_ticket', { id: key, patch }),
    setStatus: (key, status, options = {}) =>
      call('set_status', { key, status, force: options.force ?? false, reason: options.reason }),
    moveTicket: (input) => call('move_ticket', { ...input }),
    claimTicket: (key) => call('claim_ticket', { key }),
    releaseTicket: (key, reason) => call('release_ticket', { key, reason }),
    addComment: (key, body) => call('add_comment', { key, body }),
    editComment: (id, body) => call('edit_comment', { id, body }),
    deleteComment: (id) => call('delete_comment', { id }),
    addChecklistItem: (key, kind, text) => call('add_checklist_item', { key, kind, text }),
    updateChecklistItem: (key, itemId, change) => call('update_checklist_item', { key, item_id: itemId, ...change }),
    removeChecklistItem: (key, itemId) => call('remove_checklist_item', { key, item_id: itemId }),
    addLink: (key, url, kind, title) => call('add_link', { key, url, kind, title }),
    removeLink: (id) => call('remove_link', { id }),
    addDependency: (key, dependsOn) => call('add_dependency', { key, depends_on: dependsOn }),
    removeDependency: (key, dependsOn) => call('remove_dependency', { key, depends_on: dependsOn }),
    deleteTicket: (key) => call('delete_ticket', { key }),
    restoreTicket: (key) => call('restore_ticket', { key }),
    emptyTrash: () => call('empty_trash'),

    createStatus: (input) => call('create_status', { ...input }),
    updateStatus: (id, patch) => call('update_status', { id, patch }),
    moveStatus: (id, after) => call('move_status', { id, after }),
    createTicketType: (input) => call('create_ticket_type', { ...input }),
    updateTicketType: (id, patch) => call('update_ticket_type', { id, patch }),
    createCustomField: (input) => call('create_custom_field', { ...input }),
    updateCustomField: (id, patch) => call('update_custom_field', { id, patch }),
    deleteCustomField: (id) => call('delete_custom_field', { id }),
    removeFieldOption: (fieldId, optionId, replacement) =>
      call('remove_field_option', { field_id: fieldId, option_id: optionId, replacement }),
    createLabel: (input) => call('create_label', { ...input }),
    updateLabel: (id, patch) => call('update_label', { id, patch }),
    deleteLabel: (id) => call('delete_label', { id }),
    updateSettings: (patch) => call('update_settings', { ...patch }),
    importConfig: (file) => call('import_config', { ...file }),
    renameActor: (id, displayName) => call('rename_actor', { id, display_name: displayName }),
    updateMyPreferences: (patch) => call('update_my_preferences', { ...patch }),

    subscribe: (onChange) => transport.subscribe(onChange),
  };
}
