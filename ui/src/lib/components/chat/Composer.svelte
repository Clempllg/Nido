<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ArrowUp, FileCode, ImagePlus, Square, X } from '@lucide/svelte';
  import {
    composeSnippetMessage,
    MAX_SOURCE_BYTES,
    readSourceFile,
    snippetFromPaste,
    type CodeSnippet
  } from '#lib/markdown/snippets';
  import { t, type MessageKey } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import { formatShortcut, shortcuts } from '#lib/utils/keyboard';
  import { IconButton } from '../ui';
  import SnippetCard from './SnippetCard.svelte';

  interface Props {
    /** Disables the input and explains why. */
    disabledReason?: string | null;
    /** Rendered next to the reason (e.g. a "Load model" button). */
    reasonAction?: Snippet;
    placeholder: string;
    generating: boolean;
    /** Controls on the left of the bottom row (model picker, options). */
    controls?: Snippet;
    allowImages?: boolean;
    onsend: (text: string, images?: string[]) => void | Promise<boolean>;
    onstop: () => void;
  }

  let {
    disabledReason = null,
    reasonAction,
    placeholder,
    generating,
    controls,
    allowImages = false,
    onsend,
    onstop
  }: Props = $props();

  const MAX_LINES = 10;

  let value = $state('');
  let input = $state<HTMLTextAreaElement>();
  let sourcePicker = $state<HTMLInputElement>();
  let snippets = $state<(CodeSnippet & { id: number })[]>([]);
  let fileError = $state('');
  let readingFiles = $state(false);
  let nextId = 0;
  const MAX_IMAGES = 4;
  const MAX_IMAGE_BYTES = 5 * 1024 * 1024;
  const MIME_TYPES = ['image/png', 'image/jpeg'];

  let picker = $state<HTMLInputElement>();
  let images = $state<{ id: number; source: string }[]>([]);
  let nextImageId = 0;
  let imageError = $state<MessageKey>();
  let reading = $state(false);
  let sending = $state(false);
  const canAttach = $derived(allowImages && !disabledReason && !generating && !sending && !reading);
  const canSend = $derived(
    !disabledReason &&
      !generating &&
      !sending &&
      !reading &&
      !readingFiles &&
      (images.length ? allowImages : value.trim().length > 0 || snippets.length > 0)
  );

  function readImage(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject;
      reader.readAsDataURL(file);
    });
  }

  async function attach(files: File[]) {
    if (!canAttach || !files.length) return;
    if (
      files.some(
        (file) => !MIME_TYPES.includes(file.type) || !file.size || file.size > MAX_IMAGE_BYTES
      )
    ) {
      imageError = 'chat.composer.invalidImage';
      return;
    }
    if (images.length + files.length > MAX_IMAGES) {
      imageError = 'chat.composer.imageLimit';
      return;
    }
    reading = true;
    imageError = undefined;
    try {
      const sources = await Promise.all(files.map(readImage));
      images = [...images, ...sources.map((source) => ({ id: nextImageId++, source }))];
    } catch {
      imageError = 'chat.composer.invalidImage';
    } finally {
      reading = false;
    }
  }

  function onpaste(event: ClipboardEvent) {
    if (sending) return;
    const files = Array.from(event.clipboardData?.files ?? []).filter((file) =>
      file.type.startsWith('image/')
    );
    if (files.length && canAttach) {
      event.preventDefault();
      void attach(files);
      return;
    }
    // Let the browser handle ordinary clipboard text and other attachment types.
    const text = event.clipboardData?.getData('text/plain') ?? '';
    if (text.length > MAX_SOURCE_BYTES) return;
    const snippet = snippetFromPaste(text);
    if (!snippet) return;
    event.preventDefault();
    snippets.push({ ...snippet, id: nextId++ });
  }

  async function addSourceFiles(event: Event) {
    const picker = event.currentTarget as HTMLInputElement;
    const files = Array.from(picker.files ?? []);
    picker.value = '';
    if (!files.length) return;
    readingFiles = true;
    const results = await Promise.allSettled(files.map(readSourceFile));
    for (const result of results) {
      if (result.status === 'fulfilled') snippets.push({ ...result.value, id: nextId++ });
    }
    fileError = results.some((result) => result.status === 'rejected')
      ? t('chat.snippets.fileError')
      : '';
    readingFiles = false;
    focus();
  }

  /** Grows the textarea from 1 to 10 lines, then scrolls. */
  function resize() {
    if (!input) return;
    input.style.height = 'auto';
    const line = parseFloat(getComputedStyle(input).lineHeight) || 20;
    input.style.height = `${Math.min(input.scrollHeight, line * MAX_LINES)}px`;
  }

  $effect(() => {
    void value;
    resize();
  });

  async function submit() {
    if (!canSend) return;
    const draft = value;
    const text = composeSnippetMessage(draft, snippets);
    const sources = images.map((image) => image.source);
    sending = true;
    try {
      const accepted = await (sources.length ? onsend(text, sources) : onsend(text));
      if (accepted === false) return;
      if (value === draft) value = '';
      images = [];
      snippets = [];
      fileError = '';
      imageError = undefined;
    } finally {
      sending = false;
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submit();
    }
  }

  /** Lets the page focus the composer, e.g. after picking a model. */
  export function focus() {
    input?.focus();
  }
</script>

<div class={cn('rounded-xl bg-surface')}>
  {#if disabledReason}
    <div class="flex items-center gap-3 px-4 pt-3 text-sm text-fg-secondary" data-testid="reason">
      <span class="min-w-0 flex-1">{disabledReason}</span>
      {@render reasonAction?.()}
    </div>
  {/if}
  {#if images.length}
    <div class="flex flex-wrap gap-2 px-4 pt-3">
      {#each images as image (image.id)}
        <div class="relative">
          <img
            src={image.source}
            alt={t('chat.composer.attachedImage')}
            class="size-20 rounded-md object-cover"
          />
          <IconButton
            label={t('chat.composer.removeImage')}
            class="absolute end-0 top-0 bg-surface"
            disabled={sending}
            onclick={() => {
              images = images.filter((entry) => entry.id !== image.id);
              imageError = undefined;
            }}
          >
            <X class="size-4" aria-hidden="true" />
          </IconButton>
        </div>
      {/each}
    </div>
  {/if}
  {#if imageError}
    <p class="px-4 pt-2 text-sm text-fg-secondary" role="status">{t(imageError)}</p>
  {/if}
  {#if snippets.length}
    <div class="grid max-h-60 gap-2 overflow-auto px-4 pt-3">
      {#each snippets as snippet (snippet.id)}
        <SnippetCard
          {snippet}
          onremove={() => {
            snippets = snippets.filter((item) => item.id !== snippet.id);
            focus();
          }}
        />
      {/each}
    </div>
  {/if}
  {#if fileError}
    <p role="alert" class="px-4 pt-3 text-sm text-poor-text">{fileError}</p>
  {/if}
  <textarea
    bind:this={input}
    bind:value
    {onkeydown}
    {onpaste}
    rows="1"
    disabled={!!disabledReason}
    {placeholder}
    aria-label={t('chat.composer.label')}
    class="block max-h-60 w-full resize-none bg-transparent px-4 pt-3 pb-1 text-base text-fg outline-none placeholder:text-fg-secondary disabled:opacity-50 nido-bare-focus"
  ></textarea>
  <div class="flex items-center gap-1 px-2 pb-2">
    <div class="flex min-w-0 flex-1 items-center gap-1">
      {@render controls?.()}
      <input bind:this={sourcePicker} type="file" multiple hidden onchange={addSourceFiles} />
      <IconButton
        label={t('chat.snippets.attach')}
        disabled={!!disabledReason || generating || sending || readingFiles}
        onclick={() => sourcePicker?.click()}
      >
        <FileCode class="size-4" aria-hidden="true" />
      </IconButton>
    </div>
    {#if allowImages}
      <input
        bind:this={picker}
        type="file"
        accept={MIME_TYPES.join(',')}
        multiple
        hidden
        onchange={() => {
          if (!picker) return;
          void attach(Array.from(picker.files ?? []));
          picker.value = '';
        }}
      />
      <IconButton
        label={t('chat.composer.attachImage')}
        disabled={!canAttach}
        onclick={() => picker?.click()}
      >
        <ImagePlus class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
    {#if generating}
      <IconButton
        label="{t('chat.composer.stop')} ({formatShortcut(shortcuts.stopGeneration[0])})"
        onclick={onstop}
        class="bg-fg text-bg hover:bg-fg hover:text-bg"
      >
        <Square class="size-3.5 fill-current" aria-hidden="true" />
      </IconButton>
    {:else}
      <IconButton
        label={t('chat.composer.send')}
        disabled={!canSend}
        onclick={submit}
        class={canSend ? 'bg-accent text-accent-fg hover:bg-accent-hover hover:text-accent-fg' : ''}
      >
        <ArrowUp class="size-4" aria-hidden="true" />
      </IconButton>
    {/if}
  </div>
</div>
