<script lang="ts">
  import { Select } from 'bits-ui';
  import { Check, ChevronsUpDown } from '@lucide/svelte';
  import { scaleFade } from '#lib/motion';
  import { cn } from '#lib/utils/cn';

  interface Option {
    value: string;
    label: string;
    disabled?: boolean;
  }

  interface Props {
    value?: string;
    options: Option[];
    label: string;
    disabled?: boolean;
    onValueChange?: (value: string) => void;
    class?: string;
  }

  let {
    value = $bindable(''),
    options,
    label,
    disabled,
    onValueChange,
    class: className
  }: Props = $props();

  const selected = $derived(options.find((o) => o.value === value));
</script>

<Select.Root type="single" bind:value items={options} {disabled} {onValueChange}>
  <Select.Trigger
    aria-label={label}
    class={cn(
      'inline-flex h-(--control-h) min-w-40 items-center justify-between gap-2 rounded-md border border-border bg-surface px-3 text-sm text-fg',
      'transition-colors duration-(--dur-fast) ease-standard hover:bg-elevated disabled:opacity-50',
      className
    )}
  >
    <span class="truncate">{selected?.label ?? ''}</span>
    <ChevronsUpDown class="size-3.5 shrink-0 text-fg-secondary" aria-hidden="true" />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content sideOffset={6} forceMount>
      {#snippet child({ wrapperProps, props, open })}
        {#if open}
          <div {...wrapperProps} class="z-50">
            <div
              {...props}
              transition:scaleFade={{ start: 0.96, duration: 150, origin: 'top' }}
              class="min-w-(--bits-select-anchor-width) rounded-md border border-border bg-elevated p-1 shadow-md"
            >
              <Select.Viewport>
                {#each options as option (option.value)}
                  <Select.Item
                    value={option.value}
                    label={option.label}
                    disabled={option.disabled}
                    class="flex h-(--control-h) items-center justify-between gap-3 rounded-sm px-2 text-sm text-fg data-highlighted:bg-accent-subtle data-disabled:opacity-50"
                  >
                    {#snippet children({ selected: isSelected })}
                      <span>{option.label}</span>
                      {#if isSelected}<Check
                          class="size-3.5 text-accent-text"
                          aria-hidden="true"
                        />{/if}
                    {/snippet}
                  </Select.Item>
                {/each}
              </Select.Viewport>
            </div>
          </div>
        {/if}
      {/snippet}
    </Select.Content>
  </Select.Portal>
</Select.Root>
