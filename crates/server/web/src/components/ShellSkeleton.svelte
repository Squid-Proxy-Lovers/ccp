<script lang="ts">
  // Shown while a session activates (sign-in, boot with a live cookie), instead of
  // briefly rendering the shell without a workspace.
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import PageSkeleton from './PageSkeleton.svelte';
  import Logo from './Logo.svelte';
  let {compact = false}: {compact?: boolean} = $props();
</script>
<div class="flex min-h-svh bg-background" role="status" aria-busy="true">
  <span class="sr-only">Opening your workspace</span>
  <Delayed>
    <aside class={['hidden shrink-0 flex-col bg-sidebar dark:bg-card lg:flex', compact ? 'w-[4.5rem]' : 'w-60']} aria-hidden="true">
      <div class="flex h-16 items-center gap-2 px-5">
        <Logo bare class="size-8 shrink-0" motion="loading" />
        {#if !compact}<span class="text-xl font-semibold tracking-tight">CCP</span>{/if}
      </div>
      <div class={['space-y-7 px-7', compact ? 'pt-8' : 'pt-14']}>
        {#each ['w-20', 'w-16', 'w-20', 'w-24', 'w-28', 'w-16'] as width, index (index)}
          <div class="flex items-center gap-3">
            <Skeleton class="size-4" />
            {#if !compact}<Skeleton class={['h-3.5', width]} />{/if}
          </div>
        {/each}
      </div>
    </aside>
    <div class="flex min-w-0 flex-1 flex-col">
      <div class="mx-auto flex h-16 w-full max-w-[1400px] items-center justify-between px-4 md:px-6 lg:px-8" aria-hidden="true">
        <div class="flex items-center gap-3"><Skeleton class="size-6" /><Skeleton class="h-3.5 w-24" /></div>
        <div class="flex gap-2"><Skeleton class="size-8" /><Skeleton class="size-8" /></div>
      </div>
      <div class="mx-auto w-full max-w-[1400px] p-4 md:p-6 lg:p-8"><PageSkeleton /></div>
    </div>
  </Delayed>
</div>
