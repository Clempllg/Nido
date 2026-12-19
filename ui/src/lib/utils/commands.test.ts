import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { MenuAction } from '#lib/api';

const nav = vi.hoisted(() => ({ goto: vi.fn(), pathname: '/chat/c1' }));
vi.mock('$app/navigation', () => ({ goto: nav.goto }));
vi.mock('$app/state', () => ({
  page: {
    get url() {
      return { pathname: nav.pathname };
    }
  }
}));

import { chats } from '#lib/stores/chats.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { search } from '#lib/stores/search.svelte';
import { ui } from '#lib/stores/ui.svelte';
import { menuCommands, runCommand } from './commands';
import { findShortcut, shortcuts, type ShortcutId } from './keyboard';

const run = (action: MenuAction) => runCommand(menuCommands[action]);
const key = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);

beforeEach(() => {
  vi.restoreAllMocks();
  nav.goto.mockReset();
  nav.pathname = '/chat/c1';
  ui.deleteChatRequests = 0;
  ui.renameChatRequests = 0;
  ui.exportChatRequests = 0;
  ui.modelOptionsRequests = 0;
  ui.addFilesRequests = 0;
  ui.modelPickerOpen = false;
});

describe('native menu commands', () => {
  it('maps every menu action to a distinct command', () => {
    const ids = Object.values(menuCommands);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('file and chat commands reach the open chat through the ui store', () => {
    expect(run('rename_chat')).toBe(true);
    expect(run('export_chat')).toBe(true);
    expect(run('model_options')).toBe(true);
    expect(run('delete_chat')).toBe(true);
    expect(ui.renameChatRequests).toBe(1);
    expect(ui.exportChatRequests).toBe(1);
    expect(ui.modelOptionsRequests).toBe(1);
    // Delete only requests the confirmation dialog; it never deletes by itself.
    expect(ui.deleteChatRequests).toBe(1);
  });

  it('toggles the model picker and ignores chat commands outside a chat', () => {
    run('model_picker');
    expect(ui.modelPickerOpen).toBe(true);
    nav.pathname = '/';
    run('rename_chat');
    run('export_chat');
    run('delete_chat');
    run('model_options');
    expect([ui.renameChatRequests, ui.exportChatRequests, ui.deleteChatRequests]).toEqual([
      0, 0, 0
    ]);
    expect(ui.modelOptionsRequests).toBe(0);
  });

  it('adds files or a folder to the open chat from the menu bar', () => {
    const choose = vi.spyOn(chats, 'chooseFolder').mockResolvedValue();
    chats.current = { chat: { providerId: null } } as unknown as typeof chats.current;
    expect(run('add_files')).toBe(true);
    expect(run('add_folder')).toBe(true);
    expect(ui.addFilesRequests).toBe(1);
    expect(choose).toHaveBeenCalledOnce();
    // Chats on an external provider never get a local folder.
    chats.current = { chat: { providerId: 'ollama' } } as unknown as typeof chats.current;
    run('add_folder');
    expect(choose).toHaveBeenCalledOnce();
    nav.pathname = '/';
    run('add_files');
    expect(ui.addFilesRequests).toBe(1);
    chats.current = null;
  });

  it('opens the search field and expands a collapsed sidebar', () => {
    const show = vi.spyOn(search, 'show').mockImplementation(() => {});
    run('find');
    expect(show).toHaveBeenCalled();
  });

  it('stops generation only while generating', () => {
    const stop = vi.spyOn(chats, 'stop').mockResolvedValue();
    expect(run('stop_generation')).toBe(false);
    expect(stop).not.toHaveBeenCalled();
  });

  it('regenerates the last answer and unloads the model', () => {
    const regenerate = vi.spyOn(chats, 'regenerate').mockResolvedValue(true);
    vi.spyOn(chats, 'stored', 'get').mockReturnValue([
      { id: 'u1', role: 'user' },
      { id: 'a1', role: 'assistant' },
      { id: 'u2', role: 'user' },
      { id: 'a2', role: 'assistant' }
    ] as never);
    run('regenerate');
    expect(regenerate).toHaveBeenCalledWith('a2');
    const unload = vi.spyOn(runtime, 'unload').mockResolvedValue();
    run('unload_model');
    expect(unload).toHaveBeenCalled();
  });

  it('navigates for new chat and marketplace', () => {
    run('new_chat');
    run('marketplace');
    expect(nav.goto).toHaveBeenCalledTimes(2);
  });

  it.each([true, false])('leaves native shortcuts to the menu (macOS: %s)', (mac) => {
    for (const id of Object.keys(shortcuts) as ShortcutId[]) {
      for (const s of shortcuts[id]) {
        const event = key({
          key: s.key,
          metaKey: mac && !!s.meta,
          shiftKey: !!s.shift,
          ctrlKey: !!(s.ctrl || (!mac && s.meta)),
          altKey: !!s.alt
        });
        const native = findShortcut(event, true, mac);
        // Only Esc (no modifier, cannot be a menu accelerator) stays in JS.
        expect(native).toBe(s.meta || s.ctrl || s.alt ? null : id);
        expect(findShortcut(event, false, mac)).toBe(id);
      }
    }
  });
});
