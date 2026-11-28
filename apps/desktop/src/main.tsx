// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import './index.css';
import './i18n';

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Preferences } from '@/components/Preferences';
import { TooltipProvider } from '@/components/ui/tooltip';
import { ClientContext, defaultClient } from '@/lib/client';
import { router } from '@/router';

const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 5_000, refetchOnWindowFocus: false, retry: 1 } },
});

const root = document.getElementById('root');
if (root) {
  createRoot(root).render(
    <StrictMode>
      <ClientContext.Provider value={defaultClient()}>
        <QueryClientProvider client={queryClient}>
          <TooltipProvider delayDuration={400}>
            <Preferences />
            <RouterProvider router={router} />
          </TooltipProvider>
        </QueryClientProvider>
      </ClientContext.Provider>
    </StrictMode>,
  );
}
