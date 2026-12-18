import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { preventFileDropNavigation } from '#lib/utils/fileDrag';
import ChatFileDrop from './ChatFileDrop.svelte';

const fileHover = { dataTransfer: { types: ['Files'], files: [], dropEffect: 'none' } };
const label = 'Drop files to attach';

describe('chat file drop', () => {
  it('shows the hint only for file drags and hides it when leaving the window', async () => {
    const onfiles = vi.fn();
    render(ChatFileDrop, { enabled: true, onfiles });

    const textDrag = new Event('dragover', { bubbles: true, cancelable: true });
    Object.defineProperty(textDrag, 'dataTransfer', {
      value: { types: ['text/plain'], files: [] }
    });
    await fireEvent(window, textDrag);
    expect(textDrag.defaultPrevented).toBe(false);
    expect(screen.queryByText(label)).toBeNull();

    await fireEvent.dragEnter(window, fileHover);
    expect(screen.getByText(label)).toBeInTheDocument();
    await fireEvent.dragLeave(window, { relatedTarget: document.body });
    expect(screen.getByText(label)).toBeInTheDocument();
    await fireEvent.dragLeave(window);
    await waitFor(() => expect(screen.queryByText(label)).toBeNull());
    expect(onfiles).not.toHaveBeenCalled();
  });

  it('passes images and documents together to the chat and clears the hint', async () => {
    const onfiles = vi.fn();
    render(ChatFileDrop, { enabled: true, onfiles });
    const files = [
      new File(['image'], 'photo.png', { type: 'image/png' }),
      new File(['document'], 'notes.txt', { type: 'text/plain' })
    ];

    await fireEvent.dragOver(window, fileHover);
    expect(screen.getByText(label)).toBeInTheDocument();
    await fireEvent.drop(window, { dataTransfer: { types: ['Files'], files } });

    expect(onfiles).toHaveBeenCalledExactlyOnceWith(files);
    await waitFor(() => expect(screen.queryByText(label)).toBeNull());
  });

  it('blocks file navigation outside an active chat without attaching files', async () => {
    const onfiles = vi.fn();
    const { rerender } = render(ChatFileDrop, { enabled: true, onfiles });
    await fireEvent.dragEnter(window, fileHover);
    expect(screen.getByText(label)).toBeInTheDocument();

    await rerender({ enabled: false, onfiles });
    await waitFor(() => expect(screen.queryByText(label)).toBeNull());
    await fireEvent.dragEnter(window, fileHover);
    expect(screen.queryByText(label)).toBeNull();

    const event = new Event('drop', { cancelable: true });
    Object.defineProperty(event, 'dataTransfer', {
      value: { types: ['Files'], files: [new File(['document'], 'notes.txt')] }
    });
    window.addEventListener('drop', preventFileDropNavigation, { once: true });
    await fireEvent(window, event);

    expect(event.defaultPrevented).toBe(true);
    expect(onfiles).not.toHaveBeenCalled();
  });
});
