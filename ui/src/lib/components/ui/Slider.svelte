<script lang="ts">
  import { Slider } from 'bits-ui';
  import { cn } from '#lib/utils/cn';

  interface Props {
    value?: number;
    min?: number;
    max?: number;
    step?: number;
    label: string;
    disabled?: boolean;
    onValueCommit?: (value: number) => void;
    class?: string;
  }

  let {
    value = $bindable(0),
    min = 0,
    max = 100,
    step = 1,
    label,
    disabled,
    onValueCommit,
    class: className
  }: Props = $props();
</script>

<Slider.Root
  type="single"
  bind:value
  {min}
  {max}
  {step}
  {disabled}
  {onValueCommit}
  class={cn('relative flex h-5 w-full touch-none items-center select-none', className)}
>
  <span class="relative h-1 w-full grow overflow-hidden rounded-full bg-border-strong">
    <Slider.Range class="absolute h-full bg-accent" />
  </span>
  <Slider.Thumb
    index={0}
    aria-label={label}
    class="block size-4 rounded-full border border-border-strong bg-bg shadow-sm transition-transform duration-(--dur-fast) ease-standard hover:scale-110 disabled:opacity-50"
  />
</Slider.Root>
