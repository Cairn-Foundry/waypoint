// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Small marks shared by every view: type icon, priority bars, status dot, actor avatar, label chip,
// project square, keyboard key.

import type { ActorRef, Label, Priority, TicketType } from '@waypoint/client';
import {
  Bot,
  Bug,
  Check,
  Circle,
  Flag,
  Lightbulb,
  Lock,
  Rocket,
  Sparkles,
  Star,
  Wrench,
  type LucideIcon,
} from 'lucide-react';
import { cn } from 'cn';
import { useTranslation } from 'react-i18next';

const TYPE_ICONS: Record<string, LucideIcon> = {
  star: Star,
  bug: Bug,
  check: Check,
  circle: Circle,
  flag: Flag,
  idea: Lightbulb,
  rocket: Rocket,
  sparkles: Sparkles,
  wrench: Wrench,
};

export const TYPE_ICON_NAMES = Object.keys(TYPE_ICONS);

export function TypeIcon({ type, size = 20 }: { type: TicketType | undefined; size?: number }) {
  const Icon = TYPE_ICONS[type?.icon ?? 'circle'] ?? Circle;
  return (
    <span
      role="img"
      aria-label={type?.name ?? ''}
      title={type?.name}
      className="inline-grid shrink-0 place-items-center rounded-md text-white"
      style={{ width: size, height: size, background: type?.color ?? '#71717A' }}
    >
      <Icon size={Math.round(size * 0.58)} strokeWidth={2.5} aria-hidden="true" />
    </span>
  );
}

const PRIORITY_LEVEL: Record<Priority, number> = { none: 0, low: 1, medium: 2, high: 3, urgent: 4 };

/** Four bars, as many filled as the priority; urgent turns red, the only priority with a colour. */
export function PriorityBars({ priority, size = 'sm' }: { priority: Priority; size?: 'sm' | 'lg' }) {
  const { t } = useTranslation();
  const level = PRIORITY_LEVEL[priority];
  const heights = size === 'lg' ? [8, 13, 18, 24] : [4, 6, 8, 11];
  const width = size === 'lg' ? 6 : 3;
  return (
    <span
      role="img"
      aria-label={t('common.priorityLabel', { value: t(`common.priorities.${priority}`) })}
      title={t(`common.priorities.${priority}`)}
      className="inline-flex items-end gap-[2px]"
      style={{ height: heights[3] }}
    >
      {heights.map((height, index) => (
        <span
          key={height}
          className={cn(
            'rounded-[1px]',
            index < level ? (priority === 'urgent' ? 'bg-late' : 'bg-foreground') : 'bg-border',
          )}
          style={{ width, height }}
        />
      ))}
    </span>
  );
}

export function StatusDot({ color, className }: { color: string; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn('inline-block size-2 shrink-0 rounded-full', className)}
      style={{ background: color }}
    />
  );
}

export function ProjectSquare({ color, size = 10 }: { color: string; size?: number }) {
  return (
    // The faint ring keeps a color close to the background (a near-black project in dark mode) visible.
    <span
      aria-hidden="true"
      className="inline-block shrink-0 rounded-[3px] ring-1 ring-foreground/15 ring-inset"
      style={{ width: size, height: size, background: color }}
    />
  );
}

/** An agent is drawn differently from a human: a bot glyph on the accent instead of an initial. */
export function ActorAvatar({ actor, size = 20 }: { actor: ActorRef; size?: number }) {
  const { t } = useTranslation();
  const isAgent = actor.kind === 'agent';
  const label = `${actor.display_name} (${isAgent ? t('common.agent') : t('common.human')})`;
  return (
    <span
      role="img"
      aria-label={label}
      title={label}
      className={cn(
        'inline-grid shrink-0 place-items-center rounded-full font-semibold text-white',
        isAgent ? 'bg-agent' : 'bg-foreground text-background',
      )}
      style={{ width: size, height: size, fontSize: Math.round(size * 0.48) }}
    >
      {isAgent ? <Bot size={Math.round(size * 0.62)} aria-hidden="true" /> : actor.display_name.slice(0, 1).toUpperCase()}
    </span>
  );
}

export function ActorStack({ actors, size = 20 }: { actors: ActorRef[]; size?: number }) {
  if (actors.length === 0) return null;
  return (
    <span className="inline-flex -space-x-1.5">
      {actors.slice(0, 3).map((actor) => (
        <span key={actor.id} className="rounded-full ring-2 ring-card">
          <ActorAvatar actor={actor} size={size} />
        </span>
      ))}
    </span>
  );
}

export function LabelChip({ label }: { label: Label }) {
  return (
    <span className="inline-flex max-w-40 items-center gap-1.5 rounded-full border px-2 py-px text-xs">
      <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full" style={{ background: label.color }} />
      <span className="truncate">{label.name}</span>
    </span>
  );
}

export function BlockedMark() {
  const { t } = useTranslation();
  return (
    <span className="inline-flex items-center gap-1 rounded-full bg-late-soft px-1.5 py-px text-[11px] font-medium text-late-text">
      <Lock size={11} aria-hidden="true" />
      {t('common.blocked')}
    </span>
  );
}

export function Kbd({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <kbd
      className={cn(
        'rounded border bg-card px-1.5 font-mono text-[11px] leading-5 font-normal text-subtle',
        className,
      )}
    >
      {children}
    </kbd>
  );
}

export function ShortcutHint({ keys }: { keys: string }) {
  return <span className="font-mono text-[11px] text-muted-foreground">{keys}</span>;
}
