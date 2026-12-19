import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { resetMockChats } from '#lib/api/mockChat';
import { resetMockDownloads } from '#lib/api/mockDownloads';
import { parseAnswer } from '#lib/markdown/chat';
import { resolveLanguage } from '#lib/markdown/highlight';
import { chats } from '#lib/stores/chats.svelte';
import { models } from '#lib/stores/models.svelte';
import { runtime } from '#lib/stores/runtime.svelte';
import { ui } from '#lib/stores/ui.svelte';
import Host from '#lib/testing/TestHost.svelte';
import Composer from './Composer.svelte';
import MarkdownContent from './MarkdownContent.svelte';
import ModelOptions from './ModelOptions.svelte';
import ModelPicker from './ModelPicker.svelte';

const installed = (id: string, name: string, rating: string, lastUsedAt: number | null) => ({
  id,
  repoId: id.split(':')[0]!,
  quant: id.split(':')[1]!,
  displayName: name,
  files: [{ path: `/m/${name}.gguf`, size: 100, sha256: null }],
  totalBytes: 100,
  architecture: 'llama',
  sizeLabel: '1B',
  contextLength: 32768,
  available: true,
  installedAt: 1,
  lastUsedAt,
  rating
});

beforeEach(async () => {
  localStorage.clear();
  resetMockDownloads();
  resetMockChats();
  ui.modelPickerOpen = false;
  chats.close();
  localStorage.setItem(
    'nido.mock.installed',
    JSON.stringify([
      installed('a/Alpha:Q4_K_M', 'Alpha', 'good', 30),
      installed('b/Beta:Q4_K_M', 'Beta', 'fair', 20),
      installed('c/Gamma:Q4_K_M', 'Gamma', 'wontFit', null),
      installed('d/Delta:Q4_K_M', 'Delta', 'good', null)
    ])
  );
  await models.refresh();
});

describe('Markdown rendering', () => {
  it('splits fenced code from sanitized HTML', () => {
    const blocks = parseAnswer(
      'Hi <script>alert(1)</script> **there**\n\n```ts\nconst a = 1;\n```\n'
    );
    expect(blocks.map((b) => b.kind)).toEqual(['html', 'code']);
    const html = blocks[0] as { html: string };
    expect(html.html).toContain('<strong>there</strong>');
    expect(html.html).not.toContain('<script');
    expect(blocks[1]).toEqual({ kind: 'code', lang: 'ts', code: 'const a = 1;' });
  });

  it('drops images, non-https links and handlers', () => {
    const [block] = parseAnswer(
      '![x](https://evil.test/a.png) [a](javascript:alert(1)) [b](https://ok.test) <b onclick="x()">y</b>'
    ) as { html: string }[];
    expect(block!.html).not.toContain('<img');
    expect(block!.html).not.toContain('javascript:');
    expect(block!.html).not.toContain('onclick');
    expect(block!.html).toContain('href="https://ok.test"');
  });

  it('treats an unterminated fence (streaming) as code', () => {
    expect(parseAnswer('Look:\n\n```py\nprint(1)')[1]).toMatchObject({ kind: 'code', lang: 'py' });
  });

  it('maps fence labels to supported grammars', () => {
    expect(resolveLanguage('ts')).toBe('typescript');
    expect(resolveLanguage('Python title="x"')).toBe('python');
    expect(resolveLanguage('sh')).toBe('bash');
    expect(resolveLanguage('klingon')).toBeNull();
    expect(resolveLanguage(undefined)).toBeNull();
  });

  it('renders a code block with a language label and a copy button', async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
    render(Host, {
      component: MarkdownContent,
      childProps: { source: 'Intro\n\n```klingon\nqapla\n```\n' }
    });
    expect(screen.getByTestId('code-block')).toHaveTextContent('klingon');
    expect(screen.getByText('qapla')).toBeInTheDocument(); // plain-text fallback
    await user.click(screen.getByRole('button', { name: 'Copy code' }));
    expect(writeText).toHaveBeenCalledWith('qapla');
    expect(await screen.findByRole('button', { name: 'Copied' })).toBeInTheDocument();
  });
});

describe('Composer', () => {
  const setup = (props: Record<string, unknown> = {}) => {
    const onsend = vi.fn();
    const onstop = vi.fn();
    render(Host, {
      component: Composer,
      childProps: { placeholder: 'Message', generating: false, onsend, onstop, ...props }
    });
    return { onsend, onstop, user: userEvent.setup() };
  };

  it('previews a pasted image and retains it after a rejected send', async () => {
    const onsend = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const { user } = setup({ allowImages: true, onsend });
    const file = new File(['image'], 'clipboard.png', { type: 'image/png' });
    await fireEvent.paste(screen.getByRole('textbox'), {
      clipboardData: { files: [file], getData: () => '' }
    });
    expect(await screen.findByRole('img', { name: 'Attached image 1' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(onsend).toHaveBeenCalledWith('', ['data:image/png;base64,aW1hZ2U=']);
    expect(screen.getByRole('img', { name: 'Attached image 1' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(screen.queryByRole('img', { name: 'Attached image 1' })).toBeNull());
  });

  it('removes the last image preview when its remove button is clicked', async () => {
    const { user, onsend } = setup({ allowImages: true });
    const file = new File(['image'], 'clipboard.png', { type: 'image/png' });
    await fireEvent.paste(screen.getByRole('textbox'), {
      clipboardData: { files: [file], getData: () => '' }
    });
    const preview = await screen.findByRole('img', { name: 'Attached image 1' });
    await user.click(screen.getByRole('button', { name: 'Remove image 1' }));
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
    await waitFor(() => expect(preview).not.toBeInTheDocument());
    expect(onsend).not.toHaveBeenCalled();
  });

  it('sends on Enter and keeps Shift+Enter for new lines', async () => {
    const { onsend, user } = setup();
    const box = screen.getByRole('textbox', { name: 'Message' });
    await user.type(box, 'line one{Shift>}{Enter}{/Shift}line two');
    expect(onsend).not.toHaveBeenCalled();
    await user.keyboard('{Enter}');
    expect(onsend).toHaveBeenCalledWith('line one\nline two');
    expect(box).toHaveValue('');
  });

  it('never sends empty messages', async () => {
    const { onsend, user } = setup();
    await user.type(screen.getByRole('textbox'), '   {Enter}');
    expect(onsend).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Send' })).toBeDisabled();
  });

  it('turns Send into Stop while generating', async () => {
    const { onstop, user } = setup({ generating: true });
    expect(screen.queryByRole('button', { name: 'Send' })).toBeNull();
    await user.click(screen.getByRole('button', { name: /Stop generating/ }));
    expect(onstop).toHaveBeenCalled();
  });

  it('is disabled with an inline reason when no model is ready', () => {
    setup({ disabledReason: 'Load a model to start chatting' });
    expect(screen.getByTestId('reason')).toHaveTextContent('Load a model to start chatting');
    expect(screen.getByRole('textbox')).toBeDisabled();
  });
});

describe('ModelPicker', () => {
  async function open(modelId: string | null = 'a/Alpha:Q4_K_M') {
    const onselect = vi.fn();
    render(Host, { component: ModelPicker, childProps: { modelId, onselect } });
    ui.modelPickerOpen = true;
    const search = await screen.findByRole('combobox', { name: 'Search models' });
    return { onselect, search, user: userEvent.setup() };
  }

  it('lists recent models first, then the rest, with ratings', async () => {
    await open();
    const options = await screen.findAllByRole('option');
    expect(options.map((o) => o.textContent?.replace(/\s+/g, ' ').trim().split(' ')[0])).toEqual([
      'Alpha',
      'Beta',
      'Gamma',
      'Delta'
    ]);
    expect(screen.getByText('Recent')).toBeInTheDocument();
    expect(screen.getByText('Installed')).toBeInTheDocument();
    expect(screen.getByText("Won't fit now")).toBeInTheDocument();
    expect(screen.getAllByRole('option')[0]).toHaveAttribute('aria-selected', 'true');
  });

  it('navigates with the arrow keys and selects with Enter', async () => {
    const { onselect, user } = await open();
    await screen.findAllByRole('option');
    await user.keyboard('{ArrowDown}');
    // Floating UI hides the popover in jsdom (no layout), hence `hidden: true`.
    await waitFor(() =>
      expect(screen.getAllByRole('option', { hidden: true })[1]).toHaveClass('bg-accent-subtle')
    );
    await user.keyboard('{Enter}');
    expect(onselect).toHaveBeenCalledWith('b/Beta:Q4_K_M');
    await waitFor(() => expect(ui.modelPickerOpen).toBe(false));
  });

  it('filters while typing and shows an empty state', async () => {
    const { search, user } = await open();
    await user.type(search, 'del');
    await waitFor(() => expect(screen.getAllByRole('option', { hidden: true })).toHaveLength(1));
    expect(screen.getByRole('option', { hidden: true })).toHaveTextContent('Delta');
    await user.clear(search);
    await user.type(search, 'zzz');
    expect(await screen.findByText('No installed model matches your search.')).toBeInTheDocument();
  });

  it('asks for confirmation before loading a model that will not fit', async () => {
    const { onselect, user } = await open();
    await user.click(await screen.findByRole('option', { name: /Gamma/, hidden: true }));
    expect(onselect).not.toHaveBeenCalled();
    expect(await screen.findByText('Load Gamma anyway?')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Load Anyway' }));
    expect(onselect).toHaveBeenCalledWith('c/Gamma:Q4_K_M');
  });
});

describe('ModelOptions', () => {
  async function setup() {
    const id = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(id);
    await runtime.init();
    await runtime.load('a/Alpha:Q4_K_M');
    const onclose = vi.fn();
    render(Host, { component: ModelOptions, childProps: { onclose } });
    return userEvent.setup();
  }

  it('dismisses on a press outside the panel but not inside it', async () => {
    const id = (await chats.create('a/Alpha:Q4_K_M'))!;
    await chats.open(id);
    await runtime.init();
    await runtime.load('a/Alpha:Q4_K_M');
    const ondismiss = vi.fn();
    render(Host, { component: ModelOptions, childProps: { onclose: vi.fn(), ondismiss } });
    const user = userEvent.setup();
    await user.click(screen.getByRole('radio', { name: 'Creative' }));
    expect(ondismiss).not.toHaveBeenCalled();
    await user.click(document.body);
    expect(ondismiss).toHaveBeenCalledTimes(1);
  });

  it('applies presets instantly and shows Custom after an edit', async () => {
    const user = await setup();
    await user.click(screen.getByRole('radio', { name: 'Creative' }));
    await waitFor(() => expect(chats.options?.preset).toBe('creative'));
    // Presets hide the raw values behind the Sampling disclosure.
    expect(screen.queryByRole('spinbutton', { name: 'Temperature' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Sampling' }));
    const temperature = screen.getByRole('spinbutton', { name: 'Temperature' });
    await user.clear(temperature);
    await user.type(temperature, '0.4');
    await user.tab();
    await waitFor(() => expect(chats.options?.preset).toBe('custom'));
    expect(screen.queryByRole('button', { name: 'Apply' })).toBeNull();
  });

  it('needs Apply (and a reload) to change the context length', async () => {
    const user = await setup();
    expect(runtime.loadOptions?.contextLength).toBe(8192);
    await user.click(screen.getByRole('radio', { name: '16K' }));
    expect(screen.getByText(/Applying will reload the model/)).toBeInTheDocument();
    expect(runtime.loadOptions?.contextLength).toBe(8192); // nothing happened yet
    await user.click(screen.getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(runtime.loadOptions?.contextLength).toBe(16384));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Apply' })).toBeNull());
  });

  it('resets to the resolved defaults', async () => {
    const user = await setup();
    await chats.setOptions({ preset: 'precise' });
    await user.click(screen.getByRole('button', { name: 'Reset to defaults' }));
    await waitFor(() => expect(chats.options?.preset).toBe('balanced'));
  });
});
