<script lang="ts">
  import {onMount} from 'svelte';
  import {ChevronDown, ChevronRight} from '@lucide/svelte';
  import CopyValue from '../components/CopyValue.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {stamp} from '../lib/notify.svelte';
  import {ReadTask} from '../lib/readTask.js';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';

  interface ServerInfo {
    instance_id: string;
    version: string;
    https_port: number;
    mtls_port: number;
    connection_limit: number;
    websocket_tunnels: boolean;
    names: string[];
    server_sha256: string;
    ca_sha256: string;
    server_expires_at: number;
    ca_expires_at: number;
  }

  const app = mountedView(panelApp);
  const task = new ReadTask(app);
  let info = $state.raw<ServerInfo | null>(null);
  let failed = $state(false);
  const rows = 'grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-3 text-sm [&>dt]:text-muted-foreground [&>dd]:text-right [&>dd]:tabular-nums';

  async function load() {
    if (!app.instanceScope) return;
    await task.run(async scope => {
      const data = await scope.read<ServerInfo>('/api/v1/admin/server-info');
      if (data.instance_id !== app.session?.instance_id) throw new Error('Instance changed.');
      return data;
    }, {
      receive: value => { info = value; failed = false; },
      error: () => { info = null; failed = true; },
    });
  }
  reloadView(app, load);
  onMount(() => { void load(); });
</script>

{#if app.instanceScope && app.session}
  <div class="page-stack max-w-2xl [overflow-wrap:anywhere]">
    <PageHeader title="Server details" description="These settings are managed on the host." />
    {#if failed}
      <Alert tone="destructive" title="Couldn’t load server details" live>
        {#snippet action()}
          <Button variant="outline" size="sm" busy={app.working('server-retry')} onclick={() => app.run(load, 'server-retry')}>Retry</Button>
        {/snippet}
      </Alert>
    {:else if !info}
      <p role="status" class="text-sm text-muted-foreground">Loading server details…</p>
    {:else}
      <section class="space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="section-heading">CCP {info.version}</h2>
          {#if app.serverUpdates}
            <Button variant="ghost" size="sm" class="-mr-3" onclick={() => app.requestView('updates')}>Server updates <ChevronRight aria-hidden="true" /></Button>
          {/if}
        </div>
        <div class="grid gap-1 text-sm">
          <span class="text-muted-foreground">Instance ID</span>
          <CopyValue label="instance ID" value={info.instance_id} />
        </div>
      </section>
      <section class="space-y-4">
        <h2 class="section-heading">Connections</h2>
        <dl class={rows}>
          <dt>HTTPS port</dt><dd>{info.https_port}</dd>
          <dt>Client mTLS port</dt><dd>{info.mtls_port}</dd>
          <dt>Connection limit</dt><dd>{info.connection_limit}</dd>
          <dt>WebSocket tunnels</dt><dd>{info.websocket_tunnels ? 'Enabled' : 'Disabled'}</dd>
        </dl>
      </section>
      <section class="space-y-4">
        <h2 class="section-heading">Certificates</h2>
        <dl class="grid gap-3 text-sm">
          <div class="flex flex-wrap justify-between gap-x-4 gap-y-1">
            <dt class="text-muted-foreground">Server names</dt>
            <dd class="min-w-0">{info.names.join(', ')}</dd>
          </div>
          {#each ([['Server certificate', info.server_expires_at], ['Certificate authority', info.ca_expires_at]] as const) as [name, expires]}
            <div class="flex flex-wrap justify-between gap-x-4 gap-y-1">
              <dt class="text-muted-foreground">{name}</dt>
              <dd class="tabular-nums">Expires {stamp(expires)}</dd>
            </div>
          {/each}
        </dl>
        <details class="group text-sm">
          <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded font-medium focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
            SHA-256 fingerprints <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
          </summary>
          <div class="grid gap-3 pt-2">
            <div><p class="mb-1 text-muted-foreground">Server certificate</p><CopyValue label="server fingerprint" value={info.server_sha256} /></div>
            <div><p class="mb-1 text-muted-foreground">Certificate authority</p><CopyValue label="CA fingerprint" value={info.ca_sha256} /></div>
          </div>
        </details>
      </section>
      <section class="space-y-4">
        <h2 class="section-heading">Manager</h2>
        <dl class={rows}>
          <dt>Mode</dt><dd>{app.session.manager === 'connector' ? 'Connector' : app.session.manager === 'local' ? 'Local' : 'Disabled'}</dd>
          {#if app.session.manager}
            <dt>Local chat</dt><dd>{app.session.manager_chat ? app.session.manager_chat_model || 'Configured' : 'Disabled'}</dd>
          {/if}
        </dl>
      </section>
    {/if}
  </div>
{/if}
