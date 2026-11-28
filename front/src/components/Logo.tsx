// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The mark of Waypoint: a three-segment route climbing to its next step, the blue point.

export function Logo({ size = 22, title }: { size?: number; title?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" role={title ? 'img' : undefined} aria-label={title} aria-hidden={title ? undefined : true}>
      <rect width="32" height="32" rx="7" fill="#000" />
      <path d="M6.6 23.6 L12.6 15.2 L18.2 19.8 L23.4 11.6" fill="none" stroke="#fff" strokeWidth="3.6" strokeMiterlimit="8" />
      <circle cx="24.4" cy="10" r="2.9" fill="#6d8bff" />
    </svg>
  );
}
