<script lang="ts">
  import {ArrowUpRight} from '@lucide/svelte';

  let {topic}: {topic: 'server' | 'join'} = $props();
</script>

<a href={'/admin/guides/' + topic} target="_blank" rel="noopener noreferrer"
  class="inline-flex min-h-11 shrink-0 items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
  <span class="sm:hidden">Help</span>
  <span class="hidden sm:inline">{topic === 'server' ? 'Setup guide' : 'Join guide'}</span>
  <ArrowUpRight class="size-3.5" aria-hidden="true" />
  <span class="sr-only"> (opens in a new tab)</span>
</a>
