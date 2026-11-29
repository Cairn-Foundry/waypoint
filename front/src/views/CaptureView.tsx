// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The floating capture window, opened by the global shortcut from any application: type, Enter, gone.

import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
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
    const stops: (() => void)[] = [];
    let isGone = false;
    const keep = (unlisten: () => void) => {
      if (isGone) unlisten();
      else stops.push(unlisten);
    };
    void listen('waypoint://capture-open', () => form.current?.reset()).then(keep);
    // The open event can arrive before the system makes the window key, and a focus given then is
    // lost: the input takes it again once the window really has it.
    void getCurrentWindow()
      .onFocusChanged(({ payload: isFocused }) => {
        if (isFocused) form.current?.focus();
      })
      .then(keep);
    return () => {
      isGone = true;
      stops.forEach((stop) => stop());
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
