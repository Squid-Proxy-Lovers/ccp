<script lang="ts">
  // One client's recovery history in the key's explicit scope (instance-wide or
  // this workspace), with recovery issuance, revocation and targeted readmission.
  import {onMount, tick} from 'svelte';
  import {ArrowLeft, ChevronDown, ChevronLeft, ChevronRight, CircleHelp, KeyRound, Mail, UserPlus} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {ReadTask} from '../../lib/readTask.js';
  import {stamp} from '../../lib/notify.svelte';
  import {clientRecoveryScope, hasPermission} from '../../lib/model.js';
  import {invitationRoles} from './InviteForm.svelte';
  import ClientAccessForm from './ClientAccessForm.svelte';
  import {changeClientAccess, readRecovery, readmissionWindow, FormDraft, type Grant, type RecoveryItem, type RecoveryScope, type Report} from './actions';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {client, initialOpen, onback, onoutcome}: {client: Grant; initialOpen: boolean; onback: () => Promise<void>; onoutcome: Report} = $props();

  const workspace = $derived(app.workspace!);
  const scope = $derived(clientRecoveryScope(app.session, app.workspace) as RecoveryScope);
  const canRecover = $derived(!client.client_disabled && (scope.kind === 'instance'
    || (client.revoked_at === null && hasPermission(app.session, workspace, 'recover_client'))));
  const canRevoke = $derived(scope.kind === 'instance' || hasPermission(app.session, workspace, 'revoke_recovery'));
  const canReadmit = $derived(!initialOpen && !client.client_disabled && client.revoked_at !== null
    && invitationRoles(app, 'readmit_client').length > 0);
  let page = $state.raw<{invitations: RecoveryItem[]; next_cursor: string | null} | null>(null);
  let after = $state<string | null>(null);
  let error = $state('');
  let selected = $state<'recover' | 'readmit' | null>(null);
  const editor = $derived((selected === 'recover' ? canRecover : canReadmit) ? selected : null);

  let unused = $state(false);
  const recoverDraft = $derived(new FormDraft(`client-access:${workspace.id}:${client.client_id}:recover`));
  const readmitDraft = $derived(new FormDraft(`client-access:${workspace.id}:${client.client_id}:readmit`));
  async function closeEditor() {
    selected = null;
    await tick();
    app.effect(() => document.getElementById('recovery-open')?.focus());
  }

  const reader = new ReadTask(app);
  async function read(cursor: string | null) {
    await reader.run(readApp => readRecovery(readApp, client.client_id, scope, cursor), {
      receive: data => { page = data; after = cursor; error = ''; },
      error: failure => { if (!app.locked) error = (failure as Error).message; },
    });
  }
  reloadView(app, () => read(after));
  onMount(() => { void read(null); });

  function reload(cursor: string | null, key: string) {
    void app.run(async () => {
      await read(cursor);
      await tick();
      app.effect(() => document.getElementById('recovery-title')?.focus());
    }, key);
  }

  function leave() {
    void app.run(async () => { if (app.mayLeave()) await onback(); }, 'client-back');
  }

  function revoke(item: RecoveryItem) {
    void app.run(async () => {
      if (!canRevoke || item.status.revoked || !app.mayLeave()) return;
      await changeClientAccess(app, onoutcome, workspace, client, {action: 'revoke_recovery', invitation_id: item.invitation_id}, async () => await confirmAction({
        title: 'Revoke recovery invitation?', confirm: 'Revoke invitation', destructive: true,
        body: 'The client can no longer redeem this invitation or retrieve its receipt. Credentials and access already issued stay valid.',
        details: [
          {label: 'Client', value: client.client_name},
          {label: 'Client ID', value: client.client_id, identifier: true},
          {label: 'Invitation ID', value: item.invitation_id, identifier: true},
        ],
      }) && canRevoke);
    }, `revoke-recovery:${item.invitation_id}`);
  }

  function edit(action: 'recover' | 'readmit') {
    void app.run(async () => {
      if (action === 'recover' ? !canRecover : !canReadmit) return;
      if (!app.mayLeave()) return;
      if (action === 'readmit') {
        const enrollment = await readmissionWindow(app, workspace.id);
        if (!enrollment || !canReadmit) return;
        unused = enrollment.phase === 'unused';
      }
      selected = action;
    }, `client-edit:${action}`);
  }
</script>

{#if editor && !client.client_disabled}
  <div class="space-y-5">
    <Button variant="ghost" size="sm" class="-ml-3 text-muted-foreground" onclick={closeEditor} disabled={app.busy}>
      <ArrowLeft aria-hidden="true" /> Back to client
    </Button>
    <ClientAccessForm {client} action={editor} {unused} onclose={closeEditor} {onoutcome} />
  </div>
{:else}
  <div class="space-y-6">
    {@render clientDetails()}
    {@render history()}
  </div>
{/if}

{#snippet clientDetails()}
  <Button variant="ghost" size="sm" class="-ml-3 text-muted-foreground" busy={app.working('client-back')} onclick={leave}>
    <ArrowLeft aria-hidden="true" /> Back to clients
  </Button>
  <div class="flex flex-wrap items-center justify-between gap-4">
    <div class="flex min-w-0 items-center gap-3">
      <ClientMark id={client.client_id} />
      <div class="min-w-0 space-y-1">
        <h2 id="client-detail-title" tabindex="-1" class="scroll-mt-20 text-lg font-semibold tracking-tight outline-none"><bdi>{client.client_name}</bdi></h2>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
          {#if scope.kind === 'instance'}<span>Instance-wide recovery</span>
          {:else}<bdi>{workspace.name}</bdi>{/if}
          <Badge tone={client.revoked_at === null ? 'success' : 'destructive'}>{client.revoked_at === null ? 'Granted' : 'Revoked'}</Badge>
          {#if client.client_disabled}<Badge tone="warning">Disabled</Badge>{/if}
        </div>
      </div>
    </div>
    {#if !client.client_disabled}
      {#if canRecover}
        <Button id="recovery-open" size="sm" busy={app.working('client-edit:recover')} onclick={() => edit('recover')}>
          <KeyRound aria-hidden="true" /> {recoverDraft.touched ? 'Resume recovery' : 'Recover credentials'}
        </Button>
      {:else if canReadmit}
        <Button id="recovery-open" size="sm" busy={app.working('client-edit:readmit')} onclick={() => edit('readmit')}>
          <UserPlus aria-hidden="true" /> {readmitDraft.touched ? 'Resume readmission' : 'Readmit client'}
        </Button>
      {/if}
    {/if}
  </div>
  <details class="group text-xs text-muted-foreground">
    <summary class="inline-flex min-h-8 cursor-pointer list-none items-center gap-1.5 rounded outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
      Client details <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" />
    </summary>
    <dl class="mt-2 grid gap-3 @min-[40rem]:grid-cols-2 [&_dd]:font-mono [&_dd]:text-[11px] [&_dd]:break-all [&_dd]:text-foreground">
      <div><dt>Client ID</dt><dd>{client.client_id}</dd></div>
      <div><dt>Grant ID</dt><dd>{client.id}</dd></div>
    </dl>
  </details>
  {#if client.client_disabled}
    <p class="text-sm">This client is disabled in <strong class="font-semibold">every workspace</strong>. {canRevoke ? 'You can still revoke recovery invitations.' : ''}</p>
  {:else if scope.kind === 'workspace' && client.revoked_at !== null}
    <p class="text-sm text-muted-foreground">Recovery can’t restore a revoked grant.
      {#if workspace.archived}Reactivate the workspace before issuing a new grant.
      {:else if initialOpen}Readmission is paused during group enrollment.
      {:else if canReadmit}Readmit the client to issue a new grant.
      {:else}You need permission to readmit clients and invite them with a workspace role.{/if}
    </p>
  {:else if !canRecover}
    <p class="text-sm text-muted-foreground">You don’t have permission to issue recovery invitations.</p>
  {:else if workspace.archived && scope.kind === 'workspace'}
    <p class="text-sm text-muted-foreground">Archived workspaces allow recovery of existing read access.</p>
  {/if}

{/snippet}

{#snippet history()}
  <section aria-labelledby="recovery-title" class="space-y-3">
    <div class="flex items-center justify-between gap-2">
      <h3 id="recovery-title" tabindex="-1" class="scroll-mt-20 font-semibold tracking-tight outline-none">Recovery invitations</h3>
      <Popover label="About recovery invitations" class="w-72 max-w-[calc(100vw-2rem)]"
        triggerClass="grid size-8 place-items-center rounded-lg text-muted-foreground hover:bg-accent hover:text-foreground">
        {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
        {#snippet children()}
          <div class="space-y-3 text-sm leading-relaxed">
            <p>Showing invitations for <strong class="font-semibold">{scope.kind === 'instance' ? 'this instance' : 'this workspace'}</strong> only. CCP checks access again when a client redeems one.</p>
            <p>Secrets are shown once. Expiry and revocation leave previously issued credentials intact.</p>
          </div>
        {/snippet}
      </Popover>
    </div>
    {#if error}
      <Alert tone="destructive" title="Couldn’t load recovery invitations" live>
        <p>{error}</p>
        <Button variant="outline" size="sm" class="mt-2" busy={app.working('recovery-retry')} onclick={() => reload(after, 'recovery-retry')}>Try again</Button>
      </Alert>
    {:else if !page}
      <Delayed><div role="status" class="space-y-5"><span class="sr-only">Loading recovery history</span>
        {#each [0, 1, 2] as i (i)}<Skeleton class="h-8 w-full" />{/each}
      </div></Delayed>
    {:else if !page.invitations.length}
      <Empty art="letter" title={after ? 'No invitations on this page' : 'No recovery invitations yet'} />
    {:else}
      <ul class="grid grid-cols-1 gap-1">
        {#each page.invitations as item (item.invitation_id)}
          {@const status = item.status}
          <li class="min-w-0">
            <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
              <summary class="grid min-h-16 cursor-pointer list-none grid-cols-[auto_minmax(0,1fr)_auto_1rem] items-center gap-x-3 gap-y-1 rounded-xl px-3 py-3 text-sm outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring group-open:hover:bg-transparent @min-[40rem]:grid-cols-[auto_minmax(0,1fr)_minmax(0,1fr)_8rem_1rem] [&::-webkit-details-marker]:hidden">
                <span class="grid size-8 place-items-center rounded-lg bg-primary/[0.08] text-primary"><Mail aria-hidden="true" class="size-4" /></span>
                <span class="min-w-0 truncate font-mono text-xs">…{item.invitation_id.slice(-8)}</span>
                <span class="col-span-full row-start-2 pl-11 text-xs text-muted-foreground @min-[40rem]:col-span-1 @min-[40rem]:col-start-3 @min-[40rem]:row-start-1 @min-[40rem]:pl-0">Deadline {stamp(status.expires_at)}</span>
                {#if status.revoked}<Badge tone="destructive">Revoked</Badge>
                {:else if status.redeemed}<Badge tone="success">Redeemed</Badge>
                {:else if status.expired}<Badge tone="warning">Expired</Badge>
                {:else if !status.issuer_authorized}<Badge tone="warning">Issuer inactive</Badge>
                {:else}<Badge>Unused</Badge>{/if}
                <ChevronDown aria-hidden="true" class="size-4 text-muted-foreground group-open:rotate-180" />
              </summary>
              <div class="space-y-3 px-3 pt-1 pb-4 @min-[40rem]:pl-14">
                <dl class="flex flex-wrap gap-x-6 gap-y-3 text-xs [&_dt]:mb-1 [&_dt]:text-muted-foreground">
                  <div class="min-w-0"><dt>Invitation ID</dt><dd class="font-mono text-[11px] break-all">{item.invitation_id}</dd></div>
                  <div><dt>Redeemed</dt><dd>{status.redeemed ? 'Yes' : 'No'}</dd></div>
                  <div><dt>Expired</dt><dd>{status.expired ? 'Yes' : 'No'}</dd></div>
                  <div><dt>Revoked</dt><dd>{status.revoked ? 'Yes' : 'No'}</dd></div>
                  <div><dt>Issuer authorized</dt><dd>{status.issuer_authorized ? 'Yes' : 'No'}</dd></div>
                </dl>
                {#if !status.revoked && canRevoke}
                  <Button size="sm" variant="ghost" class="-ml-3 text-destructive hover:text-destructive" busy={app.working(`revoke-recovery:${item.invitation_id}`)}
                    onclick={() => revoke(item)} aria-label={`Revoke recovery invitation ${item.invitation_id}`}>Revoke invitation</Button>
                {:else if !status.revoked}
                  <p class="text-xs text-muted-foreground">You don’t have permission to revoke recovery invitations.</p>
                {/if}
              </div>
            </details>
          </li>
        {/each}
      </ul>
    {/if}
    {#if page && (page.next_cursor || after)}
      <div class="flex justify-end gap-1">
        <Button size="sm" variant="ghost" disabled={!after} aria-label="First recovery invitations" busy={app.working('recovery-first')} onclick={() => reload(null, 'recovery-first')}><ChevronLeft /> First</Button>
        <Button size="sm" variant="ghost" disabled={!page.next_cursor} aria-label="Next recovery invitations" busy={app.working('recovery-next')} onclick={() => reload(page?.next_cursor ?? null, 'recovery-next')}>Next <ChevronRight /></Button>
      </div>
    {/if}
  </section>
{/snippet}
