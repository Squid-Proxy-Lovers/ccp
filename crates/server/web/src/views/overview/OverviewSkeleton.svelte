<script lang="ts">
  import Skeleton from '../../lib/ui/Skeleton.svelte';
</script>
<div role="status" aria-busy="true" class="col-span-full space-y-6 rounded-2xl bg-muted/60 p-4 dark:bg-foreground/[0.065] @min-[44rem]:-mx-5 @min-[44rem]:p-5">
  <span class="sr-only">Loading workspace activity</span>
  <div class="space-y-2"><Skeleton class="h-7 w-40" /><Skeleton class="h-4 w-48" /></div>
  <Skeleton class="h-52 w-full opacity-60" />
  <div class="grid gap-3 @min-[54rem]:grid-cols-3">
    {#each [0, 1, 2] as i (i)}
      <Skeleton class="h-4 w-28" />
    {/each}
  </div>
</div>
