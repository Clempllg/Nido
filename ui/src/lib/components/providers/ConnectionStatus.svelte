<script lang="ts">
  import type { ConnectionStatus } from '#lib/api';
  import { t } from '#lib/i18n/t';
  import { cn } from '#lib/utils/cn';
  import { dotStatus, statusKey } from '#lib/utils/providers';
  import { StatusDot } from '../ui';

  interface Props {
    status: ConnectionStatus;
    class?: string;
  }

  let { status, class: className }: Props = $props();
</script>

<!-- The dot is decorative; the text says the same thing. -->
<span class={cn('inline-flex items-center gap-1.5 text-xs text-fg-secondary', className)}>
  <StatusDot status={dotStatus(status)} />
  {t(statusKey(status))}
</span>
