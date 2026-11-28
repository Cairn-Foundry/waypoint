// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The floating capture window, opened by the global shortcut from any application: type, Enter, gone.

import { listen } from '@tauri-apps/api/event';
import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { isDesktop, shell } from '@/lib/shell';
import { CaptureForm, type CaptureFormHandle } from '@/views/inbox/CaptureForm';

export function CaptureView() {
  const { t } = useTranslation();
  const form = useRef<CaptureFormHandle>(null);

  useEffect(() => {
    // The page is the card and nothing else: no margin of the application colour around it.
    document.documentElement.classList.add('capture-window');
    if (!isDesktop()) return;
    let stop: (() => void) | undefined;
    let isGone = false;
    void listen('waypoint://capture-open', () => form.current?.reset()).then((unlisten) => {
      if (isGone) unlisten();
      else stop = unlisten;
    });
    return () => {
      isGone = true;
      stop?.();
    };
  }, []);

  const hide = () => {
    if (isDesktop()) void shell.hideCapture();
  };

  return (
    <div className="h-full">
      <CaptureForm
        isWindow
        onSaved={(ticket) => {
          if (isDesktop()) hide();
          else toast.success(t('inbox.capture.saved', { key: ticket.key }));
        }}
        onClose={hide}
      />
    </div>
  );
}
