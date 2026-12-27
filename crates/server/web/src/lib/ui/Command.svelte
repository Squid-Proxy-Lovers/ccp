<script lang="ts">
  // A terminal line for a public command (never a secret), with a copy button.
  import {onDestroy} from 'svelte';
  import {Copy, Check} from '@lucide/svelte';
  let {command, label = 'Copy command'}: {command: string; label?: string} = $props();
  let copied = $state(false);
  let manual = $state(false);
  let timer = 0;
  onDestroy(() => clearTimeout(timer));

  async function copy() {
    clearTimeout(timer);
    manual = false;
    try {
      await navigator.clipboard.writeText(command);
      copied = true;
      timer = window.setTimeout(() => { copied = false; }, 1600);
    } catch {
      copied = false;
      manual = true;
    }
  }
</script>
<div class="flex min-w-0 items-center gap-3 rounded-lg bg-neutral-950 py-1.5 pr-1.5 pl-4 text-neutral-100 ring-1 ring-white/10 dark:bg-white/[0.06]">
  <span class="font-mono text-sm text-neutral-400 select-none" aria-hidden="true">$</span>
  <code class="min-w-0 flex-1 text-sm select-all">{command}</code>
  <button type="button" aria-label={label} onclick={() => void copy()}
    class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-md border border-white/15 px-2.5 text-xs font-medium outline-none hover:bg-white/10 focus-visible:ring-2 focus-visible:ring-white/60 [&_svg]:size-3.5">
    {#if copied}<Check aria-hidden="true" /> Copied{:else}<Copy aria-hidden="true" /> Copy{/if}
  </button>
</div>
<p role="status" class={manual ? 'text-sm text-muted-foreground' : 'sr-only'}>
  {#if manual}Clipboard unavailable. Select the command to copy it manually.{:else if copied}Command copied.{/if}
</p>
