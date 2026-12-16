<script lang="ts">
  // Read-only: the mode comes from the server host's environment.
  import Badge from '../../lib/ui/Badge.svelte';
  import Card from '../../lib/ui/Card.svelte';
  import CardContent from '../../lib/ui/CardContent.svelte';
  import CardHeader from '../../lib/ui/CardHeader.svelte';
  import {MODE_DETAILS, UPDATE_MODES} from '../../lib/serverUpdates.js';
  import type {ServerUpdates} from '../../lib/types';

  let {mode}: {mode: ServerUpdates['mode']} = $props();
</script>

<Card>
  <CardHeader title="Update mode" description="Set on the server host. Restart the server after changing it." />
  <CardContent class="space-y-4">
    <ul class="grid gap-2">
      {#each UPDATE_MODES as option (option)}
        <li class={['rounded-lg border px-3.5 py-2.5', option === mode && 'border-primary/40 bg-primary/[0.04]']}>
          <div class="flex items-center justify-between gap-3">
            <code class="font-mono text-[13px] font-medium">{option}</code>
            {#if option === mode}<Badge tone="info">Current</Badge>{/if}
          </div>
          <p class="mt-0.5 text-[13px] text-muted-foreground">{MODE_DETAILS[option].detail}</p>
        </li>
      {/each}
    </ul>
    <p class="text-[13px] text-muted-foreground">Set <code class="font-mono">CCP_SERVER_UPDATES</code> in the server's environment. Unset means <code class="font-mono">disabled</code>.</p>
  </CardContent>
</Card>
