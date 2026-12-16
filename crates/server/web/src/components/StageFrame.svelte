<script lang="ts">
  // Frame for the signed-out screens. On wide screens the left half is a stage: the squid
  // trailing ink across it, and the name unfolding from its initials above. The task sits
  // in a flat card on the right; the appearance menu stays in its corner. Narrowing the
  // window slides the stage closed (its column eases to zero) and the card header takes
  // over the mark and name. The artwork fades in once, at load; the name unfolds again
  // wherever it reappears after the window crosses the breakpoint.
  import {onMount, type Snippet} from 'svelte';
  import Logo from './Logo.svelte';
  import Wordmark from './Wordmark.svelte';
  import Appearance from './Appearance.svelte';
  import StageShader from './StageShader.svelte';

  let {children, busy = false}: {
    children: Snippet; busy?: boolean;
  } = $props();
  const query = matchMedia('(min-width: 64rem)');
  let wide = $state(query.matches);
  onMount(() => {
    const change = (event: MediaQueryListEvent) => { wide = event.matches; };
    query.addEventListener('change', change);
    return () => query.removeEventListener('change', change);
  });
</script>

<div class="stage-grid grid min-h-svh bg-background" aria-busy={busy}>
  <section aria-hidden={!wide} class="relative isolate min-w-0 overflow-hidden">
    <StageShader class="rise rise-2 pointer-events-none absolute inset-0 -z-10" />
    <!-- Remounted on each crossing so the name unfolds again as the stage slides open. -->
    {#key wide}<p class="rise absolute top-8 left-8 text-lg leading-none tracking-tight whitespace-nowrap"><Wordmark /></p>{/key}
  </section>

  <div class="flex min-w-0 p-3 sm:p-4 lg:pl-0">
    <div class="rise relative flex w-full min-w-0 flex-col rounded-2xl border bg-muted/50 p-5 sm:p-10 dark:bg-card">
      <header class="flex items-center gap-2 lg:absolute lg:top-3 lg:right-3">
        <Logo bare class="size-7 shrink-0 text-foreground lg:hidden" />
        <p class="min-w-0 flex-1 text-sm leading-tight tracking-tight sm:text-base lg:hidden"><Wordmark /></p>
        <Appearance />
      </header>
      {@render children()}
    </div>
  </div>
</div>
