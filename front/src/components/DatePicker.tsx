// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A calendar day picked in a calendar drawn by the application, in the language of the interface,
// never the calendar of the system. The value stays the `YYYY-MM-DD` a date input sent.

import { cn } from 'cn';
import { CalendarDays } from 'lucide-react';
import { useState } from 'react';
import { enUS, fr } from 'react-day-picker/locale';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Calendar } from '@/components/ui/calendar';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { dayIso, formatDay, parseDay } from '@/lib/dates';

export function DatePicker({
  id,
  value,
  onChange,
  className,
  isClearable = true,
  min,
  max,
  'aria-label': ariaLabel,
  'aria-describedby': ariaDescribedBy,
}: {
  id?: string;
  /** `YYYY-MM-DD`, or the empty string for no date. */
  value: string;
  onChange: (value: string) => void;
  className?: string;
  isClearable?: boolean;
  /** The first and last days that can be picked, `YYYY-MM-DD`. */
  min?: string | undefined;
  max?: string | undefined;
  'aria-label'?: string;
  'aria-describedby'?: string;
}) {
  const { t, i18n } = useTranslation();
  const [isOpen, setOpen] = useState(false);
  const selected = parseDay(value);
  const locale = i18n.language.startsWith('fr') ? fr : enUS;
  const first = min ? parseDay(min) : undefined;
  const last = max ? parseDay(max) : undefined;
  const disabled = [...(first ? [{ before: first }] : []), ...(last ? [{ after: last }] : [])];
  const today = dayIso(new Date());
  // Days in `YYYY-MM-DD` compare as text.
  const canPickToday = (!min || today >= min) && (!max || today <= max);

  const pick = (next: string) => {
    setOpen(false);
    if (next !== value) onChange(next);
  };

  return (
    <Popover open={isOpen} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          id={id}
          type="button"
          variant="outline"
          aria-label={ariaLabel}
          aria-describedby={ariaDescribedBy}
          data-empty={!selected || undefined}
          className={cn('justify-start font-normal data-[empty=true]:text-muted-foreground', className)}
        >
          <CalendarDays aria-hidden="true" />
          {selected ? formatDay(value, i18n.language, { day: 'numeric', month: 'short', year: 'numeric' }) : t('common.date.pick')}
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-auto p-0" align="start">
        <Calendar
          mode="single"
          autoFocus
          locale={locale}
          selected={selected}
          {...(selected ? { defaultMonth: selected } : {})}
          disabled={disabled}
          onSelect={(date) => date && pick(dayIso(date))}
        />
        <div className="flex gap-1 border-t p-2">
          <Button type="button" size="sm" variant="ghost" disabled={!canPickToday} onClick={() => pick(today)}>
            {t('common.date.today')}
          </Button>
          {isClearable && selected && (
            <Button type="button" size="sm" variant="ghost" className="ml-auto" onClick={() => pick('')}>
              {t('common.date.clear')}
            </Button>
          )}
        </div>
      </PopoverContent>
    </Popover>
  );
}
