// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The quick capture inside the application, for the Capture buttons of the overview and the inbox.

import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { useConfiguration } from '@/lib/queries';
import { formatShortcut } from '@/views/home/dates';
import { CaptureForm } from '@/views/inbox/CaptureForm';

export function CaptureDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const shortcut = useCaptureShortcut();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="gap-3 border-0 bg-transparent p-0 shadow-none sm:max-w-[580px]">
        <DialogTitle className="sr-only">{t('inbox.capture.dialogTitle')}</DialogTitle>
        <CaptureForm
          onSaved={(ticket) => {
            toast.success(t('inbox.capture.saved', { key: ticket.key }));
            onOpenChange(false);
          }}
          onClose={() => onOpenChange(false)}
        />
        <DialogDescription className="text-center text-xs text-white/80">
          {t('inbox.capture.openedBy', { shortcut })}
        </DialogDescription>
      </DialogContent>
    </Dialog>
  );
}

/** The global capture shortcut of the settings, as the keyboard shows it. */
export function useCaptureShortcut() {
  const { t } = useTranslation();
  const { data } = useConfiguration();
  return formatShortcut(data?.settings.capture_shortcut ?? 'CommandOrControl+Shift+Space', t('inbox.shortcutSpace'));
}
