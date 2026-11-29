// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// How a refused call reaches the person: the core and the shell already word their errors for them.

import { isErrorBody, WaypointError } from '@waypoint/client';
import { toast } from 'sonner';

/** The message of a refusal: a WaypointError, a body rejected by a shell command, or anything thrown. */
export function errorMessage(error: unknown): string {
  if (error instanceof Error || isErrorBody(error)) return error.message;
  return String(error);
}

/** Whether the core answered that the thing asked for does not exist (deleted, in the trash, never was). */
export function isNotFound(error: unknown): boolean {
  const body = error instanceof WaypointError ? error.body : error;
  return isErrorBody(body) && body.code === 'not_found';
}

/** The toast every failed action shows. */
export function showError(error: unknown) {
  toast.error(errorMessage(error));
}

// The reads whose screen already says the thing is gone: a toast would repeat it, typically right
// after a delete, when the refresh re-reads what no longer exists.
const SCREENS_THAT_SAY_GONE = new Set(['ticket', 'activity', 'project']);

/**
 * The toast of a failed read. Reads fail together (the server is down, the session ended): one toast
 * per distinct message, however many queries share it.
 */
export function showReadError(error: unknown, query?: { queryKey: readonly unknown[] }) {
  if (isNotFound(error) && SCREENS_THAT_SAY_GONE.has(String(query?.queryKey[0]))) return;
  const message = errorMessage(error);
  toast.error(message, { id: `read:${message}` });
}
