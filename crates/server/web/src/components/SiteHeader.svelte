<script lang="ts">
  import {tick} from 'svelte';
  import {PanelLeft, RefreshCw, ChevronDown, ChevronLeft, ChevronRight, Check, Archive, Building2, Server, TriangleAlert, X} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Menu from '../lib/ui/Menu.svelte';
  import MenuItem from '../lib/ui/MenuItem.svelte';
  import Appearance from './Appearance.svelte';
  import WorkspaceAvatar from './WorkspaceAvatar.svelte';
  import Manager from '../manager/Manager.svelte';
  import {managerScope} from '../manager/manager';
  import {app} from '../lib/app.svelte';
  import {isInstanceView} from '../lib/instanceViews.js';
  import type {Workspace} from '../lib/types';

  let {onmenu, onrefresh}: {onmenu: () => void; onrefresh: () => void} = $props();
  const current = $derived(isInstanceView(app.view) ? null : app.workspace);
  let picker: Menu | undefined = $state();

  function choose(workspace: Workspace, close: () => void) {
    close();
    void app.run(() => app.openWorkspace(workspace), 'switch');
  }

  function page(cursor: string | null) {
    void app.run(async () => {
      await app.loadWorkspaces(cursor);
      await tick();
      picker?.focusFirst();
    }, 'workspaces-page');
  }
</script>

<header class="sticky top-0 z-30 shrink-0 bg-background">
  <div class="panel-frame flex h-14 items-center gap-1">
    <Button variant="ghost" size="icon" class="-ml-2 lg:hidden" aria-label="Open navigation" onclick={onmenu}><PanelLeft /></Button>
    <div class="min-w-0 flex-1">
      <Menu bind:this={picker} label="Switch workspace" description={current?.name ?? 'Instance'} class="w-[19rem] max-w-[calc(100vw-4.5rem)]"
        triggerClass="flex max-w-full items-center gap-2.5 rounded-lg py-2 pr-2 text-left hover:text-primary focus-visible:ring-offset-2 focus-visible:ring-offset-background">
        {#snippet trigger()}
          {#if current}
            <WorkspaceAvatar id={current.id} class="size-6" />
            <bdi class="min-w-0 truncate text-[15px] font-semibold" title={current.name}>{current.name}</bdi>
            {#if current.archived}<Archive class="size-4 shrink-0 text-muted-foreground" aria-label="Archived" />{/if}
          {:else}
            <Server class="size-[18px] shrink-0 text-muted-foreground" aria-hidden="true" />
            <span class="truncate text-[15px] font-semibold">Choose workspace</span>
          {/if}
          <ChevronDown class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        {/snippet}
        {#snippet children(close)}
          <p class="px-2 pt-1.5 pb-2 text-xs font-medium text-muted-foreground">Workspaces</p>
          <div role="group" aria-label="Workspaces" class="max-h-[min(20rem,45dvh)] overflow-y-auto overscroll-contain">
            {#each app.workspaces as workspace (workspace.id)}
              {@const selected = current?.id === workspace.id}
              <MenuItem checked={selected} onselect={() => choose(workspace, close)}>
                <WorkspaceAvatar id={workspace.id} class="size-6" />
                <bdi class="min-w-0 flex-1 [overflow-wrap:anywhere]">{workspace.name}</bdi>
                {#if (selected ? current : workspace)?.archived}<span class="text-xs text-muted-foreground">Archived</span>{/if}
                {#if selected}<Check class="text-primary" aria-hidden="true" />{/if}
              </MenuItem>
            {:else}
              <p class="px-2 py-1.5 text-sm text-muted-foreground">{app.workspaceListFailed ? 'Workspaces unavailable.' : app.workspacesAfter ? 'No more workspaces.' : 'No accessible workspaces.'}</p>
            {/each}
          </div>
          {#if app.workspacesNext || app.workspacesAfter}
            <div class="mt-1 flex items-center gap-2">
              <MenuItem disabled={!app.workspacesAfter} onselect={() => page(null)}><ChevronLeft /> First</MenuItem>
              <MenuItem disabled={!app.workspacesNext} onselect={() => page(app.workspacesNext)}>Next <ChevronRight /></MenuItem>
            </div>
          {/if}
          {#if app.instanceScope && app.view !== 'workspaces'}
            <div class="mt-1">
              <MenuItem onselect={() => { close(); void app.run(() => app.navigate('workspaces'), 'nav:workspaces'); }}>
                <Building2 /> Manage workspaces
              </MenuItem>
            </div>
          {/if}
        {/snippet}
      </Menu>
    </div>
    <Button variant="ghost" size="icon-sm" aria-label="Refresh" title="Refresh" busy={app.working('refresh')} onclick={onrefresh} class="text-muted-foreground"><RefreshCw /></Button>
    <Appearance />
    {#if app.session?.manager === 'local' || app.session?.manager === 'connector'}
      {#key managerScope(app)}<Manager />{/key}
    {/if}
  </div>
  {#if app.navigationBlocked && (app.dirty || app.pending)}
    <div class="panel-frame flex items-center gap-2 pb-2 text-sm">
      <TriangleAlert aria-hidden="true" class="size-4 shrink-0 text-warning-text" />
      <p role="status">{app.pending ? 'Resolve the pending request first.' : 'Save or discard your changes first.'}</p>
      <Button variant="ghost" size="icon-sm" aria-label="Dismiss navigation warning" onclick={() => (app.navigationBlocked = false)}>
        <X aria-hidden="true" />
      </Button>
    </div>
  {/if}
  {#if app.inflight > 0}
    <div class="progress-bar pointer-events-none absolute inset-x-0 bottom-0 h-0.5 overflow-hidden" aria-hidden="true"><span class="block h-full w-2/5 rounded-full bg-primary"></span></div>
  {/if}
</header>
