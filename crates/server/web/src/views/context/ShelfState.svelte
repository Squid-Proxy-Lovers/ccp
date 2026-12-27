<script lang="ts">
  // Body-free shelf lifecycle observation with owner/admin archive or restore.
  import {onMount} from 'svelte';
  import {Archive, ArchiveRestore, RotateCcw} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {ReadTask} from '../../lib/readTask.js';
  import {ContentAdminIntent, canManageInvitations, shelfState} from '../../lib/model.js';
  import {contentPath, message, type ShelfStateValue} from './content';
  import {canManageArchive, sendArchive, type AdminIntent, type ArchiveOutcome} from './archiveWrite';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {shelfId, onarchive, onbrowse}: {
    shelfId: string; onarchive: (intent: AdminIntent, outcome: ArchiveOutcome) => void; onbrowse: () => void;
  } = $props();

  const workspace = $derived(app.workspace);
  const scoped = $derived(Boolean(app.session && canManageInvitations(app.session, workspace)));
  let observed = $state.raw<ShelfStateValue | null>(null);
  const allowed = $derived(canManageArchive(app, observed?.archived ? 'restore_shelf' : 'archive_shelf'));
  const archiveWarning = 'Archiving a shelf starts no timers for active entries. Existing timers keep running. Timed cleanup can still permanently delete individually archived entries and their history.';
  let error = $state('');

  const reader = new ReadTask(app);
  async function load() {
    await reader.run(async readApp => shelfState(await readApp.read(contentPath('shelves/state'),
      {workspace_id: workspace?.id, node_id: shelfId}), workspace?.id, shelfId), {
      start: () => { error = ''; }, receive: data => { observed = data as ShelfStateValue; },
      error: failure => {
        observed = null;
        if (!app.locked) error = message(failure);
      },
    });
  }
  reloadView(app, load);

  function transition() {
    const current = observed;
    if (!current || !workspace || !allowed) return;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      const verb = current.archived ? 'Restore' : 'Archive';
      const ok = await confirmAction({
        title: `${verb} this shelf?`,
        body: `${verb} shelf ${shelfId} in workspace ${workspace.id} at lifecycle revision ${current.revision}? `
          + (current.archived ? 'Restoring the shelf does not restore individually archived or deleted entries.' : archiveWarning),
        confirm: `${verb} shelf`, destructive: !current.archived,
      });
      if (!ok || !allowed || observed !== current) return;
      const intent = new ContentAdminIntent(app.session, workspace, current, 'shelf') as unknown as AdminIntent;
      const outcome = await sendArchive(app, intent);
      if (outcome) onarchive(intent, outcome);
    }, 'shelf-transition');
  }

  onMount(() => { void load(); });
</script>

<article class="space-y-4" aria-labelledby="context-detail-title">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <h2 id="context-detail-title" tabindex="-1" class="py-1 text-lg leading-7 font-semibold tracking-tight outline-none">Shelf status</h2>
    {#if observed}<Badge tone={observed.archived ? 'warning' : 'success'}>{observed.archived ? 'Archived' : 'Active'}</Badge>{/if}
  </div>
  <dl class="grid gap-x-6 gap-y-2 text-sm sm:grid-cols-2">
    <div class="min-w-0"><dt class="text-muted-foreground">Shelf ID</dt><dd class="font-mono text-xs break-all">{shelfId}</dd></div>
    <div class="min-w-0"><dt class="text-muted-foreground">Workspace ID</dt><dd class="font-mono text-xs break-all">{workspace?.id}</dd></div>
    {#if observed}<div><dt class="text-muted-foreground">Revision</dt><dd class="tabular">{observed.revision}</dd></div>{/if}
  </dl>
  <div aria-live="polite">
    {#if error}
      <div class="space-y-2" role="alert">
        <p class="text-sm text-destructive">{error}</p>
        <Button variant="outline" size="sm" busy={app.working('shelf-state-retry')} onclick={() => app.run(load, 'shelf-state-retry')}><RotateCcw /> Retry</Button>
      </div>
    {:else if !observed}
      <span class="sr-only">Loading shelf state</span><Delayed><div class="space-y-3" aria-hidden="true"><Skeleton class="h-5 w-48" /><Skeleton class="h-3.5 w-72 max-w-full opacity-70" /><Skeleton class="h-9 w-36" /></div></Delayed>
    {/if}
  </div>
  <p class="text-sm text-muted-foreground">Archiving hides this shelf and its contents without changing their IDs. Restoring the shelf does not restore individually archived or deleted entries.</p>
  {#if observed && !observed.archived && allowed}
    <Alert tone="warning"><p id="shelf-archive-warning">{archiveWarning}</p></Alert>
  {/if}

  {#if !scoped || workspace?.archived}
    <Alert>{workspace?.archived ? 'Shelf transitions require workspace reactivation. Read-only metadata remains available.' : 'Read-only. Use this workspace’s owner or admin key to manage shelves.'}</Alert>
  {:else if observed && !allowed}
    <p class="text-sm text-muted-foreground">You don’t have permission to {observed.archived ? 'restore' : 'archive'} this shelf.</p>
  {/if}
  <div class="flex flex-wrap gap-2">
    {#if allowed && observed}
      <Button variant={observed.archived ? 'default' : 'destructive'} aria-describedby={observed.archived ? undefined : 'shelf-archive-warning'} busy={app.working('shelf-transition')} onclick={transition}>
        {#if observed.archived}<ArchiveRestore /> Restore shelf{:else}<Archive /> Archive shelf{/if}
      </Button>
    {/if}
    <Button variant="outline" onclick={onbrowse}>Browse archived shelves</Button>
  </div>
</article>
