// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// What an empty view says: what is going on and the next action.

export function EmptyState({
  title,
  children,
  action,
}: {
  title: string;
  children?: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center gap-3 px-6 py-16 text-center">
      <h2 className="m-0 text-base font-semibold">{title}</h2>
      {children && <div className="text-sm leading-relaxed text-muted-foreground">{children}</div>}
      {action}
    </div>
  );
}
