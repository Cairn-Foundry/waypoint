// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The entry of the page: inside the desktop shell or served by waypoint-server, each root finds its
// client and session, then renders the same application (src/app).

import './index.css';
import './i18n';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { DesktopRoot } from '@/app/DesktopRoot';
import { guardWebviewMenu } from '@/components/AppContextMenu';
import { WebRoot } from '@/app/WebRoot';
import { isDesktop } from '@/lib/shell';

guardWebviewMenu();

const root = document.getElementById('root');
if (root) {
  createRoot(root).render(<StrictMode>{isDesktop() ? <DesktopRoot /> : <WebRoot />}</StrictMode>);
}
