// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen } from '@testing-library/react';
import i18next from 'i18next';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { ColorPicker, parseHex } from '@/components/ColorPicker';
import { DatePicker } from '@/components/DatePicker';
import { OptionSelect } from '@/components/OptionSelect';
import { dayIso, parseDay } from '@/lib/dates';

afterEach(() => void i18next.changeLanguage('en'));

describe('parseDay and dayIso', () => {
  it('round-trips the YYYY-MM-DD of the core without shifting the day', () => {
    expect(dayIso(parseDay('2026-03-01')!)).toBe('2026-03-01');
    expect(dayIso(new Date(2026, 11, 31))).toBe('2026-12-31');
  });

  it('refuses anything else', () => {
    expect(parseDay('')).toBeUndefined();
    expect(parseDay('01/03/2026')).toBeUndefined();
  });
});

describe('DatePicker', () => {
  it('shows the day, and sends the picked day as YYYY-MM-DD', async () => {
    const onChange = vi.fn();
    render(
      <>
        <label htmlFor="due">Due</label>
        <DatePicker id="due" value="2026-11-12" onChange={onChange} />
      </>,
    );
    const trigger = screen.getByLabelText('Due');
    expect(trigger.textContent).toContain('Nov 12, 2026');
    fireEvent.click(trigger);
    expect(await screen.findByText('November 2026')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /November 20th, 2026/ }));
    expect(onChange).toHaveBeenCalledWith('2026-11-20');
  });

  it('speaks the language of the interface and clears to the empty string', async () => {
    await i18next.changeLanguage('fr');
    const onChange = vi.fn();
    render(<DatePicker aria-label="Échéance" value="2026-11-12" onChange={onChange} />);
    fireEvent.click(screen.getByLabelText('Échéance'));
    expect(await screen.findByText('novembre 2026')).toBeTruthy();
    expect(screen.getByText('lu')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Effacer' }));
    expect(onChange).toHaveBeenCalledWith('');
  });

  it('offers today only inside the range', async () => {
    const today = dayIso(new Date());
    const tomorrow = dayIso(new Date(Date.now() + 86_400_000));
    const { unmount } = render(<DatePicker aria-label="End" value="" min={tomorrow} onChange={() => {}} />);
    fireEvent.click(screen.getByLabelText('End'));
    expect((await screen.findByRole('button', { name: 'Today' })).hasAttribute('disabled')).toBe(true);
    unmount();
    render(<DatePicker aria-label="End" value="" min={today} max={today} onChange={() => {}} />);
    fireEvent.click(screen.getByLabelText('End'));
    expect((await screen.findByRole('button', { name: 'Today' })).hasAttribute('disabled')).toBe(false);
  });

  it('asks for a date when there is none', () => {
    render(<DatePicker aria-label="Start" value="" onChange={() => {}} />);
    expect(screen.getByLabelText('Start').textContent).toBe('Pick a date');
  });
});

describe('OptionSelect', () => {
  const options = [
    { value: '', label: 'None' },
    { value: 'm-1', label: 'Beta' },
  ];

  it('keeps its label and shows the current choice', () => {
    render(
      <>
        <label htmlFor="milestone">Milestone</label>
        <OptionSelect id="milestone" value="m-1" onValueChange={() => {}} options={options} />
      </>,
    );
    const trigger = screen.getByLabelText('Milestone');
    expect(trigger.getAttribute('role')).toBe('combobox');
    expect(trigger.textContent).toContain('Beta');
  });

  it('gives back the empty value of a "none" choice', async () => {
    const onValueChange = vi.fn();
    render(<OptionSelect aria-label="Milestone" value="m-1" onValueChange={onValueChange} options={options} />);
    fireEvent.keyDown(screen.getByLabelText('Milestone'), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('option', { name: 'None' }));
    expect(onValueChange).toHaveBeenCalledWith('');
  });
});

describe('ColorPicker', () => {
  it('reads a hex code with or without its hash', () => {
    expect(parseHex('0ea5e9')).toBe('#0EA5E9');
    expect(parseHex(' #A855F7 ')).toBe('#A855F7');
    expect(parseHex('#abc')).toBeNull();
  });

  it('picks a swatch as an uppercase hex', async () => {
    const onChange = vi.fn();
    render(<ColorPicker value="#71717A" label="Color" onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Color' }));
    fireEvent.click(await screen.findByRole('radio', { name: '#2563EB' }));
    expect(onChange).toHaveBeenCalledWith('#2563EB');
  });

  it('keeps the submit of its hex code from the form it sits in', async () => {
    const onChange = vi.fn();
    const onOuterSubmit = vi.fn((event: React.FormEvent) => event.preventDefault());
    render(
      <form onSubmit={onOuterSubmit}>
        <ColorPicker value="#71717A" label="Color" onChange={onChange} />
      </form>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Color' }));
    const hex = await screen.findByLabelText('Hex code');
    fireEvent.change(hex, { target: { value: '#2563EB' } });
    fireEvent.submit(hex.closest('form') as HTMLFormElement);
    expect(onChange).toHaveBeenCalledWith('#2563EB');
    expect(onOuterSubmit).not.toHaveBeenCalled();
  });
});
