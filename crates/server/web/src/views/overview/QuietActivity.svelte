<script lang="ts">
  import {ArrowRight, CalendarRange} from '@lucide/svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import {dayLabel, lastActiveDay, total, whole, type ActivityDay} from './types';

  let {days, previous, onextend, oncontext}: {
    days: ActivityDay[]; previous: ActivityDay[] | null;
    onextend: () => void; oncontext: () => void;
  } = $props();
  const last = $derived(lastActiveDay(previous));
  const end = $derived(days.at(-1));
</script>

<div class="flex flex-1 flex-col items-center justify-center pb-6 text-center">
  <PixelArt scene class="w-full max-w-sm text-primary-ink" />
  <h2 class="text-lg font-semibold tracking-tight">No writes in {days.length} days</h2>
  <p class="mt-1 text-sm text-muted-foreground">
    {#if last}
      Last active {dayLabel(last.day)} with {whole.format(total(last))} {total(last) === 1 ? 'write' : 'writes'}
    {:else if days[0] && end}
      {dayLabel(days[0].day)} – {dayLabel(end.day)} UTC
    {/if}
  </p>
  {#if days.length < 90}
    <Button class="mt-5" variant="outline" onclick={onextend}><CalendarRange aria-hidden="true" /> View {days.length === 7 ? 30 : 90} days</Button>
  {:else}
    <Button class="mt-5" variant="outline" onclick={oncontext}>Open Context <ArrowRight aria-hidden="true" /></Button>
  {/if}
</div>
