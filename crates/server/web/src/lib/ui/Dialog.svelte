<script lang="ts">
  // Native modal <dialog>: focus trap, Escape and inert background come from the platform.
  import type {Snippet} from 'svelte';
  import {X} from '@lucide/svelte';
  let {open = $bindable(false), title, description, illustration, navigation, children, footer, onclose, size = 'md'}: {
    open?: boolean; title: string; description?: string; illustration?: Snippet; navigation?: Snippet; children?: Snippet; footer?: Snippet;
    onclose?: () => void; size?: 'sm' | 'md' | 'lg';
  } = $props();
  const id = $props.id();
  const widths = {sm: 'max-w-sm', md: 'max-w-lg', lg: 'max-w-2xl'};
  let dialog: HTMLDialogElement;
  $effect(() => {
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });
  function closed() { open = false; onclose?.(); }
</script>
<dialog bind:this={dialog} onclose={closed} aria-labelledby={id + '-title'} aria-describedby={description ? id + '-description' : undefined}
  class={['m-auto w-[calc(100%-2rem)] rounded-xl border bg-background p-0 text-foreground backdrop:bg-black/50',
    navigation ? 'max-w-xl' : widths[size], !navigation && 'shadow-lg']}>
  {#if open}
    <div class={['grid grid-cols-1 gap-4 [overflow-wrap:anywhere]', navigation
      ? 'max-h-[calc(100dvh-2rem)] grid-rows-[auto_auto_minmax(0,1fr)_auto] px-4 py-5 sm:p-6 [@media(max-height:28rem)]:max-h-none'
      : 'p-6']}>
      <div class={illustration ? 'space-y-2 text-center' : 'space-y-1.5 pr-8'}>
        {@render illustration?.()}
        <h2 id={id + '-title'} class={['leading-tight text-balance font-semibold tracking-tight', illustration ? 'text-xl' : 'text-lg']}>{title}</h2>
        {#if description}
          <p id={id + '-description'} class={['text-sm text-muted-foreground', illustration && 'leading-relaxed text-balance']}>{description}</p>
        {/if}
      </div>
      {#if navigation}
        {@render navigation()}
        <div class="-mx-4 min-h-0 overflow-y-auto overscroll-contain px-4 py-1 sm:-mx-6 sm:px-6">
          {@render children?.()}
        </div>
        {@render footer?.()}
      {:else}
        {@render children?.()}
        {#if footer}<div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">{@render footer()}</div>{/if}
      {/if}
    </div>
    <button type="button" aria-label="Close" onclick={() => (open = false)}
      class="absolute top-4 right-4 cursor-pointer rounded-sm p-1 text-muted-foreground opacity-70 transition-opacity hover:opacity-100 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"><X class="size-4" /></button>
  {/if}
</dialog>
