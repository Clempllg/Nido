import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ChatSummary } from '#lib/api';
import { chats, type UiMessage } from '#lib/stores/chats.svelte';
import Host from '#lib/testing/TestHost.svelte';
import { crossfadePair } from '#lib/motion';
import ChatListItem from './ChatListItem.svelte';

const chat = { id: 'c1', title: 'Hello', modelId: null } as unknown as ChatSummary;
const pill = (() => {
  const [send, receive] = crossfadePair();
  return { send, receive };
})();

function row() {
  return render(Host, { component: ChatListItem, childProps: { chat, active: false, pill } });
}

afterEach(() => {
  chats.streams = {};
  chats.unseen = {};
});

describe('chat activity indicator', () => {
  it('shows nothing for an idle chat', () => {
    row();
    expect(screen.queryByRole('progressbar')).toBeNull();
    expect(screen.queryByText('New reply')).toBeNull();
  });

  it('shows a spinning ring while a reply is generated', () => {
    chats.streams = { c1: { id: 'm', streaming: true } as unknown as UiMessage };
    row();
    const ring = screen.getByRole('progressbar', { name: 'Generating a reply' });
    expect(ring).not.toHaveAttribute('aria-valuenow');
  });

  it('shows a filled dot for a finished reply that has not been seen', () => {
    chats.unseen = { c1: true };
    row();
    expect(screen.queryByRole('progressbar')).toBeNull();
    expect(screen.getByText('New reply')).toBeInTheDocument();
  });
});
