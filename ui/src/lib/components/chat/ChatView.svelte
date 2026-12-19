<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Download, Ellipsis, Pencil, SlidersHorizontal, Trash2 } from '@lucide/svelte';
  import { glideToBottom, reduced } from '#lib/motion';
  import type { ChatDocument } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { providers } from '#lib/stores/providers.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { search } from '#lib/stores/search.svelte';
  import { ui } from '#lib/stores/ui.svelte';
  import { PageHeader } from '../layout';
  import { Button, ConfirmDialog, IconButton, Menu, type MenuItem } from '../ui';
  import ChatFileDrop from './ChatFileDrop.svelte';
  import Composer from './Composer.svelte';
  import FindBar from './FindBar.svelte';
  import JumpToLatest from './JumpToLatest.svelte';
  import MessageList from './MessageList.svelte';
  import ModelOptions from './ModelOptions.svelte';
  import ModelPicker from './ModelPicker.svelte';
  import RuntimeBanner from './RuntimeBanner.svelte';

  let scroller = $state<HTMLDivElement>();
  let messageContent = $state<HTMLDivElement>();
  let composer = $state<ReturnType<typeof Composer>>();
  let stick = $state(true);
  let optionsOpen = $state(false);
  let renaming = $state(false);
  let draftTitle = $state('');
  let confirmingDelete = $state(false);
  let optionsTrigger = $state<HTMLButtonElement | null>(null);
  let announcement = $state('');

  const chat = $derived(chats.current?.chat ?? null);
  const stored = $derived(chats.stored);
  const live = $derived(chats.live);
  const empty = $derived(stored.length === 0 && !live);
  const provider = $derived(providers.find(chat?.providerId));
  const external = $derived(!!chat?.providerId);
  const model = $derived(external ? undefined : models.items.find((m) => m.id === chat?.modelId));
  const modelName = $derived(external ? (chat?.modelId ?? '') : (model?.displayName ?? ''));
  const title = $derived(chat?.title || t('chat.untitled'));
  const crashed = $derived(
    !external && runtime.state.kind === 'error' && runtime.state.modelId === chat?.modelId
  );
  // A provider's server is its own business: the chat can send as long as the provider exists
  // and is turned on. Connection problems surface when sending.
  const providerGone = $derived(external && providers.loaded && !provider);
  const providerOff = $derived(external && !!provider && !provider.enabled);
  const ready = $derived(
    external
      ? !!chat?.modelId && !!provider?.enabled
      : runtime.isReady && runtime.activeModel === chat?.modelId
  );
  const loadingThis = $derived(
    !external && runtime.isLoading && runtime.activeModel === chat?.modelId
  );
  const missing = $derived(!external && !!chat?.modelId && models.loaded && !model);
  const disabledReason = $derived.by(() => {
    if (!external && chats.localGenerating && !chats.generating)
      return t('chat.localGenerationBusy');
    if (ready) return null;
    if (providerGone) return t('chat.providerMissing');
    if (providerOff) return t('chat.providerDisabled');
    if (!chat?.modelId) return t('chat.composer.noModel');
    if (missing) return t('chat.model.missing');
    if (loadingThis) return t('chat.composer.loading', { model: modelName });
    if (crashed) return t('chat.composer.crashed');
    return t('chat.composer.disabledReason');
  });
  // Only a crashed model offers a manual "Reload"; models are otherwise loaded automatically.
  const canReload = $derived(!external && crashed && !!model?.available && !loadingThis);

  // A chat's model loads by itself: when the chat opens and when its model changes. Reading the
  // runtime state is untracked, so a manual Unload is not undone until the selection changes.
  let autoLoadKey = '';
  $effect(() => {
    const id = chat?.id;
    const modelId = chat?.modelId;
    const available = !external && models.loaded && !!model?.available;
    if (!id || !modelId || !available || chats.localGenerating) return;
    const key = `${id}:${modelId}`;
    if (key === autoLoadKey) return;
    untrack(() => {
      autoLoadKey = key;
      const busy = runtime.isLoading && runtime.activeModel === modelId;
      const done = runtime.isReady && runtime.activeModel === modelId;
      if (!busy && !done && runtime.state.kind !== 'error') void runtime.load(modelId);
    });
  });
  const menu: MenuItem[] = [
    { label: t('chat.header.rename'), icon: Pencil, onselect: startRename },
    { label: t('chat.header.export'), icon: Download, onselect: exportMarkdown },
    {
      label: t('chat.header.delete'),
      icon: Trash2,
      danger: true,
      onselect: () => (confirmingDelete = true)
    }
  ];

  onDestroy(() => cancelGlide());

  // Announce the end of an answer once (never per token, SPEC 6.10).
  let wasGenerating = false;
  $effect(() => {
    const now = chats.generating;
    if (wasGenerating && !now) {
      const last = untrack(() => chats.stored.findLast((m) => m.role === 'assistant'));
      announcement =
        last?.status === 'error'
          ? t('chat.responseFailed')
          : last?.status === 'stopped'
            ? t('chat.responseStopped')
            : t('chat.responseComplete');
    } else if (now) {
      announcement = '';
    }
    wasGenerating = now;
  });

  // A different chat starts at the bottom.
  $effect(() => {
    void chat?.id;
    cancelGlide();
    stick = true;
    optionsOpen = false;
    renaming = false;
    announcement = '';
  });

  // Jump to the match of the in-chat search (or of a clicked search result).
  $effect(() => {
    const id = chat?.id;
    const pending = search.pendingMessageId;
    if (id && pending && stored.some((m) => m.id === pending)) {
      search.focusMessage(pending);
      search.pendingMessageId = null;
    }
  });
  $effect(() => {
    const id = search.activeMessageId;
    const viewport = scroller;
    if (!id || !viewport) return;
    const selector = `[data-message-id="${CSS.escape(id)}"]`;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let attempts = 0;
    let settled = false;
    const reveal = () => {
      const target = viewport.querySelector(selector);
      if (!target) {
        // Not rendered yet (the chat is still loading); a message without an anchor (a model
        // switch row) never appears, so give up quietly after about a second.
        if (attempts++ < 10) timer = setTimeout(reveal, 100);
        return;
      }
      cancelGlide();
      stick = false;
      target.scrollIntoView({ block: 'center', behavior: reduced.current ? 'auto' : 'smooth' });
      // Lazily rendered answers above may still be growing; settle once more.
      if (!settled) {
        settled = true;
        timer = setTimeout(reveal, 150);
      }
    };
    reveal();
    return () => clearTimeout(timer);
  });

  // The delete-chat shortcut asks for the same confirmation as the menu.
  let seenDeleteRequests = ui.deleteChatRequests;
  $effect(() => {
    const n = ui.deleteChatRequests;
    if (n !== seenDeleteRequests) {
      seenDeleteRequests = n;
      confirmingDelete = true;
    }
  });

  // Menu commands that act on the open chat, delivered through the ui store counters.
  let seenAddFiles = ui.addFilesRequests;
  $effect(() => {
    const requests = ui.addFilesRequests;
    if (requests === seenAddFiles) return;
    seenAddFiles = requests;
    composer?.openFilePicker();
  });
  let seenRename = ui.renameChatRequests;
  let seenExport = ui.exportChatRequests;
  let seenOptions = ui.modelOptionsRequests;
  $effect(() => {
    const [rename, exported, options] = [
      ui.renameChatRequests,
      ui.exportChatRequests,
      ui.modelOptionsRequests
    ];
    if (rename !== seenRename) {
      seenRename = rename;
      startRename();
    }
    if (exported !== seenExport) {
      seenExport = exported;
      void exportMarkdown();
    }
    if (options !== seenOptions) {
      seenOptions = options;
      optionsOpen = true;
    }
  });

  // Open at the bottom and keep it in view as messages, images, and Markdown are laid out.
  $effect(() => {
    void chat?.id;
    const viewport = scroller;
    const content = messageContent;
    if (!viewport || !content) return;
    const keepBottomVisible = () => {
      if (stick) viewport.scrollTop = viewport.scrollHeight;
    };
    untrack(keepBottomVisible);
    const observer = new ResizeObserver(keepBottomVisible);
    observer.observe(content);
    observer.observe(viewport);
    return () => observer.disconnect();
  });

  function onscroll() {
    if (!scroller) return;
    stick = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 48;
  }

  let cancelGlide = () => {};

  function jump() {
    stick = true;
    cancelGlide();
    if (scroller) cancelGlide = glideToBottom(scroller);
  }

  function startRename() {
    draftTitle = chat?.title ?? '';
    renaming = true;
  }

  async function finishRename(save: boolean) {
    // Enter/Escape unmount the field, which can fire a blur: handle the first event only.
    if (!renaming) return;
    renaming = false;
    if (save && chat && draftTitle.trim() && draftTitle.trim() !== chat.title) {
      await chats.rename(chat.id, draftTitle);
    }
  }

  async function send(text: string, images?: string[], documents?: ChatDocument[]) {
    stick = true;
    if (documents?.length) return chats.send(text, images, documents);
    return images?.length ? chats.send(text, images) : chats.send(text);
  }

  async function select(modelId: string) {
    await chats.selectModel(modelId);
    composer?.focus();
  }

  async function selectExternal(providerId: string, modelId: string) {
    await chats.selectProviderModel(providerId, modelId);
    composer?.focus();
  }

  async function exportMarkdown() {
    const path = await chats.exportMarkdown();
    if (path) ui.toast(t('chat.exported'), 'success');
  }

  function closeOptions() {
    optionsOpen = false;
    // Hand focus back to the control that opened the panel.
    optionsTrigger?.focus();
  }

  async function remove() {
    if (!chat) return;
    confirmingDelete = false;
    if (await chats.remove(chat.id)) await goto(resolve('/'));
  }

  function focusOnMount(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

<PageHeader {title} ontitledblclick={startRename} titleContent={renaming ? renameField : undefined}>
  <Menu items={menu}>
    {#snippet trigger({ props })}
      <IconButton label={t('chat.header.actions')} size="sm" {...props}>
        <Ellipsis class="size-4" aria-hidden="true" />
      </IconButton>
    {/snippet}
  </Menu>
</PageHeader>

{#snippet renameField()}
  <input
    use:focusOnMount
    bind:value={draftTitle}
    aria-label={t('sidebar.chat.renameLabel')}
    onblur={() => finishRename(true)}
    onkeydown={(e) => {
      if (e.key === 'Enter') void finishRename(true);
      if (e.key === 'Escape') {
        e.stopPropagation();
        void finishRename(false);
      }
    }}
    class="h-(--control-h) w-full rounded-md border border-border-strong bg-bg px-2 text-base font-semibold text-fg"
  />
{/snippet}

{#if chat?.modelId && crashed && !external}
  <RuntimeBanner modelId={chat.modelId} modelName={modelName || chat.modelId} />
{/if}
{#if search.open && search.query.trim() && chat}
  <FindBar />
{/if}

<!-- One polite announcement when an answer ends; tokens are never announced. -->
<div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{announcement}</div>

<div class="relative flex min-h-0 flex-1 flex-col">
  <ChatFileDrop
    enabled={page.route.id === '/chat/[id]' &&
      !!chat &&
      chat.id === page.params.id &&
      !!composer &&
      !disabledReason &&
      !chats.generating &&
      !ui.settingsOpen &&
      !confirmingDelete}
    onfiles={(files) => void composer?.attachFiles(files)}
  />
  <div
    bind:this={scroller}
    {onscroll}
    class="min-h-0 flex-1 overflow-y-auto"
    style:overflow-anchor={stick ? 'none' : null}
  >
    {#if empty}
      <div class="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
        <h2 class="text-2xl font-semibold text-fg">{t('chat.greeting')}</h2>
        {#if !ready}<p class="text-sm text-fg-secondary">{t('chat.greetingHint')}</p>{/if}
      </div>
    {:else}
      <div bind:this={messageContent}>
        <MessageList messages={stored} {live} />
      </div>
    {/if}
  </div>

  {#if !stick && !empty}
    <div class="pointer-events-none absolute inset-x-0 bottom-36 flex justify-center">
      <div class="pointer-events-auto"><JumpToLatest onclick={jump} /></div>
    </div>
  {/if}

  <div class="relative shrink-0 px-6 pb-6">
    <div class="relative mx-auto max-w-[760px]">
      {#if optionsOpen}
        <ModelOptions
          onclose={closeOptions}
          ondismiss={() => (optionsOpen = false)}
          trigger={optionsTrigger}
        />
      {/if}
      <Composer
        bind:this={composer}
        {disabledReason}
        placeholder={modelName
          ? t('chat.composer.placeholder', { model: modelName })
          : t('chat.composer.placeholderNoModel')}
        generating={chats.generating}
        allowImages={!chat?.providerId}
        allowDocuments={!external}
        allowFolder={!external}
        folder={chats.folder}
        folderUnavailable={chats.folderUnavailable}
        folderBusy={chats.folderBusy}
        onpickfolder={() => void chats.chooseFolder()}
        onremovefolder={() => void chats.removeFolder()}
        onsend={send}
        onstop={() => chats.stop()}
      >
        {#snippet reasonAction()}
          {#if canReload}
            <Button size="sm" onclick={() => chat?.modelId && runtime.load(chat.modelId)}>
              {t('chat.composer.reload', { model: modelName })}
            </Button>
          {/if}
        {/snippet}
        {#snippet controls()}
          <ModelPicker
            modelId={chat?.modelId ?? null}
            providerId={chat?.providerId ?? null}
            onselect={select}
            onselectProvider={selectExternal}
          />
          <IconButton
            label={t('options.trigger')}
            size="sm"
            bind:ref={optionsTrigger}
            aria-expanded={optionsOpen}
            aria-haspopup="dialog"
            onclick={() => (optionsOpen = !optionsOpen)}
          >
            <SlidersHorizontal class="size-4" aria-hidden="true" />
          </IconButton>
        {/snippet}
      </Composer>
    </div>
  </div>
</div>

<ConfirmDialog
  open={confirmingDelete}
  title={t('chat.delete.title')}
  description={t('chat.delete.description', { title })}
  confirmLabel={t('chat.delete.confirm')}
  destructive
  onconfirm={remove}
  oncancel={() => (confirmingDelete = false)}
/>
