// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider, createMemoryHistory, createRootRoute, createRoute, createRouter } from '@tanstack/react-router';
import { act, render, screen } from '@testing-library/react';
import type { ProjectDetail } from '@waypoint/client';
import { describe, expect, it } from 'vitest';

import { StatusGateProvider } from '@/components/StatusGate';
import { ClientContext } from '@/lib/client';
import { configuration, createFakeClient, milestone, project } from '@/test/fake-client';
import { ProjectView } from '@/views/ProjectView';

const detail: ProjectDetail = { project, milestones: [milestone], labels: configuration.labels };

function renderProject(getProject: (key: string) => Promise<ProjectDetail>) {
  const { client } = createFakeClient({ getProject });
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const rootRoute = createRootRoute();
  const projectRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: 'projects/$key/$tab',
    component: () => (
      <StatusGateProvider>
        <ProjectView />
      </StatusGateProvider>
    ),
  });
  const router = createRouter({
    routeTree: rootRoute.addChildren([projectRoute]),
    history: createMemoryHistory({ initialEntries: ['/projects/DEMO/lots'] }),
  });
  render(
    <ClientContext.Provider value={client}>
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </ClientContext.Provider>,
  );
  return queryClient;
}

describe('ProjectView', () => {
  it('keeps a loaded project on screen when a refetch fails', async () => {
    let isFailing = false;
    const queryClient = renderProject(async () => {
      if (isFailing) throw new Error('server unreachable');
      return detail;
    });
    expect(await screen.findByRole('heading', { name: 'Demo app' })).toBeTruthy();
    isFailing = true;
    await act(() => queryClient.refetchQueries({ queryKey: ['project', 'DEMO'] }));
    expect(screen.queryByText('This project does not exist.')).toBeNull();
    expect(screen.getByRole('heading', { name: 'Demo app' })).toBeTruthy();
  });

  it('says the project is not found when it was never read', async () => {
    renderProject(async () => {
      throw new Error('not found');
    });
    expect(await screen.findByText('This project does not exist.')).toBeTruthy();
  });
});
