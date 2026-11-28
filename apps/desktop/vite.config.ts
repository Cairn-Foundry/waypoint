// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

// `WAYPOINT_SERVER=http://127.0.0.1:8470 pnpm web:dev` runs the web version against a local server.
const serverUrl = process.env.WAYPOINT_SERVER;
const proxy = serverUrl
  ? { '/api': { target: serverUrl, ws: true, changeOrigin: false }, '/mcp': { target: serverUrl } }
  : undefined;

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  // The desktop shell loads this exact address in development: another port would leave it blank.
  server: { port: 5183, strictPort: true, proxy },
  clearScreen: false,
  build: { target: 'es2022', chunkSizeWarningLimit: 1500 },
});
