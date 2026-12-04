<script lang="ts">
  // Frame for the signed-out screens. On wide screens the left half is a stage: the squid
  // trailing ink across it, and the name unfolding from its initials above. The task sits
  // in a flat card on the right; the appearance menu stays in its corner. Narrowing the
  // window slides the stage closed (its column eases to zero) and the card header takes
  // over the mark and name. The artwork fades in once, at load; the name unfolds again
  // wherever it reappears after the window crosses the breakpoint.
  import {onMount, type Snippet} from 'svelte';
  import Logo from './Logo.svelte';
  import Appearance from './Appearance.svelte';
  import StageShader from './StageShader.svelte';

  let {children, busy = false, closed = false, card = $bindable(null)}: {
    children: Snippet; busy?: boolean; closed?: boolean; card?: HTMLDivElement | null;
  } = $props();
  const NAME = [{initial: 'C', rest: 'ephalopod '}, {initial: 'C', rest: 'oordination '}, {initial: 'P', rest: 'rotocol'}];
  const query = matchMedia('(min-width: 64rem)');
  let wide = $state(query.matches);
  onMount(() => {
    const change = (event: MediaQueryListEvent) => { wide = event.matches; };
    query.addEventListener('change', change);
    return () => query.removeEventListener('change', change);
  });
</script>

{#snippet name()}
  {#each NAME as {initial, rest} (rest)}<span class="font-semibold">{initial}</span><span class="unfold text-muted-foreground"><span>{rest}</span></span>{/each}
{/snippet}

<div class="stage-grid grid min-h-svh bg-background" aria-busy={busy}>
  <section class="relative isolate min-w-0 overflow-hidden">
    {#if closed}
      <div class="pointer-events-none absolute inset-0 -z-10 flex items-center justify-center"><Logo bare closed class="rise rise-2 size-44 text-foreground" /></div>
    {:else}
      <StageShader class="rise rise-2 pointer-events-none absolute inset-0 -z-10" />
    {/if}
    <!-- Remounted on each crossing so the name unfolds again as the stage slides open. -->
    {#key wide}<p class="rise absolute top-8 left-8 text-lg leading-none tracking-tight whitespace-nowrap">{@render name()}</p>{/key}
  </section>

  <div class="flex min-w-0 p-3 sm:p-4 lg:pl-0">
    <div bind:this={card} class="rise relative flex w-full flex-col rounded-2xl border bg-muted/50 p-6 sm:p-10 dark:bg-card">
      <!-- Level with the logo row on narrow screens; tight in the corner beside the stage. -->
      <div class="absolute top-[22px] right-6 sm:top-[38px] sm:right-10 lg:top-3 lg:right-3"><Appearance /></div>
      <header class="flex items-center gap-2 pr-10 lg:hidden">
        <Logo bare {closed} class="size-7 shrink-0 text-foreground" />
        <p class="min-w-0 truncate text-sm leading-none tracking-tight sm:text-base">{@render name()}</p>
      </header>
      {@render children()}
    </div>
  </div>
</div>
