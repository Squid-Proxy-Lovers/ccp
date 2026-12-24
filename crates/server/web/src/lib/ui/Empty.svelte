<script lang="ts">
  import type {Snippet} from 'svelte';
  import PixelArt, {type PixelIcon} from '../../components/PixelArt.svelte';
  let {art, title, description, children}: {
    art: PixelIcon; title: string; description?: string; children?: Snippet;
  } = $props();
</script>
<div class="flex min-w-0 flex-col items-center justify-center gap-2 px-3 py-7 text-center">
  <PixelArt icon={art} scene class="w-full max-w-[17rem] text-primary-ink" />
  <div class="space-y-1">
    <p class="text-sm font-medium text-balance">{title}</p>
    {#if description}<p class="mx-auto max-w-sm text-sm text-balance text-muted-foreground">{description}</p>{/if}
  </div>
  {#if children}<div class="mt-2 flex max-w-full flex-wrap justify-center gap-2">{@render children()}</div>{/if}
</div>
