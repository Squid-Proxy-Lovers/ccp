<script lang="ts">
  import type {Snippet} from 'svelte';
  import {ChevronDown} from '@lucide/svelte';

  let {note, action, label, children}: {
    note: string; action: Snippet; label: string; children: Snippet;
  } = $props();
</script>

<p id="key-hint" role="status" class="mt-2 text-center text-[15px] leading-6 text-balance text-muted-foreground">{note}</p>
{@render action()}
<details class="group mt-3 text-sm">
  <summary class="mx-auto flex min-h-11 w-fit cursor-pointer list-none items-center gap-1.5 rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
    {label} <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
  </summary>
  <div class="mt-2 grid min-w-0 grid-cols-1 gap-2">
    {@render children()}
  </div>
</details>
