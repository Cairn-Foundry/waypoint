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

/**
 * The toast of a failed read. Reads fail together (the server is down, the session ended): one toast
 * per distinct message, however many queries share it.
 */
export function showReadError(error: unknown) {
  const message = errorMessage(error);
  toast.error(message, { id: `read:${message}` });
}
