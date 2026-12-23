<script lang="ts">
  import Skeleton from '../../lib/ui/Skeleton.svelte';
</script>
<div role="status" aria-busy="true" class="space-y-6 rounded-2xl bg-muted/60 p-6 dark:bg-card">
  <span class="sr-only">Loading workspace activity</span>
  <Skeleton class="h-4 w-24" />
  <Skeleton class="h-8 w-40" />
  <Skeleton class="h-52 w-full opacity-60" />
  <div class="grid grid-cols-3 gap-2">
    {#each [0, 1, 2] as i (i)}
      <div class="space-y-2"><Skeleton class="h-3 w-16" /><Skeleton class="h-4 w-10" /></div>
    {/each}
  </div>
</div>
