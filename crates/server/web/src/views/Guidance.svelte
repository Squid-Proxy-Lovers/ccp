<script lang="ts">
  // Instruction boards. Global guidance needs an instance key; a workspace board
  // needs this active workspace's owner or admin key. Global guidance is
  // read-only inside a workspace view.
  import {onMount, tick, type Snippet} from 'svelte';
  import {CircleHelp, RefreshCw} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Board from './guidance/Board.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {canPublish, hasPermission} from '../lib/model.js';
  import {readGuidance, type Board as BoardData, type Bundle} from './guidance/guidance';

  const app = mountedView(panelApp);

  let {global = false}: {global?: boolean} = $props();

  // This mounted view keeps its workspace scope until it is disposed.
  // svelte-ignore state_referenced_locally
  const workspaceId = global ? null : (app.workspace?.id ?? null);
  let bundle = $state.raw<Bundle | null>(null);
  let failed = $state('');
  const boards = $derived(bundle ? [bundle.workspace, bundle.global].filter((board): board is BoardData => board !== null) : []);
  let editorActions = $state<Snippet>();

  // Only one scope can be edited on a page. Its form stays owned by the board.
  function registerActions(form: Snippet) {
    editorActions = form;
    return () => { if (editorActions === form) editorActions = undefined; };
  }

  const reader = new ReadTask(app);
  async function load(): Promise<void> {
    await reader.run(readApp => readGuidance(readApp, workspaceId), {
      receive: data => { if (!app.dirty && !app.pending) bundle = data; failed = ''; },
      error: error => {
        if (app.locked) return;
        failed = (error as {status?: number}).status === 503 ? 'The server is unavailable.' : (error as Error).message;
      },
    });
  }
  reloadView(app, load);
  onMount(() => { void load(); });

  function editable(board: BoardData): boolean {
    if (!app.session || (board.scope.kind === 'global' && workspaceId)) return false;
    return canPublish(app.session, board.scope, app.workspace)
      && (board.scope.kind === 'global' || hasPermission(app.session, app.workspace, 'publish_guidance'));
  }

  // Explicit board actions may return focus; header reads never move it.
  async function replace(next: Bundle, kind: string) {
    bundle = next;
    failed = '';
    await tick();
    app.effect(() => {
      const field = document.getElementById(`guidance-${kind}`);
      if (field?.getClientRects().length) field.focus();
      else document.getElementById(`guidance-${kind}-preview`)?.focus();
    });
  }
</script>

<div class="@container page-stack">
  <PageHeader title={global ? 'Global guidance' : 'Guidance'}>
    {#snippet actions()}
      {@render editorActions?.()}
      <Popover label="How guidance works" class="max-h-[65dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
        triggerClass="inline-flex min-h-8 min-w-8 items-center justify-center gap-2 rounded-md text-sm text-muted-foreground hover:text-foreground">
        {#snippet trigger()}
          <CircleHelp class="size-4" aria-hidden="true" />
        {/snippet}
        {#snippet children()}
          <div class="space-y-3 text-sm leading-relaxed">
            <h2 class="font-semibold">How guidance works</h2>
            <p>Saving makes the original Markdown live immediately. CCP sends it to agents with relevant tool responses.</p>
            <p>Global instructions take priority across all workspaces. Host instructions and server permissions still apply.</p>
            <p class="text-muted-foreground">Use Refresh to check for newer revisions.</p>
          </div>
        {/snippet}
      </Popover>
    {/snippet}
  </PageHeader>

  {#if failed}
    <Alert tone="destructive" title={bundle ? 'Couldn’t refresh guidance' : 'Guidance unavailable'} live>
      <p>{failed}</p>
      <Button class="mt-2" size="sm" variant="outline" busy={app.working('guidance-load')} onclick={() => app.run(load, 'guidance-load')}><RefreshCw /> Try again</Button>
    </Alert>
  {/if}
  <div class={['grid grid-cols-1 items-start gap-8 [--pane-height:max(16rem,calc(100dvh-14.5rem))]',
    !global && '@min-[44rem]:grid-cols-2 @max-[44rem]:[--pane-height:clamp(15rem,40dvh,24rem)]']}>
    {#if !bundle && !failed}
      <Delayed>
        <span role="status" class="sr-only">Loading guidance</span>
        {#each global ? [0] : [0, 1] as index (index)}
          <div class="space-y-4">
            <div class="flex min-h-9 items-center gap-3"><Skeleton class="size-8" /><Skeleton class="h-4 w-40" /></div>
            <Skeleton class="h-(--pane-height) w-full rounded-2xl" />
          </div>
        {/each}
      </Delayed>
    {:else}
      {#each boards as board (board.scope.kind)}
        <Board {board} {workspaceId} {registerActions} editable={editable(board)} onreplace={next => replace(next, board.scope.kind)} />
      {/each}
    {/if}
  </div>
</div>
