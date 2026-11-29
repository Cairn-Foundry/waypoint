// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

import { describe, expect, it } from 'vitest';

import { formatShortcut, isMac, isOnControl, moveCursor, recordShortcut, type RecordedKey } from '@/lib/keyboard';

describe('moveCursor', () => {
  const keys = ['DEMO-1', 'DEMO-2', 'DEMO-3'];

  it('starts at the first or the last item', () => {
    expect(moveCursor(keys, null, 1)).toBe('DEMO-1');
    expect(moveCursor(keys, null, -1)).toBe('DEMO-3');
  });

  it('stops at both ends', () => {
    expect(moveCursor(keys, 'DEMO-3', 1)).toBe('DEMO-3');
    expect(moveCursor(keys, 'DEMO-1', -1)).toBe('DEMO-1');
    expect(moveCursor([], 'DEMO-1', 1)).toBeNull();
  });
});

describe('isOnControl', () => {
  const keydownOn = (element: Element) => {
    let event: KeyboardEvent | null = null;
    element.addEventListener('keydown', (e) => (event = e as KeyboardEvent));
    element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    return event as unknown as KeyboardEvent;
  };

  it('tells a control, or anything inside one, from the page', () => {
    document.body.innerHTML = '<button><span id="inside">Go</span></button><div role="switch" id="switch"></div><p id="text">Text</p>';
    expect(isOnControl(keydownOn(document.getElementById('inside')!))).toBe(true);
    expect(isOnControl(keydownOn(document.getElementById('switch')!))).toBe(true);
    expect(isOnControl(keydownOn(document.getElementById('text')!))).toBe(false);
    document.body.innerHTML = '';
  });
});

describe('isMac', () => {
  it('prefers the client hints, then the platform, then the user agent', () => {
    expect(isMac({ userAgentData: { platform: 'macOS' }, platform: 'Win32' })).toBe(true);
    expect(isMac({ userAgentData: { platform: 'Windows' }, platform: 'MacIntel' })).toBe(false);
    expect(isMac({ platform: 'MacIntel' })).toBe(true);
    expect(isMac({ platform: 'Linux x86_64' })).toBe(false);
    expect(isMac({ platform: '', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)' })).toBe(true);
    expect(isMac({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)' })).toBe(false);
    expect(isMac(undefined)).toBe(false);
  });
});

describe('formatShortcut', () => {
  const mac = { isMac: true };
  const other = { isMac: false };

  it('draws the symbols of a Mac keyboard', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', { ...mac, space: 'Espace' })).toBe('⌘⇧Espace');
    expect(formatShortcut('CmdOrCtrl+K', mac)).toBe('⌘K');
    expect(formatShortcut('CommandOrControl+Enter', mac)).toBe('⌘↵');
    expect(formatShortcut('Alt+T', mac)).toBe('⌥T');
    expect(formatShortcut('Control+Option+k', mac)).toBe('⌃⌥K');
    expect(formatShortcut('Delete', mac)).toBe('⌫');
    expect(formatShortcut('CommandOrControl+Shift+Up', mac)).toBe('⌘⇧↑');
  });

  it('names the Mac keys aloud', () => {
    expect(formatShortcut('CommandOrControl+K', { ...mac, isSpoken: true })).toBe('Command+K');
    expect(formatShortcut('Alt+Shift+Space', { ...mac, isSpoken: true })).toBe('Option+Shift+Space');
  });

  it('spells the keys on Windows and Linux, without a Mac symbol or name', () => {
    expect(formatShortcut('CommandOrControl+Shift+Space', other)).toBe('Ctrl+Shift+Space');
    expect(formatShortcut('CmdOrCtrl+K', { ...other, isSpoken: true })).toBe('Ctrl+K');
    expect(formatShortcut('CommandOrControl+Enter', other)).toBe('Ctrl+Enter');
    expect(formatShortcut('Alt+k', other)).toBe('Alt+K');
    expect(formatShortcut('Option+T', other)).toBe('Alt+T');
    expect(formatShortcut('Super+Space', { ...other, space: 'Espace' })).toBe('Super+Espace');
    expect(formatShortcut('Delete', other)).toBe('Del');
    expect(formatShortcut('CommandOrControl+Shift+Up', other)).toBe('Ctrl+Shift+Up');
  });
});

describe('recordShortcut', () => {
  const key = (code: string, held: Partial<RecordedKey> = {}): RecordedKey => ({
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...held,
  });

  it('reads Command on a Mac and Ctrl elsewhere as CommandOrControl', () => {
    expect(recordShortcut(key('ArrowUp', { metaKey: true, shiftKey: true }), true)).toEqual({
      kind: 'accelerator',
      accelerator: 'CommandOrControl+Shift+Up',
    });
    expect(recordShortcut(key('ArrowUp', { ctrlKey: true, shiftKey: true }), false)).toEqual({
      kind: 'accelerator',
      accelerator: 'CommandOrControl+Shift+Up',
    });
    expect(recordShortcut(key('KeyK', { ctrlKey: true, altKey: true }), true)).toEqual({
      kind: 'accelerator',
      accelerator: 'Control+Alt+K',
    });
    expect(recordShortcut(key('KeyK', { metaKey: true }), false)).toEqual({ kind: 'accelerator', accelerator: 'Super+K' });
  });

  it('names the keys as the shell parses them, whatever the layout', () => {
    const named = (code: string) => recordShortcut(key(code, { altKey: true }), false);
    expect(named('Digit7')).toEqual({ kind: 'accelerator', accelerator: 'Alt+7' });
    expect(named('Numpad3')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Num3' });
    expect(named('F12')).toEqual({ kind: 'accelerator', accelerator: 'Alt+F12' });
    expect(named('F24')).toEqual({ kind: 'accelerator', accelerator: 'Alt+F24' });
    expect(named('ArrowLeft')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Left' });
    expect(named('Space')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Space' });
    expect(named('Enter')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Enter' });
    expect(named('Tab')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Tab' });
    expect(named('Slash')).toEqual({ kind: 'accelerator', accelerator: 'Alt+Slash' });
    expect(named('F25')).toEqual({ kind: 'unsupported' });
    expect(named('IntlBackslash')).toEqual({ kind: 'unsupported' });
  });

  it('waits while only modifiers are held', () => {
    expect(recordShortcut(key('MetaLeft', { metaKey: true }), true)).toEqual({ kind: 'modifiers', accelerator: 'CommandOrControl' });
    expect(recordShortcut(key('ShiftRight', { ctrlKey: true, shiftKey: true }), false)).toEqual({
      kind: 'modifiers',
      accelerator: 'CommandOrControl+Shift',
    });
  });

  it('asks for a modifier, cancels on Escape, resets on Backspace or Delete, leaves on Tab', () => {
    expect(recordShortcut(key('KeyA'), true)).toEqual({ kind: 'needsModifier' });
    expect(recordShortcut(key('ArrowUp'), false)).toEqual({ kind: 'needsModifier' });
    expect(recordShortcut(key('Escape'), true)).toEqual({ kind: 'cancel' });
    expect(recordShortcut(key('Escape', { metaKey: true }), true)).toEqual({ kind: 'cancel' });
    expect(recordShortcut(key('Backspace'), true)).toEqual({ kind: 'reset' });
    expect(recordShortcut(key('Delete'), false)).toEqual({ kind: 'reset' });
    expect(recordShortcut(key('Backspace', { metaKey: true }), true)).toEqual({
      kind: 'accelerator',
      accelerator: 'CommandOrControl+Backspace',
    });
    expect(recordShortcut(key('Tab'), false)).toEqual({ kind: 'leave' });
  });
});
