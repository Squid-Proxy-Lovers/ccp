<script lang="ts">
  import {ArrowRight, ArrowUpRight, Download, RefreshCw} from '@lucide/svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Command from '../../lib/ui/Command.svelte';
  import {app} from '../../lib/app.svelte';
  import {canCheck, canInstall, installBlocked, updateBusy, updateSummary} from '../../lib/serverUpdates.js';
  import type {ServerUpdates} from '../../lib/types';

  let {status, stale, oncheck, oninstall}: {
    status: ServerUpdates; stale: boolean; oncheck: () => void; oninstall: () => void;
  } = $props();

  const summary = $derived(updateSummary(status));
  const blocked = $derived(installBlocked(status));
  const busy = $derived(updateBusy(status));
  const restart = $derived(status.state === 'restart_required');
  const manualUpgrade = $derived(status.state === 'idle' && Boolean(status.error));
  const compare = $derived(status.latest !== null && status.latest !== status.current);
  const ahead = $derived(compare && status.state === 'idle' && !status.available && !status.error);
  const swim = $derived(!stale && (status.state === 'installing' || (status.state === 'idle' && status.available && !status.error)));
</script>

<section id="update-status" tabindex="-1" aria-label="Server update status"
  class="min-w-0 scroll-mt-20 space-y-4 rounded-2xl outline-none focus-visible:ring-2 focus-visible:ring-ring">
  <div class="flex flex-col items-center rounded-2xl bg-muted/65 px-4 py-8 text-center dark:bg-muted/50 sm:px-6 sm:py-10">
    <PixelArt scene {swim} icon={status.state === 'checking' ? 'search' : 'squid'} class="w-full max-w-xs text-primary-ink" />
    <div role="status" aria-live="polite" aria-atomic="true" class="w-full">
      <h2 class="text-xl font-semibold tracking-tight">{summary.label}</h2>
      {#if compare}
        <div class="mx-auto mt-4 grid w-fit max-w-full grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-x-3 sm:gap-x-5">
          <dl class="min-w-0">
            <dt class="text-xs text-muted-foreground">Running</dt>
            <dd class="mt-1 font-mono text-lg">{status.current}</dd>
          </dl>
          {#if ahead}
            <span aria-hidden="true" class="w-4"></span>
          {:else}
            <ArrowRight aria-hidden="true" class="mt-5 size-4 text-muted-foreground" />
          {/if}
          <dl class="min-w-0">
            <dt class="text-xs text-muted-foreground">{restart ? 'Installed' : ahead ? 'Latest stable' : 'Selected release'}</dt>
            <dd class="mt-1 font-mono text-lg font-semibold text-primary-ink">{status.latest}</dd>
          </dl>
        </div>
      {:else}
        <p class="mt-1 text-sm text-muted-foreground">Running <strong class="font-semibold text-foreground">{status.current}</strong></p>
      {/if}
      {#if restart}
        <p class="mx-auto mt-4 max-w-sm text-sm leading-relaxed text-pretty">
          {#if status.latest}
            <strong class="font-semibold">Restart the server</strong> on the host to start using the new version.
          {:else}
            The server executable changed on disk. <strong class="font-semibold">Verify its version</strong> on the host before restarting.
          {/if}
        </p>
      {:else if manualUpgrade}
        <p class="mx-auto mt-4 max-w-sm text-sm leading-relaxed text-pretty">Follow the migration steps in the release notes. Back up the complete data directory and matching binary first.</p>
      {:else if busy && !stale}
        <p class="mt-3 text-sm text-muted-foreground">Status refreshes automatically.</p>
      {/if}
    </div>
    {#if status.error}
      <p class={['mt-4 max-w-prose text-sm leading-relaxed whitespace-pre-wrap', status.state === 'failed' ? 'text-destructive' : 'text-warning-text']}>{status.error}</p>
    {/if}
    {#if !restart}
      <div class="mt-6 flex w-full flex-wrap items-center justify-center gap-2">
        {#if canInstall(status)}
          <Button class="max-w-full" busy={app.working('updates-install')} disabled={stale || (app.busy && !app.working('updates-install'))} onclick={oninstall}>
            <Download aria-hidden="true" /> <span class="truncate">Install {status.latest}</span>
          </Button>
        {/if}
        <Button variant={canInstall(status) ? 'outline' : 'default'} busy={app.working('updates-check') || (status.state === 'checking' && !stale)}
          disabled={!canCheck(status) || (app.busy && !app.working('updates-check'))} onclick={oncheck}>
          <RefreshCw aria-hidden="true" /> Check for updates
        </Button>
      </div>
    {/if}
    {#if status.latest || manualUpgrade}
      <a href={status.latest ? `https://github.com/Squid-Proxy-Lovers/ccp/releases/tag/v${encodeURIComponent(status.latest)}` : 'https://github.com/Squid-Proxy-Lovers/ccp/releases'}
        target="_blank" rel="noreferrer" class="mt-3 inline-flex min-h-8 items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
        Release notes <ArrowUpRight aria-hidden="true" class="size-4" />
      </a>
    {/if}
  </div>

  {#if blocked === 'disabled' && status.mode_editable}
    <p class="text-sm text-muted-foreground">Select <strong class="font-semibold text-foreground">Manual</strong> to install this release from the panel.</p>
  {:else if blocked === 'disabled'}
    <div class="space-y-4 text-sm leading-relaxed">
      <p>Run this on the <strong class="font-semibold">server host</strong> for a standalone install, then restart CCP.</p>
      <Command command="ccp-server update" label="Copy server update command" />
      <p class="text-muted-foreground">For Docker, pull the new image and recreate the container with the <strong class="font-semibold text-foreground">same data volume</strong>.</p>
    </div>
  {/if}
</section>
