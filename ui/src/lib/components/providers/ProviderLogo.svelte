<script lang="ts">
  import { providerLogos, type LogoKind } from '#lib/assets/providers';
  import { cn } from '#lib/utils/cn';

  interface Props {
    /** `nido` for the built-in runtime, otherwise the provider kind. */
    kind: LogoKind;
    class?: string;
  }

  let { kind, class: className }: Props = $props();

  const logo = $derived(providerLogos[kind]);
</script>

<!-- Decorative: the provider's name always sits next to it. -->
{#if logo.tint}
  <span
    aria-hidden="true"
    data-logo={kind}
    class={cn('inline-block size-4 shrink-0 bg-current', className)}
    style:mask-image={`url("${logo.src}")`}
    style:-webkit-mask-image={`url("${logo.src}")`}
    style:mask-size="contain"
    style:mask-position="center"
    style:mask-repeat="no-repeat"
  ></span>
{:else}
  <img
    src={logo.src}
    alt=""
    aria-hidden="true"
    data-logo={kind}
    class={cn('inline-block size-4 shrink-0 object-contain', className)}
  />
{/if}
