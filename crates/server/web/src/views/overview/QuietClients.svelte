<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {onMount} from 'svelte';
  import {ChevronRight} from '@lucide/svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {ReadTask} from '../../lib/readTask.js';
  import {roleLabel, type Grant, type GrantPage} from '../access/actions';
  import {accessPreview} from './types';
  import ClientMark from '../../components/ClientMark.svelte';

  let {wide, onopen}: {wide: boolean; onopen: () => void} = $props();
  const app = mountedView(panelApp);
  const reader = new ReadTask(app);
  let clients = $state.raw<Grant[] | null>(null);
  let failed = $state(false);

  async function load() {
    const id = app.workspace?.id;
    if (!id) return;
    await reader.run(async api => accessPreview(await api.read<GrantPage>('/api/v1/admin/workspaces/grants',
      {workspace_id: id, after: null, limit: 32})), {
      start: () => { failed = false; },
      receive: list => { clients = list; },
      error: () => { clients = null; failed = true; },
    });
  }
  onMount(() => void load());
  reloadView(app, load);
</script>

<section class={['min-w-0', wide && 'col-span-full']} aria-label="Client access">
  <div class="flex min-h-9 items-center justify-between gap-3">
    <h2 class="section-heading">Client access</h2>
    <button type="button" class="inline-flex min-h-9 cursor-pointer items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
      aria-label="View all clients" onclick={onopen}>View all <ChevronRight aria-hidden="true" class="size-4" /></button>
  </div>
  {#if failed}
    <p role="alert" class="mt-2 min-h-14 content-center text-sm text-muted-foreground">Couldn’t load clients. <button type="button" class="cursor-pointer underline" onclick={() => void load()}>Retry</button></p>
  {:else if !clients}
    <p role="status" class="mt-2 min-h-14 content-center text-sm text-muted-foreground">Loading clients…</p>
  {:else if clients.length}
    <ul class={['mt-2 grid grid-cols-1 gap-x-6 gap-y-1', wide && '@min-[25rem]:grid-cols-2 @min-[44rem]:grid-cols-[repeat(2,minmax(0,1fr))_minmax(16rem,30%)] @min-[44rem]:gap-x-10 @min-[60rem]:gap-x-12']}>
      {#each clients as client (client.id)}
        <li class="flex min-h-14 items-center gap-3">
          <ClientMark id={client.client_id} />
          <div class="min-w-0">
            <p class="truncate text-sm font-medium" title={client.client_name}>{clientLabel(client.client_name, client.client_id)}</p>
            <p class="text-xs text-muted-foreground">{roleLabel(client.role)}</p>
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="mt-2 min-h-14 content-center text-sm text-muted-foreground">Open Clients &amp; access to review all grants.</p>
  {/if}
</section>
