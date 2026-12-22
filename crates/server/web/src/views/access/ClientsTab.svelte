<script lang="ts">
  // Grants in this workspace: workspace keys revoke a grant, instance keys
  // disable a client everywhere. Owners, admins and instance keys can open a
  // client's recovery and readmission history.
  import {tick} from 'svelte';
  import {ChevronDown, ChevronLeft, ChevronRight, KeyRound, Search, UserPlus, X} from '@lucide/svelte';
  import {stamp} from '../../lib/notify.svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import {filterGrants} from './grants';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {canManageInvitations, hasPermission} from '../../lib/model.js';
  import ClientAccess from './ClientAccess.svelte';
  import {invitationRoles} from './InviteForm.svelte';
  import {roleLabel, type Grant, type GrantPage, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {page, after, error, onpage, onoutcome, oninvite, initialOpen}: {
    page: GrantPage | null; after: string | null; error: string;
    initialOpen: boolean;
    onpage: (cursor: string | null) => Promise<void>; onoutcome: Report; oninvite?: () => void;
  } = $props();

  let selected = $state.raw<Grant | null>(null);
  let search = $state('');
  let status = $state('all');
  const rows = $derived(filterGrants(page?.grants ?? [], search, status));
  const paged = $derived(Boolean(after || page?.next_cursor));
  const columns = 'gap-x-3 px-3 @min-[36rem]:grid-cols-[minmax(0,1fr)_25%_20%_1rem]';
  const workspace = $derived(app.workspace!);
  const scopeKind = $derived(app.session!.identity.scope.kind);
  const recoverable = $derived(scopeKind === 'instance' || canManageInvitations(app.session, app.workspace));
  const canRevoke = $derived(scopeKind === 'workspace' && hasPermission(app.session, workspace, 'revoke_grant'));

  function open(grant: Grant) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      selected = grant;
      await tick();
      app.effect(() => document.getElementById('client-detail-title')?.focus());
    }, 'open-client');
  }

  function revoke(grant: Grant) {
    void app.run(async () => {
      if (!canRevoke || grant.revoked_at !== null || !app.mayLeave()) return;
      if (!await confirmAction({title: 'Revoke workspace access?', confirm: 'Revoke access', destructive: true,
        body: 'Stored entries, ownership and access to other workspaces stay unchanged.',
        details: [{label: 'Client', value: grant.client_name}, {label: 'Workspace', value: workspace.name},
          {label: 'Grant ID', value: grant.id, identifier: true}]})) return;
      if (!canRevoke) return;
      await app.request('/api/v1/admin/grants/revoke', {grant_id: grant.id});
      await onpage(after);
      notice('Workspace access revoked. Stored entries and ownership are preserved.', 'success');
    }, `revoke-grant:${grant.id}`);
  }

  function disable(grant: Grant) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      if (!await confirmAction({title: 'Disable client instance-wide?', confirm: 'Disable client', destructive: true,
        body: 'The client will lose access to every workspace and cannot renew its certificate. Stored content stays intact.',
        details: [{label: 'Client', value: grant.client_name}, {label: 'Client ID', value: grant.client_id, identifier: true}]})) return;
      await app.request('/api/v1/admin/clients/disable', {client_id: grant.client_id});
      await onpage(after);
      notice('Client disabled instance-wide. Stored content is preserved.', 'success');
    }, `disable-client:${grant.client_id}`);
  }

  function turn(cursor: string | null, key: string) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      await onpage(cursor);
      await tick();
      app.effect(() => document.getElementById('client-search')?.focus());
    }, key);
  }

  async function back() {
    const id = selected?.id;
    selected = null;
    await tick();
    app.effect(() => (document.getElementById(`grant-${id}`) ?? document.getElementById('client-search'))?.focus());
    await app.inspectWorkspace();
    await onpage(after);
  }
</script>

{#if selected}
  <ClientAccess client={selected} {initialOpen} onback={back} {onoutcome} />
{:else if error}
  <Alert tone="destructive" title="Couldn’t load clients" live>
    <p>{error}</p>
    <Button class="mt-2" size="sm" variant="outline" busy={app.working('grants-retry')} onclick={() => turn(after, 'grants-retry')}>Try again</Button>
  </Alert>
{:else if !page}
  <Delayed>
    <div role="status" class="space-y-5">
      <span class="sr-only">Loading clients</span>
      <Skeleton class="h-9 w-64 max-w-full" />
      {#each [0, 1, 2, 3] as n (n)}
        <div class="flex items-center gap-3 px-3">
          <Skeleton class="size-8" /><Skeleton class="h-3 w-1/3" /><Skeleton class="ml-auto h-3 w-16" />
        </div>
      {/each}
    </div>
  </Delayed>
{:else}
  {#snippet invite()}
    {#if oninvite && invitationRoles(app).length}
      <Button onclick={oninvite}><UserPlus aria-hidden="true" /> Invite client</Button>
    {:else if oninvite}
      <span class="text-xs text-muted-foreground">You don’t have permission to invite clients.</span>
    {/if}
  {/snippet}

  {#if !page.grants.length}
    <div class="grid min-h-[42svh] place-items-center">
      <Empty art="squid" title={paged ? 'No clients on this page' : 'No clients yet'}>
        {@render invite()}
      </Empty>
    </div>
  {:else}
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex w-full min-w-0 items-center gap-2 @min-[36rem]:w-auto">
        <div class="relative min-w-0 flex-1 @min-[36rem]:w-64">
          <Search aria-hidden="true" class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input id="client-search" bind:value={search} class="rounded-lg pr-9 pl-9 text-base sm:text-sm"
            aria-label={paged ? 'Find clients on this page' : 'Find a client by name or ID'} autocomplete="off" spellcheck={false}
            placeholder={paged ? 'Search this page' : 'Find a client'} />
          {#if search}
            <button type="button" aria-label="Clear search" class="absolute top-0 right-0 grid size-9 cursor-pointer place-items-center rounded-md text-muted-foreground hover:text-foreground"
              onclick={() => { search = ''; document.getElementById('client-search')?.focus(); }}><X class="size-4" /></button>
          {/if}
        </div>
        <Select aria-label="Filter client access" bind:value={status} options={[
          {value: 'all', label: 'All access'}, {value: 'granted', label: 'Granted'}, {value: 'revoked', label: 'Revoked'}, {value: 'disabled', label: 'Disabled'},
        ]} />
      </div>
      {@render invite()}
    </div>
    {#if rows.length}
      <div class="space-y-1">
        <div aria-hidden="true" class={[columns, 'hidden py-1 text-xs font-medium text-muted-foreground @min-[36rem]:grid']}>
          <span>Client</span><span>Workspace role</span><span>Access</span>
        </div>
        <ul class="grid grid-cols-1 gap-1" aria-label="Registered clients">
          {#each rows as grant (grant.id)}
            <li class="min-w-0">
              <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
                <summary id={`grant-${grant.id}`} class={[columns, 'grid min-h-16 cursor-pointer list-none grid-cols-[minmax(0,1fr)_auto_1rem] items-center gap-y-1 rounded-xl py-3 outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring group-open:hover:bg-transparent [&::-webkit-details-marker]:hidden']}>
                  <span class="flex min-w-0 items-center gap-3 text-sm font-semibold">
                    <ClientMark id={grant.client_id} /><bdi class="truncate group-open:whitespace-normal">{grant.client_name}</bdi>
                  </span>
                  <span class="col-span-full row-start-2 pl-11 text-xs text-muted-foreground @min-[36rem]:col-span-1 @min-[36rem]:col-start-2 @min-[36rem]:row-start-1 @min-[36rem]:pl-0 @min-[36rem]:text-sm">{roleLabel(grant.role)}</span>
                  <span class="flex flex-col items-end gap-1 @min-[36rem]:items-start">
                    {#if grant.revoked_at !== null}<Badge tone="destructive">Revoked</Badge>{/if}
                    {#if grant.client_disabled}<Badge tone="warning">Disabled</Badge>
                    {:else if grant.revoked_at === null}<Badge tone="success">Granted</Badge>{/if}
                  </span>
                  <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
                </summary>
                <div class="space-y-4 px-3 pt-2 pb-4 @min-[36rem]:pl-14">
                  <dl class="grid gap-3 text-xs @min-[40rem]:grid-cols-2 [&_dt]:mb-1 [&_dt]:text-muted-foreground">
                    <div><dt>Client ID</dt><dd class="font-mono text-[11px] break-all">{grant.client_id}</dd></div>
                    <div><dt>Grant ID</dt><dd class="font-mono text-[11px] break-all">{grant.id}</dd></div>
                    {#if grant.revoked_at !== null}<div><dt>Revoked</dt><dd>{stamp(grant.revoked_at)}</dd></div>{/if}
                  </dl>
                  {#if grant.client_disabled}
                    <p class="text-sm">This client is disabled in <strong class="font-semibold">every workspace</strong>.</p>
                  {/if}
                  <div class="flex flex-wrap items-center gap-2">
                    {#if recoverable}
                      <Button size="sm" variant="outline" busy={app.working('open-client')} onclick={() => open(grant)}
                        aria-label={`Recovery and readmission for ${grant.client_name}`}><KeyRound aria-hidden="true" /> Recovery &amp; readmission</Button>
                    {/if}
                    {#if grant.revoked_at === null && canRevoke}
                      <Button size="sm" variant="ghost" class="text-destructive hover:text-destructive" busy={app.working(`revoke-grant:${grant.id}`)}
                        onclick={() => revoke(grant)} aria-label={`Revoke workspace access for ${grant.client_name}`}>Revoke access</Button>
                    {:else if grant.revoked_at === null && scopeKind === 'workspace'}
                      <span class="text-xs text-muted-foreground">You don’t have permission to revoke access.</span>
                    {/if}
                    {#if !grant.client_disabled && scopeKind === 'instance'}
                      <Button size="sm" variant="ghost" class="text-destructive hover:text-destructive" busy={app.working(`disable-client:${grant.client_id}`)}
                        onclick={() => disable(grant)} aria-label={`Disable ${grant.client_name} instance-wide`}>Disable instance-wide</Button>
                    {/if}
                  </div>
                </div>
              </details>
            </li>
          {/each}
        </ul>
      </div>
    {:else}
      <Empty art="search" title={paged ? 'No matches on this page' : 'No matching clients'}>
        <Button size="sm" variant="outline" onclick={() => { search = ''; status = 'all'; document.getElementById('client-search')?.focus(); }}>Clear filters</Button>
      </Empty>
    {/if}
  {/if}
  {#if paged}
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="text-xs text-muted-foreground">{rows.length} of {page.grants.length} on this page</span>
      <div class="flex gap-1">
        <Button size="sm" variant="ghost" aria-label="First clients" disabled={!after} busy={app.working('grants-first')} onclick={() => turn(null, 'grants-first')}><ChevronLeft /> First</Button>
        <Button size="sm" variant="ghost" aria-label="Next clients" disabled={!page.next_cursor} busy={app.working('grants-next')} onclick={() => turn(page?.next_cursor ?? null, 'grants-next')}>Next <ChevronRight /></Button>
      </div>
    </div>
  {/if}
{/if}
