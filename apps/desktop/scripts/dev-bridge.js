// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Development only: stands in for the Tauri IPC in a plain browser, forwarding `rpc` to the bridge
// of `cargo run -p waypoint-store-sqlite --example rpc_bridge`. Injected before the page loads
// (a browser automation init script); never part of a build.
(() => {
  const bridge = 'http://127.0.0.1:8471/rpc/';
  let nextCallback = 1;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
    transformCallback: () => nextCallback++,
    async invoke(command, args) {
      if (command === 'rpc') {
        const response = await fetch(bridge + args.method, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify(args.params ?? {}),
        });
        const body = await response.json();
        if (!response.ok) throw body;
        return body;
      }
      if (command === 'app_info') {
        return { version: 'dev', db_path: '(bridge)', cli_path: null, backups: [], human_id: '' };
      }
      return null;
    },
  };
})();
