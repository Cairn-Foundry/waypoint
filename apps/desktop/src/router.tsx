// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The routes of the application. Hash history: the shell serves files, and the capture window opens
// `index.html#/capture`.

import {
  Outlet,
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
  redirect,
  useLocation,
} from '@tanstack/react-router';

import { Layout } from '@/components/Layout';
import { CaptureView } from '@/views/CaptureView';
import { HomeView } from '@/views/HomeView';
import { InboxView } from '@/views/InboxView';
import { ProjectView } from '@/views/ProjectView';
import { RoadmapView } from '@/views/RoadmapView';
import { SettingsView } from '@/views/SettingsView';
import { TicketPageView } from '@/views/TicketPageView';
import { TrashView } from '@/views/TrashView';

export interface RootSearch {
  ticket?: string;
}

function Root() {
  const location = useLocation();
  if (location.pathname === '/capture') return <Outlet />;
  return <Layout />;
}

const rootRoute = createRootRoute({
  component: Root,
  validateSearch: (search: Record<string, unknown>): RootSearch =>
    typeof search.ticket === 'string' && search.ticket.length > 0 ? { ticket: search.ticket } : {},
});

const homeRoute = createRoute({ getParentRoute: () => rootRoute, path: '/', component: HomeView });
const inboxRoute = createRoute({ getParentRoute: () => rootRoute, path: '/inbox', component: InboxView });
const roadmapRoute = createRoute({ getParentRoute: () => rootRoute, path: '/roadmap', component: RoadmapView });
const trashRoute = createRoute({ getParentRoute: () => rootRoute, path: '/trash', component: TrashView });
const captureRoute = createRoute({ getParentRoute: () => rootRoute, path: '/capture', component: CaptureView });

export const PROJECT_TABS = ['board', 'list', 'lots', 'settings'] as const;
export type ProjectTab = (typeof PROJECT_TABS)[number];

const projectIndexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/projects/$key',
  beforeLoad: ({ params }) => {
    throw redirect({ to: '/projects/$key/$tab', params: { key: params.key, tab: 'board' } });
  },
});

const projectRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/projects/$key/$tab',
  component: ProjectView,
});

const ticketPageRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/tickets/$key',
  component: TicketPageView,
});

const settingsIndexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings',
  beforeLoad: () => {
    throw redirect({ to: '/settings/$section', params: { section: 'statuses' } });
  },
});

const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings/$section',
  component: SettingsView,
});

const routeTree = rootRoute.addChildren([
  homeRoute,
  inboxRoute,
  roadmapRoute,
  trashRoute,
  captureRoute,
  projectIndexRoute,
  projectRoute,
  ticketPageRoute,
  settingsIndexRoute,
  settingsRoute,
]);

export const router = createRouter({ routeTree, history: createHashHistory(), defaultPreload: false });

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
