// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Every status change of the interface goes through here: when the Definition of Ready refuses it,
// the missing rules are listed and the person may force it after confirmation; a cancellation asks
// for its reason.

import { WaypointError, type DorRule, type MoveTicket } from '@waypoint/client';
import { useQueryClient } from '@tanstack/react-query';
import { createContext, useCallback, useContext, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';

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
import { errorMessage, useConfiguration } from '@/lib/queries';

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
  rules: DorRule[];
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
      if (request.after !== undefined || request.before !== undefined) {
        const move: MoveTicket = { key: request.key, status: request.status, force };
        if (request.after !== undefined) move.after = request.after;
        if (request.before !== undefined) move.before = request.before;
        await client.moveTicket(move);
      } else {
        const options: { force: boolean; reason?: string } = { force };
        if (cancelReason) options.reason = cancelReason;
        await client.setStatus(request.key, request.status, options);
      }
      void queryClient.invalidateQueries();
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
          setRefused({ request, rules: error.body.rules ?? [] });
        } else {
          toast.error(errorMessage(error));
        }
        return false;
      }
    },
    [perform],
  );

  const change = useCallback<ChangeStatus>(
    async (request) => {
      const target = config
        ? (statusOf(config, request.status) ?? config.statuses.find((s) => s.name === request.status))
        : undefined;
      if (target?.category === 'cancelled') {
        setReason('');
        setCancelling(request);
        return false;
      }
      return attempt(request, false);
    },
    [config, attempt],
  );

  const value = useMemo(() => change, [change]);

  return (
    <StatusGateContext.Provider value={value}>
      {children}
      <AlertDialog open={refused !== null} onOpenChange={(open) => !open && setRefused(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('common.errors.dorTitle')}</AlertDialogTitle>
            <AlertDialogDescription asChild>
              <div className="flex flex-col gap-2 text-sm">
                <p className="m-0">{t('common.errors.dorBody')}</p>
                <ul className="m-0 list-disc pl-5">
                  {refused?.rules.map((rule) => <li key={rule}>{t(`common.dorRules.${rule}`)}</li>)}
                </ul>
                <p className="m-0 text-muted-foreground">{t('common.errors.dorForceHint')}</p>
              </div>
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                if (refused) void attempt(refused.request, true);
                setRefused(null);
              }}
            >
              {t('common.actions.force')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
      <AlertDialog open={cancelling !== null} onOpenChange={(open) => !open && setCancelling(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t('gate.cancelTitle')}</AlertDialogTitle>
            <AlertDialogDescription>{t('gate.cancelBody')}</AlertDialogDescription>
          </AlertDialogHeader>
          <Textarea
            autoFocus
            aria-label={t('gate.reason')}
            placeholder={t('gate.reasonPlaceholder')}
            value={reason}
            onChange={(event) => setReason(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && reason.trim() && cancelling) {
                void attempt({ key: cancelling.key, status: cancelling.status }, false, reason.trim());
                setCancelling(null);
              }
            }}
          />
          <AlertDialogFooter>
            <AlertDialogCancel>{t('common.actions.cancel')}</AlertDialogCancel>
            <AlertDialogAction
              disabled={!reason.trim()}
              onClick={() => {
                if (cancelling) void attempt({ key: cancelling.key, status: cancelling.status }, false, reason.trim());
                setCancelling(null);
              }}
            >
              {t('gate.cancelAction')}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </StatusGateContext.Provider>
  );
}
