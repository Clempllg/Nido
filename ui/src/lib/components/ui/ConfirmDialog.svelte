<script lang="ts">
  import { t } from '#lib/i18n/t';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';

  interface Props {
    open: boolean;
    title: string;
    description: string;
    confirmLabel: string;
    busy?: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  }

  let {
    open,
    title,
    description,
    confirmLabel,
    busy = false,
    onconfirm,
    oncancel
  }: Props = $props();
</script>

<Dialog {open} onOpenChange={(value) => !value && oncancel()} {title} class="w-[26rem]">
  <div class="flex flex-col gap-5 px-6 pt-2 pb-5">
    <p class="text-sm text-fg-secondary">{description}</p>
    <div class="flex justify-end gap-2">
      <Button onclick={oncancel}>{t('common.cancel')}</Button>
      <Button variant="primary" disabled={busy} onclick={onconfirm}>{confirmLabel}</Button>
    </div>
  </div>
</Dialog>
