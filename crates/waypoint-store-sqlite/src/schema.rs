// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The schema, as an ordered list of migrations: `PRAGMA user_version` says how many have run.

pub const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE actor (
  id           TEXT PRIMARY KEY,
  kind         TEXT NOT NULL CHECK (kind IN ('human', 'agent')),
  handle       TEXT NOT NULL UNIQUE,
  display_name TEXT NOT NULL,
  created_at   TEXT NOT NULL
);

CREATE TABLE setting (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE status (
  id          TEXT PRIMARY KEY,
  category    TEXT NOT NULL CHECK (category IN ('triage', 'draft', 'ready', 'in_progress', 'done', 'cancelled')),
  name        TEXT NOT NULL,
  color       TEXT NOT NULL,
  position    TEXT NOT NULL,
  is_default  INTEGER NOT NULL DEFAULT 0,
  archived_at TEXT
);

CREATE TABLE ticket_type (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  icon        TEXT NOT NULL,
  color       TEXT NOT NULL,
  template    TEXT NOT NULL DEFAULT '',
  position    TEXT NOT NULL,
  archived_at TEXT
);

CREATE TABLE custom_field (
  id                 TEXT PRIMARY KEY,
  key                TEXT NOT NULL UNIQUE,
  name               TEXT NOT NULL,
  type               TEXT NOT NULL,
  options            TEXT NOT NULL DEFAULT '[]',
  type_ids           TEXT NOT NULL DEFAULT '[]',
  required_for_ready INTEGER NOT NULL DEFAULT 0,
  show_on_card       INTEGER NOT NULL DEFAULT 0,
  position           TEXT NOT NULL,
  archived_at        TEXT
);

CREATE TABLE project (
  id              TEXT PRIMARY KEY,
  key             TEXT NOT NULL UNIQUE,
  name            TEXT NOT NULL,
  description     TEXT NOT NULL DEFAULT '',
  color           TEXT NOT NULL,
  icon            TEXT NOT NULL,
  default_type_id TEXT REFERENCES ticket_type(id),
  is_favorite     INTEGER NOT NULL DEFAULT 0,
  ticket_seq      INTEGER NOT NULL DEFAULT 0,
  archived_at     TEXT,
  created_at      TEXT NOT NULL
);

CREATE TABLE repository (
  id             TEXT PRIMARY KEY,
  project_id     TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
  name           TEXT NOT NULL,
  remote_url     TEXT NOT NULL DEFAULT '',
  local_path     TEXT,
  default_branch TEXT NOT NULL DEFAULT 'main'
);
CREATE INDEX repository_project ON repository(project_id);

CREATE TABLE milestone (
  id          TEXT PRIMARY KEY,
  project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  goal        TEXT NOT NULL DEFAULT '',
  start_date  TEXT,
  target_date TEXT,
  state       TEXT NOT NULL CHECK (state IN ('planned', 'active', 'done', 'cancelled')),
  position    TEXT NOT NULL,
  archived_at TEXT
);
CREATE INDEX milestone_project ON milestone(project_id);

CREATE TABLE label (
  id         TEXT PRIMARY KEY,
  project_id TEXT REFERENCES project(id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  color      TEXT NOT NULL
);

CREATE TABLE ticket (
  id                TEXT PRIMARY KEY,
  project_id        TEXT REFERENCES project(id),
  number            INTEGER NOT NULL,
  title             TEXT NOT NULL,
  description       TEXT NOT NULL DEFAULT '',
  type_id           TEXT NOT NULL REFERENCES ticket_type(id),
  status_id         TEXT NOT NULL REFERENCES status(id),
  priority          TEXT NOT NULL DEFAULT 'none',
  milestone_id      TEXT REFERENCES milestone(id) ON DELETE SET NULL,
  repository_id     TEXT REFERENCES repository(id) ON DELETE SET NULL,
  blocked_manual    INTEGER NOT NULL DEFAULT 0,
  blocked_reason    TEXT,
  position          TEXT NOT NULL,
  created_by        TEXT NOT NULL REFERENCES actor(id),
  created_at        TEXT NOT NULL,
  updated_at        TEXT NOT NULL,
  status_changed_at TEXT NOT NULL,
  started_at        TEXT,
  completed_at      TEXT,
  deleted_at        TEXT
);
CREATE UNIQUE INDEX ticket_number ON ticket(ifnull(project_id, ''), number);
CREATE INDEX ticket_status ON ticket(status_id, position);
CREATE INDEX ticket_milestone ON ticket(milestone_id);

CREATE TABLE ticket_key_alias (
  key       TEXT PRIMARY KEY,
  ticket_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE
);
CREATE INDEX ticket_key_alias_ticket ON ticket_key_alias(ticket_id);

CREATE TABLE ticket_assignee (
  ticket_id   TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  actor_id    TEXT NOT NULL REFERENCES actor(id),
  assigned_at TEXT NOT NULL,
  assigned_by TEXT NOT NULL REFERENCES actor(id),
  PRIMARY KEY (ticket_id, actor_id)
);
CREATE INDEX ticket_assignee_actor ON ticket_assignee(actor_id);

CREATE TABLE ticket_label (
  ticket_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  label_id  TEXT NOT NULL REFERENCES label(id) ON DELETE CASCADE,
  PRIMARY KEY (ticket_id, label_id)
);
CREATE INDEX ticket_label_label ON ticket_label(label_id);

CREATE TABLE checklist_item (
  id        TEXT PRIMARY KEY,
  ticket_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  kind      TEXT NOT NULL CHECK (kind IN ('criterion', 'subtask')),
  text      TEXT NOT NULL,
  checked   INTEGER NOT NULL DEFAULT 0,
  position  TEXT NOT NULL
);
CREATE INDEX checklist_item_ticket ON checklist_item(ticket_id);

CREATE TABLE dependency (
  ticket_id     TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  depends_on_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  PRIMARY KEY (ticket_id, depends_on_id),
  CHECK (ticket_id <> depends_on_id)
);
CREATE INDEX dependency_target ON dependency(depends_on_id);

CREATE TABLE link (
  id        TEXT PRIMARY KEY,
  ticket_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  kind      TEXT NOT NULL,
  url       TEXT NOT NULL,
  title     TEXT NOT NULL DEFAULT ''
);
CREATE INDEX link_ticket ON link(ticket_id);

CREATE TABLE comment (
  id         TEXT PRIMARY KEY,
  ticket_id  TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  author_id  TEXT NOT NULL REFERENCES actor(id),
  body       TEXT NOT NULL,
  created_at TEXT NOT NULL,
  edited_at  TEXT
);
CREATE INDEX comment_ticket ON comment(ticket_id, created_at);

CREATE TABLE custom_field_value (
  ticket_id TEXT NOT NULL REFERENCES ticket(id) ON DELETE CASCADE,
  field_id  TEXT NOT NULL REFERENCES custom_field(id),
  value     TEXT NOT NULL,
  PRIMARY KEY (ticket_id, field_id)
);
CREATE INDEX custom_field_value_field ON custom_field_value(field_id);

CREATE TABLE activity (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  actor_id    TEXT NOT NULL REFERENCES actor(id),
  entity_type TEXT NOT NULL,
  entity_id   TEXT NOT NULL,
  ticket_id   TEXT,
  project_id  TEXT,
  kind        TEXT NOT NULL,
  payload     TEXT NOT NULL DEFAULT '{}',
  created_at  TEXT NOT NULL
);
CREATE INDEX activity_ticket ON activity(ticket_id, id);
CREATE INDEX activity_project ON activity(project_id, created_at);
CREATE INDEX activity_actor ON activity(actor_id);

-- The full-text index follows the ticket table through triggers (external content).
CREATE VIRTUAL TABLE ticket_fts USING fts5(title, description, content='ticket', content_rowid='rowid', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER ticket_fts_insert AFTER INSERT ON ticket BEGIN
  INSERT INTO ticket_fts(rowid, title, description) VALUES (new.rowid, new.title, new.description);
END;
CREATE TRIGGER ticket_fts_delete AFTER DELETE ON ticket BEGIN
  INSERT INTO ticket_fts(ticket_fts, rowid, title, description) VALUES ('delete', old.rowid, old.title, old.description);
END;
CREATE TRIGGER ticket_fts_update AFTER UPDATE OF title, description ON ticket BEGIN
  INSERT INTO ticket_fts(ticket_fts, rowid, title, description) VALUES ('delete', old.rowid, old.title, old.description);
  INSERT INTO ticket_fts(rowid, title, description) VALUES (new.rowid, new.title, new.description);
END;
"#,
    // 2: the theme and the language become the choice of each person. Every human keeps the values the
    // workspace held, a value outside the known ones falls back to the system, and the shared settings
    // drop both.
    r#"
CREATE TABLE actor_preference (
  actor_id TEXT PRIMARY KEY REFERENCES actor(id) ON DELETE CASCADE,
  theme    TEXT NOT NULL DEFAULT 'system' CHECK (theme IN ('system', 'light', 'dark')),
  language TEXT NOT NULL DEFAULT 'system' CHECK (language IN ('system', 'en', 'fr'))
);

INSERT INTO actor_preference (actor_id, theme, language)
SELECT actor.id,
       CASE WHEN json_extract(old.value, '$.theme') IN ('system', 'light', 'dark')
            THEN json_extract(old.value, '$.theme') ELSE 'system' END,
       CASE WHEN json_extract(old.value, '$.language') IN ('system', 'en', 'fr')
            THEN json_extract(old.value, '$.language') ELSE 'system' END
FROM actor
LEFT JOIN (SELECT value FROM setting WHERE key = 'settings' AND json_valid(value)) AS old
WHERE actor.kind = 'human';

UPDATE setting SET value = json_remove(value, '$.theme', '$.language')
WHERE key = 'settings' AND json_valid(value);
"#,
    // 3: the first default capture shortcut collides with a shortcut of macOS. A workspace that still
    // holds it moves to the new default; a shortcut the person chose stays.
    r#"
UPDATE setting SET value = json_set(value, '$.capture_shortcut', 'CommandOrControl+Shift+Up')
WHERE key = 'settings' AND json_valid(value)
  AND json_extract(value, '$.capture_shortcut') = 'CommandOrControl+Shift+Space';
"#,
    // 4: every write of a ticket sets its title and description, so `UPDATE OF` alone rewrote the
    // full-text index on each move, reorder or comment. The index now follows a real change of the text.
    r#"
DROP TRIGGER ticket_fts_update;
CREATE TRIGGER ticket_fts_update AFTER UPDATE OF title, description ON ticket
WHEN old.title IS NOT new.title OR old.description IS NOT new.description BEGIN
  INSERT INTO ticket_fts(ticket_fts, rowid, title, description) VALUES ('delete', old.rowid, old.title, old.description);
  INSERT INTO ticket_fts(rowid, title, description) VALUES (new.rowid, new.title, new.description);
END;
"#,
];
