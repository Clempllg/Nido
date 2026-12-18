import { render, screen } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { describe, expect, it } from 'vitest';
import Host from '#lib/testing/TestHost.svelte';
import Sidebar from './Sidebar.svelte';

describe('Sidebar layout', () => {
  it('keeps navigation and status above the chat list and only Settings at the bottom', () => {
    render(Host, { component: Sidebar as unknown as Component<never> });
    const nav = screen.getByRole('navigation');
    const position = (el: Element) => [...nav.querySelectorAll('*')].indexOf(el as HTMLElement);

    const newChat = screen.getByRole('link', { name: /New chat/ });
    const marketplace = screen.getByRole('link', { name: /Marketplace/ });
    const status = screen.getByRole('button', { name: /Open the model picker|picker/i });
    const settings = screen.getByRole('button', { name: /Settings/ });
    const chatList = nav.querySelector('.overflow-y-auto')!;

    expect(position(newChat)).toBeLessThan(position(marketplace));
    expect(position(marketplace)).toBeLessThan(position(status));
    expect(position(status)).toBeLessThan(position(chatList));
    expect(position(chatList)).toBeLessThan(position(settings));
  });
});
