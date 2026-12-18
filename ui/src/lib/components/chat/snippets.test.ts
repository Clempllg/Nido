import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import {
  composeSnippetMessage,
  readSnippetMessage,
  snippetFromPaste
} from '#lib/markdown/snippets';
import Host from '#lib/testing/TestHost.svelte';
import Composer from './Composer.svelte';
import MessageItem from './MessageItem.svelte';

const code = Array.from({ length: 10 }, (_, n) => `const value${n} = ${n};`).join('\n');

function composer(onsend = vi.fn()) {
  const view = render(Host, {
    component: Composer,
    childProps: { placeholder: 'Message', generating: false, onsend, onstop: vi.fn() }
  });
  return { ...view, onsend, input: screen.getByRole('textbox') };
}

describe('code snippets', () => {
  it('round-trips multiple snippets and preserves nested fences and leading/trailing whitespace', () => {
    const snippets = [
      { code: '\n```js\nconst x = 1;\n```\n\n', language: 'markdown', filename: 'π [demo].md' },
      { code: '\nprint(1)\n', language: 'python' }
    ];
    const content = composeSnippetMessage('Review these', snippets);
    expect(content).toContain('const x = 1;');
    expect(readSnippetMessage(content)).toEqual({ text: 'Review these', snippets });
    expect(readSnippetMessage('ordinary ``` code')).toEqual({
      text: 'ordinary ``` code',
      snippets: []
    });
  });

  it('keeps multiline prose ordinary and detects substantial fenced code', () => {
    const prose = 'This is a paragraph describing how the current approach works.\n'.repeat(10);
    expect(snippetFromPaste(prose)).toBeNull();
    expect(snippetFromPaste('```py\n' + 'print("Hello")\n'.repeat(9) + '```')).toMatchObject({
      language: 'python'
    });
  });

  it('keeps a long paste reviewable and removable before sending', async () => {
    const { input, onsend } = composer();
    const user = userEvent.setup();
    await fireEvent.paste(input, { clipboardData: { getData: () => code } });
    expect(input).toHaveValue('');
    await user.click(screen.getByText('Pasted code'));
    expect(screen.getByTestId('code-block')).toHaveTextContent('javascript');
    await user.click(screen.getByRole('button', { name: 'Remove Pasted code' }));
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();

    await fireEvent.paste(input, { clipboardData: { getData: () => code } });
    await user.type(input, 'Review this{Enter}');
    expect(readSnippetMessage(onsend.mock.calls[0]![0])).toEqual({
      text: 'Review this',
      snippets: [{ code, language: 'javascript' }]
    });
  });

  it('adds a source file by name and allows attachment-only messages', async () => {
    const { container, onsend } = composer();
    const user = userEvent.setup();
    const file = new File(['print(42)\n'], 'my script.py', { type: 'text/plain' });
    await user.upload(container.querySelector<HTMLInputElement>('input[type=file]')!, file);
    await screen.findByText('my script.py');
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(readSnippetMessage(onsend.mock.calls[0]![0])).toEqual({
      text: '',
      snippets: [{ code: 'print(42)\n', language: 'python', filename: 'my script.py' }]
    });
  });

  it('previews mixed pasted attachments from the clipboard item list', async () => {
    const onsend = vi.fn();
    render(Host, {
      component: Composer,
      childProps: {
        placeholder: 'Message',
        generating: false,
        allowImages: true,
        onsend,
        onstop: vi.fn()
      }
    });
    const files = [
      new File(['print(42)'], 'example.py', { type: 'text/plain' }),
      new File(['image'], 'photo.JPG'),
      new File([new Uint8Array([0, 159])], 'document.pdf', { type: 'application/pdf' })
    ];
    const input = screen.getByRole('textbox');
    await fireEvent.paste(input, {
      clipboardData: {
        files: [],
        items: files.map((file) => ({ kind: 'file', getAsFile: () => file })),
        getData: () => code
      }
    });
    await screen.findByText('example.py');
    await screen.findByRole('img');
    expect(screen.getByRole('alert')).toHaveTextContent('Nido model');
    await userEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(readSnippetMessage(onsend.mock.calls[0]![0]).snippets).toEqual([
      { code: 'print(42)', language: 'python', filename: 'example.py' }
    ]);
    expect(onsend.mock.calls[0]![1]).toEqual(['data:image/jpeg;base64,aW1hZ2U=']);
  });

  it('leaves ordinary text insertion to the browser', async () => {
    const { input } = composer();
    const event = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'clipboardData', { value: { getData: () => 'normal text' } });
    await fireEvent(input, event);
    expect(event.defaultPrevented).toBe(false);
  });

  it('previews a local document from the clipboard and sends its extracted text', async () => {
    const onsend = vi.fn().mockResolvedValue(true);
    render(Host, {
      component: Composer,
      childProps: {
        placeholder: 'Message',
        generating: false,
        allowDocuments: true,
        onsend,
        onstop: vi.fn()
      }
    });
    const file = new File(['Lemons grow on trees.'], 'notes.txt', { type: 'text/plain' });
    await fireEvent.paste(screen.getByRole('textbox'), {
      clipboardData: { files: [file], getData: () => '' }
    });
    expect(await screen.findByText('notes.txt')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(onsend).toHaveBeenCalledWith('', undefined, [
      { name: 'notes.txt', sections: [{ page: null, text: 'Lemons grow on trees.' }] }
    ]);
  });

  it('keeps code and images together through a rejected send and retry', async () => {
    const onsend = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    render(Host, {
      component: Composer,
      childProps: {
        placeholder: 'Message',
        generating: false,
        allowImages: true,
        onsend,
        onstop: vi.fn()
      }
    });
    const input = screen.getByRole('textbox');
    await fireEvent.paste(input, { clipboardData: { getData: () => code } });
    const file = new File(['image'], 'clipboard.png', { type: 'image/png' });
    await fireEvent.paste(input, { clipboardData: { files: [file], getData: () => '' } });
    await screen.findByRole('img');
    const user = userEvent.setup();
    const send = screen.getByRole('button', { name: 'Send' });
    await user.click(send);
    expect(screen.getByText('Pasted code')).toBeVisible();
    await user.click(send);
    expect(onsend.mock.calls[0]).toEqual(onsend.mock.calls[1]);
    expect(onsend).toHaveBeenCalledWith(expect.stringContaining(code), [
      'data:image/png;base64,aW1hZ2U='
    ]);
    expect(screen.queryByText('Pasted code')).toBeNull();
    expect(screen.queryByRole('img')).toBeNull();
  });

  it('renders stored source as a named, copyable highlighted code block', async () => {
    const user = userEvent.setup();
    const clipboard = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
    const content = composeSnippetMessage('Check this', [
      { code, language: 'javascript', filename: 'example.js' }
    ]);
    render(Host, {
      component: MessageItem,
      childProps: { message: { id: 'm1', role: 'user', content } }
    });
    expect(screen.getByText('Check this')).toBeInTheDocument();
    await user.click(screen.getByText('example.js'));
    const block = screen.getByTestId('code-block');
    expect(block).toHaveTextContent('javascript');
    await user.click(within(block).getByRole('button', { name: 'Copy code' }));
    expect(clipboard).toHaveBeenCalledWith(code);
  });
});
