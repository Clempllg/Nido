<script lang="ts">
  import { RadioGroup } from 'bits-ui';
  import { cn } from '#lib/utils/cn';

  interface Option {
    value: string;
    label: string;
  }

  interface Props {
    value?: string;
    options: Option[];
    label: string;
    onValueChange?: (value: string) => void;
    class?: string;
  }

  let { value = $bindable(''), options, label, onValueChange, class: className }: Props = $props();

  const index = $derived(
    Math.max(
      0,
      options.findIndex((o) => o.value === value)
    )
  );
</script>

<RadioGroup.Root
  bind:value
  {onValueChange}
  aria-label={label}
  orientation="horizontal"
  class={cn('relative isolate inline-grid rounded-md bg-surface p-0.5', className)}
  style="grid-template-columns: repeat({options.length}, minmax(0, 1fr))"
>
  <span
    aria-hidden="true"
    class="absolute inset-y-0.5 left-0.5 rounded-sm bg-elevated shadow-sm transition-transform duration-(--dur-base) ease-emphasized"
    style="width: calc((100% - 0.25rem) / {options.length}); transform: translateX({index * 100}%)"
  ></span>
  {#each options as option (option.value)}
    <RadioGroup.Item
      value={option.value}
      class={cn(
        'relative z-10 inline-flex h-(--control-h-sm) min-w-12 items-center justify-center rounded-sm px-3 text-sm',
        'transition-colors duration-(--dur-fast) ease-standard',
        value === option.value ? 'font-medium text-fg' : 'text-fg-secondary hover:text-fg'
      )}
    >
      {option.label}
    </RadioGroup.Item>
  {/each}
</RadioGroup.Root>
