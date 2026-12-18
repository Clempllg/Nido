<script lang="ts">
  import { ui } from '#lib/stores/ui.svelte';
  import { t } from '#lib/i18n/t';
  import Toast from './Toast.svelte';
</script>

<div
  role="region"
  aria-label={t('ui.notifications')}
  class="pointer-events-none fixed right-4 bottom-4 z-[60] flex flex-col items-end gap-2"
>
  {#each ui.toasts as toast (toast.id)}
    <Toast message={toast.message} kind={toast.kind} ondismiss={() => ui.dismissToast(toast.id)} />
  {/each}
</div>
