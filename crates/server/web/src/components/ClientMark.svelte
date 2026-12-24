<script lang="ts">
  import {UserRound} from '@lucide/svelte';

  let {id}: {id: string | null} = $props();
  // A mirrored pixel mark keeps each client recognizable in both lists.
  const pattern = $derived.by(() => {
    let hash = 2166136261;
    for (const char of id ?? '') hash = Math.imul(hash ^ char.charCodeAt(0), 16777619);
    const cells: string[] = [];
    for (let row = 0; row < 5; row++) {
      for (let col = 0; col < 5; col++) {
        const bit = row * 3 + Math.min(col, 4 - col);
        if (hash & (1 << bit)) cells.push(`M${col*4} ${row*4}h3v3h-3z`);
      }
    }
    return cells.join('');
  });
</script>
<span aria-hidden="true" class="grid size-8 shrink-0 place-items-center rounded-lg bg-primary/[0.08] text-primary-ink">
  {#if id}
    <svg viewBox="0 0 19 19" class="size-[17px] fill-current"><path d={pattern} /></svg>
  {:else}
    <UserRound class="size-4" />
  {/if}
</span>
