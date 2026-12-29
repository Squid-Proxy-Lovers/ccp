<script lang="ts">
  import {Check, ChevronDown, CircleAlert} from '@lucide/svelte';
  import PixelArt from '../components/PixelArt.svelte';
  import Button from '../lib/ui/Button.svelte';
  import type {Summary} from './manager';

  let {result, next, waiting}: {result: Summary; next?: () => void; waiting: boolean} = $props();
  const icon = $derived(result.invitations ? 'letter' : result.access ? 'peaks' : 'book');
</script>

{#snippet title()}
  <PixelArt {icon} class="w-5 shrink-0 text-primary-ink" />
  <span class="min-w-0 flex-1 text-[15px] font-semibold tracking-tight">{result.title}</span>
  {#if result.invitations}
    <span class="text-[13px] text-muted-foreground">{result.details}</span>
  {/if}
  <Check class="size-4 shrink-0 text-success-text" aria-hidden="true" />
  <span class="sr-only">Completed</span>
{/snippet}

<section class="overflow-hidden rounded-2xl bg-muted/65 text-sm tabular-nums" aria-label={result.title}>
  {#if result.invitations?.length === 0 && !next}
    <div class="flex min-h-14 items-center gap-2.5 px-4 py-3">{@render title()}</div>
  {:else}
    <details open class="group">
      <summary class="flex min-h-14 cursor-pointer list-none items-center gap-2.5 rounded-xl px-4 py-3 hover:bg-foreground/[0.035] focus-visible:outline-ring focus-visible:-outline-offset-2 [&::-webkit-details-marker]:hidden">
        {@render title()}
        <ChevronDown class="size-4 shrink-0 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
      </summary>
      <div class="grid gap-4 px-4 pt-1 pb-4">
        {#if result.counts}
          <dl class="grid auto-cols-fr grid-flow-col gap-3">
            {#each result.counts as metric}
              <div class="flex min-w-0 flex-col-reverse gap-0.5">
                <dt class="text-[13px] text-muted-foreground">{metric.label}</dt>
                <dd class="text-2xl leading-7 font-medium tracking-tight">{metric.value.toLocaleString()}</dd>
              </div>
            {/each}
          </dl>
        {/if}
        {#if result.access}
          <dl class="grid gap-1.5 text-[13px]">
            <div class="flex justify-between gap-2"><dt class="text-muted-foreground">Active clients</dt><dd class="font-medium">{result.access.active}</dd></div>
            <div class="flex justify-between gap-2"><dt class="text-muted-foreground">Pending invitations</dt><dd class="font-medium">{result.access.pending}</dd></div>
          </dl>
        {/if}
        {#if result.warning}
          <p class="flex items-start gap-2 rounded-lg bg-warning/10 px-2.5 py-2 text-[13px] leading-5 text-warning-text">
            <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />{result.warning}
          </p>
        {/if}
        {#if result.invitations?.length}
          <ul class="grid gap-3">
            {#each result.invitations as invitation}
              <li class="flex items-center justify-between gap-2">
                <span class="grid gap-0.5">
                  <span class="font-medium">{invitation.kind}</span>
                  <code class="text-xs text-muted-foreground">…{invitation.suffix}</code>
                </span>
                <span class="rounded-md bg-foreground/[0.06] px-2 py-1 text-xs">{invitation.access}</span>
              </li>
            {/each}
          </ul>
        {/if}
        {#if next}
          <Button size="sm" variant="outline" disabled={waiting} onclick={next} class="max-xl:min-h-11">Next page</Button>
        {/if}
      </div>
    </details>
  {/if}
</section>
