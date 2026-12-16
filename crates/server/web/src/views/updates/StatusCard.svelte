<script lang="ts">
  // Running and latest versions with the two explicit actions. Each button is
  // shown or enabled only when the server would accept that action.
  import {Download, RefreshCw} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Card from '../../lib/ui/Card.svelte';
  import CardContent from '../../lib/ui/CardContent.svelte';
  import CardHeader from '../../lib/ui/CardHeader.svelte';
  import Command from '../../lib/ui/Command.svelte';
  import {app} from '../../lib/app.svelte';
  import {MODE_DETAILS, canCheck, canInstall, installBlocked, updateBusy, updateSummary} from '../../lib/serverUpdates.js';
  import type {ServerUpdates} from '../../lib/types';

  let {status, unconfirmed, oncheck, oninstall}: {
    status: ServerUpdates; unconfirmed: string; oncheck: () => void; oninstall: () => void;
  } = $props();

  const summary = $derived(updateSummary(status));
  const blocked = $derived(installBlocked(status));
  const busy = $derived(updateBusy(status));
</script>

<Card id="update-status" tabindex="-1" aria-label="Server update status" class="outline-none focus-visible:ring-2 focus-visible:ring-ring">
  <CardHeader title="CCP server" description="Checks prefer stable patches in the running release series.">
    {#snippet action()}<Badge tone={summary.tone}>{summary.label}</Badge>{/snippet}
  </CardHeader>
  <CardContent class="space-y-5">
    <dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-[9rem_1fr]">
      <dt class="text-muted-foreground">Running</dt>
      <dd><code class="font-mono text-[13px]">{status.current}</code></dd>
      <dt class="text-muted-foreground">Selected release</dt>
      <dd>{#if status.latest}<code class="font-mono text-[13px]">{status.latest}</code>{:else}<span class="text-muted-foreground">{status.state === 'restart_required' ? 'Unknown' : 'Not checked'}</span>{/if}</dd>
      <dt class="text-muted-foreground">Mode</dt>
      <dd>{MODE_DETAILS[status.mode].label}</dd>
    </dl>

    <p class="text-sm" role="status" aria-live="polite">{summary.text}{#if busy} <span class="text-muted-foreground">Status refreshes automatically.</span>{/if}</p>

    {#if status.error}
      <Alert tone={status.state === 'failed' ? 'destructive' : 'warning'} title="Server report">
        <p class="font-mono text-xs break-words whitespace-pre-wrap">{status.error}</p>
      </Alert>
    {/if}
    {#if unconfirmed}
      <Alert tone="warning" title="Request not confirmed" live><p>{unconfirmed}</p></Alert>
    {/if}

    <div class="flex flex-wrap items-center gap-2">
      {#if canInstall(status)}
        <Button busy={app.working('updates-install')} disabled={app.busy && !app.working('updates-install')} onclick={oninstall}>
          <Download /> Install {status.latest}
        </Button>
      {/if}
      <Button variant={canInstall(status) ? 'outline' : 'default'} busy={app.working('updates-check') || status.state === 'checking'}
        disabled={!canCheck(status) || (app.busy && !app.working('updates-check'))} onclick={oncheck}>
        <RefreshCw /> Check for updates
      </Button>
    </div>

    {#if blocked === 'disabled'}
      <div class="space-y-2 border-t pt-4">
        <p class="text-[13px] text-muted-foreground">Installs are off here. Update on the host, or pull the new image and recreate the container with the same data volume.</p>
        <Command command="ccp-server update" label="Copy server update command" />
      </div>
    {/if}
  </CardContent>
</Card>
