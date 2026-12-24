<script lang="ts">
  import {Library} from '@lucide/svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import Button from '../../lib/ui/Button.svelte';
  import SettingRow from './SettingRow.svelte';
  import type {SettingsState} from './state.svelte';

  const app = mountedView(panelApp);
  const targets = ['shelves', 'books'] as const;
  let {ctl}: {ctl: SettingsState} = $props();
  const blocked = $derived(ctl.frozen || app.busy || app.dirty || Boolean(ctl.admin || app.pending));
</script>

<SettingRow icon={Library} title="Shelf and book creation">
  {#snippet description()}
    Choose what clients with write access can create.
  {/snippet}
  {#snippet action()}
    {#if ctl.structure}
      {#each targets as target}
        {@const allowed = target === 'shelves' ? ctl.structure.clients_create_shelves : ctl.structure.clients_create_books}
        <Button size="sm" variant={allowed ? 'secondary' : 'outline'} class="min-h-9" role="switch"
          aria-label={'Allow clients to create ' + target} aria-checked={allowed}
          busy={app.working('structure-' + target)} disabled={blocked}
          onclick={() => app.run(() => ctl.toggleStructure(target), 'structure-' + target)}>
          {target === 'shelves' ? 'Shelves' : 'Books'}
          <span class={allowed ? 'font-semibold' : 'text-muted-foreground'}>{allowed ? 'On' : 'Off'}</span>
        </Button>
      {/each}
    {:else if ctl.structureError}
      <span role="status" class="text-sm text-muted-foreground">Creation permissions unavailable.</span>
      <Button size="sm" variant="outline" class="min-h-9" disabled={blocked} busy={app.working('structure-retry')}
        onclick={() => app.run(() => ctl.loadStructure(), 'structure-retry')}>Retry<span class="sr-only"> creation permissions</span></Button>
    {:else}
      <span role="status" class="text-sm text-muted-foreground">Loading permissions…</span>
    {/if}
  {/snippet}
</SettingRow>
