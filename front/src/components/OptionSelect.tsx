// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// A list of choices drawn by the application, never by the system: the in-app stand-in for a
// native select, which also accepts the empty value a "none" choice carries.

import type { CSSProperties, ReactNode, Ref } from 'react';

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

export interface SelectChoice {
  value: string;
  label: ReactNode;
  /** What typeahead matches when the label is not plain text. */
  textValue?: string;
}

// Radix reserves the empty string for "no selection": a "none" choice travels under this value.
const NONE = '__none__';
const encode = (value: string) => (value === '' ? NONE : value);
const decode = (value: string) => (value === NONE ? '' : value);

export function OptionSelect({
  id,
  value,
  onValueChange,
  options,
  disabled,
  placeholder,
  className,
  style,
  size = 'default',
  ref,
  'aria-label': ariaLabel,
  'aria-describedby': ariaDescribedBy,
}: {
  id?: string;
  value: string;
  onValueChange: (value: string) => void;
  options: SelectChoice[];
  disabled?: boolean;
  placeholder?: ReactNode;
  className?: string;
  style?: CSSProperties;
  size?: 'sm' | 'default';
  ref?: Ref<HTMLButtonElement>;
  'aria-label'?: string;
  'aria-describedby'?: string;
}) {
  const hasValue = options.some((option) => option.value === value);
  return (
    <Select value={hasValue ? encode(value) : ''} onValueChange={(next) => onValueChange(decode(next))} disabled={disabled}>
      <SelectTrigger
        ref={ref}
        id={id}
        size={size}
        aria-label={ariaLabel}
        aria-describedby={ariaDescribedBy}
        className={className}
        style={style}
      >
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {options.map((option) => (
          <SelectItem key={option.value || NONE} value={encode(option.value)} textValue={option.textValue}>
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
