<script lang="ts">
  // The primary action on the signed-out stage: a filled circle in the corner of the
  // task card. Like Button, a busy round button keeps focus (aria-disabled, not disabled).
  import type {Snippet} from 'svelte';
  import type {HTMLButtonAttributes} from 'svelte/elements';
  import {ArrowRight, LoaderCircle} from '@lucide/svelte';

  interface Props extends HTMLButtonAttributes { busy?: boolean; children: Snippet; }
  let {busy = false, type = 'button', disabled, onclick, children, ...rest}: Props = $props();
  const inert = $derived(Boolean(disabled) || busy);
  function click(event: MouseEvent & {currentTarget: EventTarget & HTMLButtonElement}) {
    if (inert) { event.preventDefault(); return; }
    onclick?.(event);
  }
</script>

<button {type} aria-disabled={inert || undefined} aria-busy={busy || undefined} onclick={click} {...rest}
  class="group flex size-24 shrink-0 cursor-pointer flex-col items-center justify-center gap-1.5 rounded-full bg-primary text-[11px] font-semibold tracking-[0.14em] text-primary-foreground uppercase transition-colors outline-none select-none hover:bg-primary/90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background aria-disabled:cursor-not-allowed aria-disabled:opacity-60 [&_svg]:size-4">
  {@render children()}
  {#if busy}<LoaderCircle class="animate-spin" aria-hidden="true" />{:else}<ArrowRight class="transition-transform duration-200 group-hover:translate-x-0.5" aria-hidden="true" />{/if}
</button>
