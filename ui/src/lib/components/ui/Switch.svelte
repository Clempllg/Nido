<script lang="ts">
  import { Switch } from 'bits-ui';
  import { cn } from '#lib/utils/cn';

  interface Props {
    checked?: boolean;
    label: string;
    disabled?: boolean;
    onCheckedChange?: (checked: boolean) => void;
    class?: string;
  }

  let {
    checked = $bindable(false),
    label,
    disabled,
    onCheckedChange,
    class: className
  }: Props = $props();
</script>

<Switch.Root
  bind:checked
  {disabled}
  {onCheckedChange}
  aria-label={label}
  class={cn(
    'inline-flex h-5 w-9 shrink-0 items-center rounded-full border border-transparent p-0.5',
    'transition-colors duration-(--dur-fast) ease-standard',
    'bg-border-strong data-[state=checked]:bg-accent disabled:opacity-50',
    className
  )}
>
  <Switch.Thumb
    class="pointer-events-none block size-4 rounded-full bg-bg shadow-sm transition-transform duration-(--dur-fast) ease-standard data-[state=checked]:translate-x-4"
  />
</Switch.Root>
