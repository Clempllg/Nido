<script lang="ts">
  import { tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Ellipsis, Pencil, SlidersHorizontal, Trash2 } from '@lucide/svelte';
  import { t } from '#lib/i18n/t';
  import { chats } from '#lib/stores/chats.svelte';
  import { models } from '#lib/stores/models.svelte';
  import { runtime } from '#lib/stores/runtime.svelte';
  import { PageHeader } from '../layout';
  import { Button, ConfirmDialog, IconButton, Menu, type MenuItem } from '../ui';
  import Composer from './Composer.svelte';
  import JumpToLatest from './JumpToLatest.svelte';
  import MessageList from './MessageList.svelte';
  import ModelOptions from './ModelOptions.svelte';
  import ModelPicker from './ModelPicker.svelte';

  let scroller = $state<HTMLDivElement>();
  let composer = $state<ReturnType<typeof Composer>>();
  let stick = $state(true);
  let optionsOpen = $state(false);
  let renaming = $state(false);
  let draftTitle = $state('');
  let confirmingDelete = $state(false);

  const chat = $derived(chats.current?.chat ?? null);
  const messages = $derived(chats.messages);
  const model = $derived(models.items.find((m) => m.id === chat?.modelId));
  const modelName = $derived(model?.displayName ?? '');
  const title = $derived(chat?.title || t('chat.untitled'));
  const crashed = $derived(
    runtime.state.kind === 'error' && runtime.state.modelId === chat?.modelId
  );
  const ready = $derived(runtime.isReady && runtime.activeModel === chat?.modelId);
  const loadingThis = $derived(runtime.isLoading && runtime.activeModel === chat?.modelId);
  const disabledReason = $derived.by(() => {
    if (ready) return null;
    if (!chat?.modelId) return t('chat.composer.noModel');
    if (loadingThis) return t('chat.composer.loading', { model: modelName });
    if (crashed) return t('chat.composer.crashed');
    return t('chat.composer.disabledReason');
  });
  const canLoad = $derived(!!chat?.modelId && !!model?.available && !loadingThis && !ready);
  const menu: MenuItem[] = [
    { label: t('chat.header.rename'), icon: Pencil, onselect: startRename },
    {
      label: t('chat.header.delete'),
      icon: Trash2,
      danger: true,
      onselect: () => (confirmingDelete = true)
    }
  ];

  // Follow the bottom while an answer streams, unless the user scrolled up.
  $effect(() => {
    const last = messages.at(-1);
    void [messages.length, last?.content.length, last?.reasoning?.length];
    if (stick) void tick().then(() => scroller && (scroller.scrollTop = scroller.scrollHeight));
  });

  // A different chat starts at the bottom.
  $effect(() => {
    void chat?.id;
    stick = true;
    optionsOpen = false;
    renaming = false;
  });

  function onscroll() {
    if (!scroller) return;
    stick = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 48;
  }

  function jump() {
    stick = true;
    if (scroller) scroller.scrollTo({ top: scroller.scrollHeight, behavior: 'smooth' });
  }

  function startRename() {
    draftTitle = chat?.title ?? '';
    renaming = true;
  }

  async function finishRename(save: boolean) {
    renaming = false;
    if (save && chat && draftTitle.trim() && draftTitle.trim() !== chat.title) {
      await chats.rename(chat.id, draftTitle);
    }
  }

  async function send(text: string) {
    stick = true;
    await chats.send(text);
  }

  async function select(modelId: string) {
    await chats.selectModel(modelId);
    composer?.focus();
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

<div class="relative flex min-h-0 flex-1 flex-col">
  <div bind:this={scroller} {onscroll} class="min-h-0 flex-1 overflow-y-auto">
    {#if messages.length === 0}
      <div class="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
        <h2 class="text-2xl font-semibold text-fg">{t('chat.greeting')}</h2>
        {#if !ready}<p class="text-sm text-fg-secondary">{t('chat.greetingHint')}</p>{/if}
      </div>
    {:else}
      <MessageList {messages} />
    {/if}
  </div>

  {#if !stick && messages.length > 0}
    <div class="pointer-events-none absolute inset-x-0 bottom-36 flex justify-center">
      <div class="pointer-events-auto"><JumpToLatest onclick={jump} /></div>
    </div>
  {/if}

  <div class="relative shrink-0 px-6 pb-6">
    <div class="relative mx-auto max-w-[760px]">
      {#if optionsOpen}
        <ModelOptions onclose={() => (optionsOpen = false)} />
      {/if}
      <Composer
        bind:this={composer}
        {disabledReason}
        placeholder={modelName
          ? t('chat.composer.placeholder', { model: modelName })
          : t('chat.composer.placeholderNoModel')}
        generating={chats.generating}
        onsend={send}
        onstop={() => chats.stop()}
      >
        {#snippet reasonAction()}
          {#if canLoad}
            <Button size="sm" onclick={() => chat?.modelId && runtime.load(chat.modelId)}>
              {crashed
                ? t('chat.composer.reload', { model: modelName })
                : t('chat.composer.load', { model: modelName })}
            </Button>
          {/if}
        {/snippet}
        {#snippet controls()}
          <ModelPicker modelId={chat?.modelId ?? null} onselect={select} />
          <IconButton
            label={t('options.trigger')}
            size="sm"
            aria-expanded={optionsOpen}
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
  onconfirm={remove}
  oncancel={() => (confirmingDelete = false)}
/>
