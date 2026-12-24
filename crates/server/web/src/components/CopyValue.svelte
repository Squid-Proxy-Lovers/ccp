<script lang="ts">
  import {Check, Copy} from '@lucide/svelte';
  import {onDestroy} from 'svelte';
  import Button from '../lib/ui/Button.svelte';

  let {label, value}: {label: string; value: string} = $props();
  let copied = $state('');
  let manual = $state(false);
  let timer = 0;
  onDestroy(() => clearTimeout(timer));

  async function copy() {
    const original = value;
    try {
      await navigator.clipboard.writeText(original);
      manual = false;
      copied = original;
      clearTimeout(timer);
      timer = window.setTimeout(() => { copied = ''; }, 1800);
    } catch {
      manual = true;
    }
  }
</script>
<div class="min-w-0">
  <div class="flex min-w-0 items-center gap-2">
    <code class="min-w-0 font-mono text-xs leading-5 break-all select-all">{value}</code>
    <Button variant="ghost" size="icon-sm" class="shrink-0" aria-label={'Copy ' + label} title={'Copy ' + label} onclick={copy}>
      {#if copied === value}<Check class="text-success-text" aria-hidden="true" />{:else}<Copy aria-hidden="true" />{/if}
    </Button>
  </div>
  <span role="status" class={manual ? 'text-xs text-warning-text' : 'sr-only'}>
    {manual ? 'Select the value to copy it manually.' : copied === value ? label + ' copied.' : ''}
  </span>
</div>
