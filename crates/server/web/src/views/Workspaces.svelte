<script lang="ts">
  import {tick} from 'svelte';
  import {Check, ChevronDown, ChevronLeft, ChevronRight, Copy, History, LoaderCircle, Plus, Search, X} from '@lucide/svelte';
  import WorkspaceAvatar from '../components/WorkspaceAvatar.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Input from '../lib/ui/Input.svelte';
  import OwnerFields from './OwnerFields.svelte';
  import Secret from '../lib/ui/Secret.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import DeletionLookup from './settings/DeletionLookup.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {hasDraftContent} from '../lib/drafts.js';
  import {discardDraft} from '../lib/draftDiscard.js';
  import {formFrozen} from '../lib/identitySwitch.js';
  import {WORKSPACE_DRAFT_KEY} from '../lib/draftKeys.js';
  import type {Workspace} from '../lib/types';
  import {workspaceList, type WorkspaceFilter} from './workspaceList';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;
  // A failed Next or First leaves the previous page and its cursor in place.
  // null requests the first page, undefined means refresh the displayed page.
  let retryCursor = $state<string | null>();
  reloadView(app, () => {
    retryCursor = undefined;
    return app.loadWorkspaces(app.workspacesAfter);
  });

  const FORM = WORKSPACE_DRAFT_KEY;
  function acquire(): Record<string, string> {
    const draft = app.formDraft(FORM);
    draft.name ??= '';
    draft.owner ??= '';
    return draft;
  }
  const initial = acquire();
  let draft = $state.raw(initial);
  let creating = $state(hasDraftContent(initial));
  const frozen = $derived(formFrozen(app.busy, app.busyKey, FORM));
  const ownerKeyPending = $derived(app.createdWorkspace !== null);
  let search = $state('');
  let filter = $state<WorkspaceFilter>('all');
  let copied = $state('');
  let manual = $state('');
  const paged = $derived(Boolean(app.workspacesNext || app.workspacesAfter));
  const list = $derived(workspaceList(app.workspaces, filter, search));
  const clear = () => { search = ''; filter = 'all'; };

  async function toggleCreate() {
    creating = !creating;
    await tick();
    app.effect(() => document.getElementById(creating ? 'create-workspace-name' : 'new-workspace')?.focus());
  }

  function page(cursor: string | null, key: string) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      retryCursor = cursor;
      await app.loadWorkspaces(cursor);
      retryCursor = undefined;
      await tick();
      app.effect(() => (document.getElementById('workspace-filter') ?? document.getElementById('new-workspace'))?.focus());
    }, key);
  }

  function open(workspace: Workspace) {
    void app.run(() => app.openWorkspace(workspace), `open:${workspace.id}`);
  }

  async function copyId(id: string) {
    const ok = await app.copyText(id);
    app.effect(() => {
      copied = ok ? id : '';
      manual = ok ? '' : id;
    });
    if (ok) return;
    await tick();
    app.effect(() => {
      const field = document.getElementById('workspace-id-copy');
      if (field instanceof HTMLInputElement && field.value === id) { field.focus(); field.select(); }
    });
  }

  function create(event: SubmitEvent) {
    event.preventDefault();
    const submitted = draft;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      const result = await app.createWorkspace(submitted.name ?? '', submitted.owner ?? '', FORM, submitted);
      if (!result) return;
      draft = acquire();
      creating = false;
      clear();
    }, FORM);
  }

  async function discard() {
    const current = draft;
    const fresh = await discardDraft({
      drafts: app.drafts, key: FORM, current,
      isBlocked: () => formFrozen(app.busy, app.busyKey, FORM),
      confirm: () => confirmAction({title: 'Discard draft?', body: 'Discard this workspace draft?', confirm: 'Discard draft', destructive: true}),
    });
    if (!fresh) return;
    draft = fresh;
    notice('Workspace draft discarded.');
    await tick();
    app.effect(() => document.getElementById('create-workspace-name')?.focus());
  }
</script>

<div class="@container page-stack">
  <PageHeader title="Workspaces">
    {#snippet actions()}
      <Button id="new-workspace" class="@max-[21rem]:px-3"
        variant={creating ? 'ghost' : 'default'} aria-expanded={creating && !ownerKeyPending}
        disabled={frozen || ownerKeyPending} onclick={toggleCreate}>
        {#if creating && !ownerKeyPending}
          <X /> Close
        {:else}
          <Plus />
          {#if hasDraftContent(draft)}
            <span>Resume <span class="@max-[21rem]:sr-only">draft</span></span>
          {:else}
            <span>New <span class="@max-[21rem]:sr-only">workspace</span></span>
          {/if}
        {/if}
      </Button>
    {/snippet}
  </PageHeader>

  {#if app.createdWorkspace}
    {@const created = app.createdWorkspace}
    {@const name = app.workspaces.find(item => item.id === created.workspace_id)?.name}
    <div class="max-w-2xl">
      <Secret title={`Owner key for ${name || created.workspace_id}`} value={created.owner_key}
        ondismiss={() => { app.createdWorkspace = null; document.getElementById('new-workspace')?.focus(); }} />
      {#if ownerKeyPending}
        <p class="mt-2 text-xs text-muted-foreground">Dismiss the owner key above before creating another workspace.</p>
      {/if}
    </div>
  {:else if creating}
    <div class="rounded-xl bg-muted/60 p-5 dark:bg-card">
      <form class="grid gap-4 items-start @min-[36rem]:grid-cols-2" onsubmit={create}>
        <Field id="create-workspace-name" label="Workspace name">
          <Input id="create-workspace-name" bind:value={draft.name} required autocomplete="off" disabled={frozen} />
        </Field>
        <OwnerFields {draft} {frozen} prefix="create-workspace" />
        <div class="col-span-full flex flex-wrap items-center justify-between gap-3">
          <p class="text-sm font-medium text-warning-text">The new owner’s key is shown once.</p>
          <div class="flex flex-wrap gap-2">
            <Button type="submit" busy={app.working(FORM)} disabled={frozen || ownerKeyPending}>Create workspace</Button>
            {#if hasDraftContent(draft)}<Button type="button" variant="ghost" onclick={discard} disabled={frozen}>Discard draft</Button>{/if}
          </div>
        </div>
      </form>
    </div>
  {/if}

  {#if app.workspaceListFailed}
    <Alert title={app.workspaces.length ? 'Couldn’t refresh. Showing the previous list.' : 'Couldn’t load workspaces'} tone="warning" live>
      {#snippet action()}<Button variant="outline" size="sm" busy={app.working('workspaces-retry')}
        disabled={app.busy} onclick={() => page(retryCursor === undefined ? app.workspacesAfter : retryCursor, 'workspaces-retry')}>Retry</Button>{/snippet}
    </Alert>
  {/if}
  <div class="space-y-4 empty:hidden">
    {#if app.workspaces.length}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <Tabs label="Workspace status" bind:value={filter} items={[
          {value: 'all', label: 'All', count: list.counts.all},
          {value: 'active', label: 'Active', count: list.counts.active},
          {value: 'archived', label: 'Archived', count: list.counts.archived}
        ]} />
        <div class="relative w-full @min-[38rem]:w-64">
          <Search aria-hidden="true" class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input id="workspace-filter" bind:value={search} class="rounded-lg pr-9 pl-9 text-base sm:text-sm"
            aria-label={paged ? 'Filter this page by name or ID' : 'Find a workspace by name or ID'}
            autocomplete="off" spellcheck={false} placeholder={paged ? 'Filter this page' : 'Find by name or ID'} />
          {#if search}
            <button type="button" aria-label="Clear search" class="absolute top-0 right-0 grid size-9 cursor-pointer place-items-center rounded-md text-muted-foreground hover:text-foreground"
              onclick={() => { search = ''; document.getElementById('workspace-filter')?.focus(); }}><X class="size-4" /></button>
          {/if}
        </div>
      </div>
      {#if list.rows.length}
        <ul aria-label="Workspaces" class="-mx-2 grid grid-cols-1 @min-[38rem]:-mx-3">
          {#each list.rows as workspace (workspace.id)}
            {@const current = workspace.id === app.workspace?.id}
            {@const working = app.working(`open:${workspace.id}`)}
            <li class="group relative grid grid-cols-[auto_minmax(0,1fr)_auto_auto] items-center gap-x-3 rounded-xl px-2 py-3 hover:bg-muted/60 @min-[38rem]:grid-cols-[auto_minmax(0,1fr)_7rem_12rem_auto] @min-[38rem]:px-3">
              <WorkspaceAvatar id={workspace.id} class="row-span-2 size-10 @min-[38rem]:row-span-1" />
              <button type="button" class="min-w-0 cursor-pointer text-left text-sm font-medium outline-none after:absolute after:inset-0 after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring"
                aria-label={`Open ${workspace.name}`} aria-busy={working} aria-disabled={app.busy}
                onclick={() => { if (!app.busy) open(workspace); }}>
                <bdi class="[overflow-wrap:anywhere]">{workspace.name}</bdi>
                {#if current}<span class="ml-2 text-xs text-muted-foreground">Current</span>{/if}
              </button>
              <span class="row-span-2 @min-[38rem]:row-span-1">
                {#if workspace.archived}<Badge tone="warning">Archived</Badge>{:else}<Badge tone="success">Active</Badge>{/if}
              </span>
              <button type="button" aria-label={`Copy workspace ID for ${workspace.name}`} title={workspace.id} onclick={() => void copyId(workspace.id)}
                class="relative col-start-2 row-start-2 flex min-h-8 w-fit max-w-full cursor-pointer items-center gap-2 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring @min-[38rem]:col-start-auto @min-[38rem]:row-start-auto">
                <span class="truncate font-mono">{workspace.id.slice(0, 8)}…{workspace.id.slice(-6)}</span>
                {#if copied === workspace.id}<Check class="size-3.5 shrink-0 text-success-text" />{:else}<Copy class="size-3.5 shrink-0" />{/if}
              </button>
              {#if working}
                <LoaderCircle class="row-span-2 size-4 animate-spin text-muted-foreground @min-[38rem]:row-span-1" aria-hidden="true" />
              {:else}
                <ChevronRight class="row-span-2 size-4 text-muted-foreground group-hover:text-foreground @min-[38rem]:row-span-1" aria-hidden="true" />
              {/if}
              {#if manual === workspace.id}
                <Input id="workspace-id-copy" aria-label="Copy workspace ID manually" readonly value={workspace.id} class="relative col-span-full mt-2 font-mono text-xs" />
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <Empty art="search" title={paged ? 'No matches on this page' : 'No matching workspaces'}>
          <Button variant="outline" size="sm" onclick={() => { clear(); document.getElementById('workspace-filter')?.focus(); }}>Clear filters</Button>
        </Empty>
      {/if}
    {:else if !creating && !ownerKeyPending && !app.workspaceListFailed}
      <Empty art="squid" title={paged ? 'No workspaces on this page' : 'No workspaces yet'}
        description={paged ? undefined : 'Create a workspace to start sharing context.'} />
    {/if}
    {#if paged}
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs text-muted-foreground">{list.rows.length} of {app.workspaces.length} on this page</span>
        <div class="flex gap-1">
          <Button size="sm" variant="ghost" disabled={app.busy || !app.workspacesAfter} busy={app.working('workspaces-first')} onclick={() => page(null, 'workspaces-first')}><ChevronLeft /> First</Button>
          <Button size="sm" variant="ghost" disabled={app.busy || !app.workspacesNext} busy={app.working('workspaces-next')} onclick={() => page(app.workspacesNext, 'workspaces-next')}>Next <ChevronRight /></Button>
        </div>
      </div>
    {/if}
  </div>

  <details class="group/lookup">
    <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded-md text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
      <History class="size-4" /> Check deletion status <ChevronDown class="size-4 group-open/lookup:rotate-180" />
    </summary>
    <div class="mt-4"><DeletionLookup /></div>
  </details>
</div>
