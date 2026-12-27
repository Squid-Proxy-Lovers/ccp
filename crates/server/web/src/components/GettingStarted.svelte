<script lang="ts">
  import {ChevronDown} from '@lucide/svelte';
  import Markdown from '../views/guidance/Markdown.svelte';
  import join from '../../../../../getting-started/join.md?raw';
  import server from '../../../../../getting-started/server.md?raw';
  import use from '../../../../../getting-started/use.md?raw';

  let {topic}: {topic: 'server' | 'join'} = $props();
  const guides = {
    server: [['Server setup guide', server]],
    join: [['How to join', join], ['After enrollment', use]],
  } as const;
  // Only reference links leave the panel. Markdown opens them without a referrer.
  const root = 'https://github.com/Squid-Proxy-Lovers/ccp/blob/HEAD/';
</script>

<div class="mt-4 min-w-0">
  {#each guides[topic] as [label, source] (label)}
    <details class="group">
      <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        {label} <ChevronDown aria-hidden="true" class="size-3.5 group-open:rotate-180" />
      </summary>
      <div class="py-3">
        <Markdown text={source.replaceAll('](../', '](' + root)} />
      </div>
    </details>
  {/each}
</div>
