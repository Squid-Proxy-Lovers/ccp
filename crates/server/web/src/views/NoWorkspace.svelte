<script lang="ts">
  import {tick} from 'svelte';
  import WorkspaceAvatar from '../components/WorkspaceAvatar.svelte';
  // Signed in, but no workspace is open.
  import {ArrowUpCircle, ChevronRight, Globe} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import type {View, Workspace} from '../lib/types';

  const app = mountedView(panelApp);
  let choices: HTMLDivElement;

  function retry() {
    void app.run(async () => {
      await app.refreshView();
      await tick();
      app.effect(() => {
        if (!app.workspaceListFailed && document.activeElement === document.body) choices.querySelector('button')?.focus();
      });
    }, 'refresh');
  }

  function go(view: View) {
    void app.run(() => app.navigate(view), `nav:${view}`);
  }
  function open(workspace: Workspace) {
    void app.run(async () => { if (app.mayLeave()) await app.openWorkspace(workspace, 'overview'); }, `open:${workspace.id}`);
  }
</script>

<div bind:this={choices} class="space-y-6">
  <PageHeader title="No workspace open" />
  {#if app.workspaceListFailed}
    <Alert tone="warning" live title={app.workspaces.length ? 'Couldn’t refresh. Showing the previous list.' : 'Couldn’t load workspaces'}>
      {#snippet action()}
        <Button size="sm" variant="outline" disabled={app.busy} busy={app.working('refresh')} onclick={retry}>Retry</Button>
      {/snippet}
    </Alert>
  {/if}
  {#if app.workspaces.length}
    <Empty art="squid" title="Choose a workspace"
      description="Select a workspace to manage access or read shared context.">
      {#each app.workspaces.slice(0, 6) as workspace (workspace.id)}
        <Button variant="outline" size="sm" class="max-w-full" disabled={app.busy} busy={app.working(`open:${workspace.id}`)} onclick={() => open(workspace)}>
          <WorkspaceAvatar id={workspace.id} class="size-4 shrink-0" /><bdi class="truncate" title={workspace.name}>{workspace.name}</bdi>{#if workspace.archived}<span class="text-muted-foreground">Archived</span>{/if} <ChevronRight />
        </Button>
      {/each}
      {#if app.instanceScope}
        <Button size="sm" disabled={app.busy} busy={app.working('nav:workspaces')} onclick={() => go('workspaces')}>All workspaces</Button>
      {/if}
    </Empty>
  {:else if !app.workspaceListFailed}
    <Empty art="squid" title={app.instanceScope && app.workspacesAfter ? 'No workspaces on this page' : 'No accessible workspace'}
      description={app.instanceScope
        ? app.workspacesAfter ? 'This page is empty. Open the workspace list and choose First.' : 'This instance has no workspaces yet. Create one from the workspace list.'
        : 'This key has no accessible workspace. It may have been deleted or your role removed. Ask the workspace owner or an instance admin.'}>
      {#if app.instanceScope}
        <Button size="sm" disabled={app.busy} busy={app.working('nav:workspaces')} onclick={() => go('workspaces')}>Open workspace list</Button>
      {/if}
      <Button size="sm" variant="outline" disabled={app.busy} busy={app.working('nav:global-guidance')} onclick={() => go('global-guidance')}><Globe /> Global guidance</Button>
      {#if app.instanceScope && app.serverUpdates}
        <Button size="sm" variant="outline" disabled={app.busy} busy={app.working('nav:updates')} onclick={() => go('updates')}><ArrowUpCircle /> Server updates</Button>
      {/if}
    </Empty>
  {/if}
</div>
