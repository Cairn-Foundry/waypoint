// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Every status change of the interface goes through here: when the core refuses it, the reason is shown.
// An unmet Definition of Ready may be forced after confirmation; a block may not, since the core refuses
// to force a blocked ticket into work. A cancellation asks for its reason.

import { WaypointError, type DorRule, type MoveTicket } from '@waypoint/client';
import { useQueryClient } from '@tanstack/react-query';
import { createContext, useCallback, useContext, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { ConfirmDialog } from '@/components/ConfirmDialog';
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Textarea } from '@/components/ui/textarea';
import { statusOf } from '@/lib/config';
import { useClient } from '@/lib/client';
import { showError } from '@/lib/errors';
import { useConfiguration } from '@/lib/queries';

export interface StatusRequest {
  key: string;
  /** Id or name of the target status. */
  status: string;
  /** Where the ticket lands in its column, for a drag and drop. */
  after?: string | null;
  before?: string | null;
}

type ChangeStatus = (request: StatusRequest) => Promise<boolean>;

const StatusGateContext = createContext<ChangeStatus>(async () => false);

export function useChangeStatus() {
  return useContext(StatusGateContext);
}

interface Pending {
  request: StatusRequest;
  /** The unmet rules of the Definition of Ready, empty when the refusal is a block. */
  rules: DorRule[];
  /** Why the ticket is blocked, as the core words it; null for a refusal of the DoR. */
  blocked: string | null;
}

export function StatusGateProvider({ children }: { children: React.ReactNode }) {
  const { t } = useTranslation();
  const { data: config } = useConfiguration();
  const [refused, setRefused] = useState<Pending | null>(null);
  const [cancelling, setCancelling] = useState<StatusRequest | null>(null);
  const [reason, setReason] = useState('');

  const client = useClient();
  const queryClient = useQueryClient();

  const perform = useCallback(
    async (request: StatusRequest, force: boolean, cancelReason?: string) => {
      const isPlaced = request.after !== undefined || request.before !== undefined;
      try {
        // A move carries no reason: a cancellation changes the status first, then takes its place.
        if (cancelReason || !isPlaced) {
          const options: { force: boolean; reason?: string } = { force };
          if (cancelReason) options.reason = cancelReason;
          await client.setStatus(request.key, request.status, options);
        }
        if (isPlaced) {
          const move: MoveTicket = { key: request.key };
          if (!cancelReason) {
            move.status = request.status;
            move.force = force;
          }
          if (request.after !== undefined) move.after = request.after;
          if (request.before !== undefined) move.before = request.before;
          await client.moveTicket(move);
        }
      } finally {
        // Even a failed move may follow a status already changed (a cancellation): the screen rereads.
        void queryClient.invalidateQueries();
      }
    },
    [client, queryClient],
  );

  const attempt = useCallback(
    async (request: StatusRequest, force: boolean, cancelReason?: string) => {
      try {
        await perform(request, force, cancelReason);
        return true;
      } catch (error) {
        if (error instanceof WaypointError && error.code === 'dor_not_met') {
          setRefused({ request, rules: error.body.rules ?? [], blocked: null });
        } else if (error instanceof WaypointError && error.code === 'blocked') {
          setRefused({ request, rules: [], blocked: error.message });
        } else {
          showError(error);
        }
        return false;
      }
    },
    [perform],
  );

  const targetOf = useCallback(
    (status: string) => (config ? (statusOf(config, status) ?? config.statuses.find((s) => s.name === status)) : undefined),
    [config],
  );

  const change = useCallback<ChangeStatus>(
    async (request) => {
      const target = targetOf(request.status);
      if (target?.category === 'cancelled') {
        setReason('');
        setCancelling(request);
        return false;
      }
      return attempt(request, false);
    },
    [targetOf, attempt],
  );

  const confirmCancel = () => {
    if (cancelling) void attempt(cancelling, false, reason.trim());
    setCancelling(null);
  };

  return (
    <StatusGateContext.Provider value={change}>
      {children}
      <AlertDialog open={refused !== null} onOpenChange={(open) => !open && setRefused(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{refused?.blocked ? t('gate.blockedTitle') : t('common.errors.dorTitle')}</AlertDialogTitle>
            <AlertDialogDescription asChild>
              <div className="flex flex-col gap-2 text-sm">
                {refused?.blocked ? (
                  <>
                    <p className="m-0">{t('gate.blockedBody')}</p>
                    <p className="m-0">{refused.blocked}</p>
                  </>
                ) : (
                  <>
                    <p className="m-0">
                      {refused && targetOf(refused.request.status)?.category === 'ready' ? t('common.errors.dorBody') : t('gate.dorMissing')}
                    </p>
                    <ul className="m-0 list-disc pl-5">
                      {refused?.rules.map((rule) => <li key={rule}>{t(`common.dorRules.${rule}`)}</li>)}
                    </ul>
                  </>
                )}
                <p className="m-0 text-muted-foreground">
                  {refused?.blocked ? t('gate.blockedHint') : t('common.errors.dorForceHint')}
                </p>
              </div>
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{refused?.blocked ? t('common.actions.close') : t('common.actions.cancel')}</AlertDialogCancel>
            {!refused?.blocked && (
              <AlertDialogAction
                onClick={() => {
                  if (refused) void attempt(refused.request, true);
                  setRefused(null);
                }}
              >
                {t('common.actions.force')}
              </AlertDialogAction>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <ConfirmDialog
        open={cancelling !== null}
        onOpenChange={(open) => !open && setCancelling(null)}
        title={t('gate.cancelTitle')}
        description={t('gate.cancelBody')}
        confirmLabel={t('gate.cancelAction')}
        isConfirmDisabled={!reason.trim()}
        onConfirm={confirmCancel}
      >
        <Textarea
          autoFocus
          aria-label={t('gate.reason')}
          placeholder={t('gate.reasonPlaceholder')}
          value={reason}
          onChange={(event) => setReason(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && reason.trim()) confirmCancel();
          }}
        />
      </ConfirmDialog>
    </StatusGateContext.Provider>
  );
}
