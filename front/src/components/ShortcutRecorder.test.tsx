// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { ShortcutRecorder } from '@/components/ShortcutRecorder';

function setup(isMac: boolean, onChange: (accelerator: string) => Promise<void> | void = vi.fn(), value = 'CommandOrControl+Shift+Up') {
  render(
    <ShortcutRecorder
      label="Quick capture shortcut"
      value={value}
      defaultValue="CommandOrControl+Shift+Up"
      onChange={onChange}
      isMacOverride={isMac}
    />,
  );
  return screen.getByRole('button', { name: /Quick capture shortcut/ });
}

describe('ShortcutRecorder', () => {
  it('shows the saved shortcut as the keyboard of the machine draws it', () => {
    expect(setup(true).textContent).toBe('⌘⇧↑');
  });

  it('records a combination on a Mac: the modifiers held, then the key', async () => {
    const onChange = vi.fn();
    const field = setup(true, onChange);
    fireEvent.focus(field);
    expect(field.textContent).toBe('Press a combination...');
    fireEvent.keyDown(field, { code: 'MetaLeft', key: 'Meta', metaKey: true });
    fireEvent.keyDown(field, { code: 'AltLeft', key: 'Alt', metaKey: true, altKey: true });
    expect(field.textContent).toBe('⌘⌥');
    fireEvent.keyDown(field, { code: 'KeyN', key: 'n', metaKey: true, altKey: true });
    await waitFor(() => expect(onChange).toHaveBeenCalledWith('CommandOrControl+Alt+N'));
  });

  it('records Ctrl as CommandOrControl on Windows and Linux', async () => {
    const onChange = vi.fn();
    const field = setup(false, onChange);
    expect(field.textContent).toBe('Ctrl+Shift+Up');
    fireEvent.focus(field);
    fireEvent.keyDown(field, { code: 'F5', key: 'F5', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(onChange).toHaveBeenCalledWith('CommandOrControl+Shift+F5'));
  });

  it('refuses a key without a modifier and cancels on Escape without saving', () => {
    const onChange = vi.fn();
    const field = setup(true, onChange);
    fireEvent.focus(field);
    fireEvent.keyDown(field, { code: 'KeyA', key: 'a' });
    expect(screen.getByRole('alert').textContent).toBe('Add at least one modifier key');
    fireEvent.keyDown(field, { code: 'Escape', key: 'Escape' });
    expect(field.textContent).toBe('⌘⇧↑');
    expect(screen.queryByRole('alert')).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });

  it('goes back to the default on Backspace', async () => {
    const onChange = vi.fn();
    const field = setup(false, onChange, 'Alt+K');
    fireEvent.focus(field);
    fireEvent.keyDown(field, { code: 'Backspace', key: 'Backspace' });
    await waitFor(() => expect(onChange).toHaveBeenCalledWith('CommandOrControl+Shift+Up'));
  });

  it('shows why the shell refused the shortcut', async () => {
    const field = setup(true, () => Promise.reject(new Error('already in use')));
    fireEvent.focus(field);
    fireEvent.keyDown(field, { code: 'KeyJ', key: 'j', metaKey: true });
    expect((await screen.findByRole('alert')).textContent).toBe('This shortcut is not available: already in use');
  });

  it('keeps the keys from the shortcuts of the application while recording', () => {
    const onWindow = vi.fn();
    window.addEventListener('keydown', onWindow);
    const field = setup(true);
    fireEvent.focus(field);
    fireEvent.keyDown(field, { code: 'KeyK', key: 'k', metaKey: true });
    window.removeEventListener('keydown', onWindow);
    expect(onWindow).not.toHaveBeenCalled();
  });
});
