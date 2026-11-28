# 0005 - Tickets without project are numbered `INBOX-n`

## Context

The cadrage gives a ticket a number from `Project.ticket_seq` when it is attached to a project, and
shows `INBOX-{n}` for a ticket of the bare Inbox, without saying where `n` comes from.

## Decision

A ticket captured without a project takes its number from a global `inbox_seq` setting and shows
`INBOX-n`. When it is attached to a project it takes the next number of that project, and its
former key is kept in `ticket_key_alias`, like any key that changes.

## Consequences

- Every ticket always has a key; an agent that captured `INBOX-4` can still read it by that key
  after a person files it into a project.
