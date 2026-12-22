<script lang="ts">
  // Owner/admin invitation inventory plus the three ways to admit a client:
  // the single initial group, an individual invitation, or targeted readmission.
  import {onDestroy, onMount, tick} from 'svelte';
  import {ArrowLeft, Ban, ChevronDown, ChevronLeft, ChevronRight, CircleHelp, Plus, RefreshCw, UserRoundPlus, UsersRound} from '@lucide/svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {ReadTask} from '../../lib/readTask.js';
  import {hasPermission, invitationPage} from '../../lib/model.js';
  import InviteForm, {invitationRoles} from './InviteForm.svelte';
  import InitialGroupForm from './InitialGroupForm.svelte';
  import ReadmitCard from './ReadmitCard.svelte';
  import {changeAdmission, FormDraft, roleLabel, type Enrollment, type Grant, type Invitation, type Report} from './actions';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {enrollment, grants, configuring = $bindable(false), composing = $bindable(false), onoutcome}: {
    enrollment: Enrollment | null; grants: Grant[]; configuring?: boolean; composing?: boolean; onoutcome: Report;
  } = $props();

  let page = $state.raw<{invitations: Invitation[]; next_cursor: string | null} | null>(null);
  let after = $state<string | null>(null);
  let error = $state('');
  const workspace = $derived(app.workspace!);
  const initialOpen = $derived(enrollment?.phase === 'open');
  const groupDraft = new FormDraft(`initial-group:${app.workspace?.id}`);
  const inviteDraft = new FormDraft(`invite:${app.workspace?.id}`);
  let readmitting = $state(false);
  const canInvite = $derived(!initialOpen && invitationRoles(app).length > 0);
  const canOpen = $derived(enrollment?.can_open && invitationRoles(app, 'open_enrollment').length > 0);
  const hasCandidate = $derived(grants.some(g => g.revoked_at !== null && !g.client_disabled));
  const canReadmit = $derived(!initialOpen && invitationRoles(app, 'readmit_client').length > 0);
  const canClose = $derived(hasPermission(app.session, workspace, 'close_enrollment'));
  const canRevoke = $derived(hasPermission(app.session, workspace, 'revoke_invitation'));
  const mayRevoke = (item: Invitation) => !item.status.revoked && canRevoke
    && (item.kind !== 'initial_group' || item.status.initial_closed || canClose);
  const form = $derived(configuring && canOpen ? 'group' : composing && canInvite ? 'individual'
    : readmitting && canReadmit ? 'readmit' : null);
  const columns = 'gap-x-3 px-3 @min-[44rem]:grid-cols-[minmax(0,1.15fr)_7rem_6rem_minmax(0,1fr)_7rem_1rem]';

  // Only the open panel belongs to this tab. Typed fields stay in their
  // original workspace drafts when the panel or tab is closed.
  onDestroy(() => { composing = false; configuring = false; });

  async function closeForm() {
    const previous = form;
    composing = false;
    configuring = false;
    readmitting = false;
    await tick();
    app.effect(() => document.getElementById(`invite-${previous}`)?.focus());
  }

  const reader = new ReadTask(app);
  async function read(cursor: string | null) {
    await reader.run(async readApp => invitationPage(await readApp.read('/api/v1/admin/invitations/list',
      {workspace_id: workspace.id, after: cursor, limit: 16})), {
      receive: data => { page = data; after = cursor; error = ''; },
      error: failure => { if (!app.locked) error = (failure as Error).message; },
    });
  }
  reloadView(app, () => read(after));
  onMount(() => { void read(null); });

  function turn(cursor: string | null, key: string) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      await read(cursor);
      await tick();
      app.effect(() => document.getElementById('invitations-title')?.focus());
    }, key);
  }

  function revoke(item: Invitation) {
    const id = item.status.invitation_id;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      if (!await confirmAction({title: 'Revoke invitation?', confirm: 'Revoke invitation', destructive: true,
        body: item.kind === 'initial_group' && !item.status.initial_closed
          ? 'This permanently closes group enrollment. Existing clients keep their access and content.'
          : 'This link stops working. Existing access and content stay intact.',
        details: [
          {label: 'Workspace', value: workspace.name},
          {label: kindLabel(item) + ' invitation ID', value: id, identifier: true},
        ]})) return;
      if (!mayRevoke(item)) return;
      await changeAdmission(app, onoutcome, workspace, 'revoke', {workspace_id: workspace.id, invitation_id: id});
    }, `revoke-invitation:${id}`);
  }

  const kindLabel = (item: Invitation) => item.kind === 'initial_group' ? 'Initial group' : item.status.target_client_id ? 'Readmission' : 'Individual';
  function stateLabel(item: Invitation) {
    const status = item.status;
    if (status.revoked) return 'Revoked';
    if (status.expired) return 'Expired';
    if (item.kind === 'initial_group' && status.initial_closed) return 'Group closed';
    if (status.max_uses !== null && status.uses >= status.max_uses) return 'Used up';
    if (!status.issuer_authorized) return 'Issuer inactive';
    return status.uses ? 'Partly used' : 'Unused';
  }
</script>

<div class="@container/inventory space-y-5 [overflow-wrap:anywhere]">
  {#if form}
    <Button variant="ghost" size="sm" class="-ml-3 text-muted-foreground" disabled={app.busy} onclick={closeForm}>
      <ArrowLeft aria-hidden="true" /> Back to invitations
    </Button>
    {#if form === 'group' && enrollment?.can_open}
      <InitialGroupForm {enrollment} onclose={closeForm} {onoutcome} />
    {:else if form === 'individual'}
      <InviteForm unused={!enrollment || enrollment.phase === 'unused'} onclose={closeForm} {onoutcome} />
    {:else if form === 'readmit'}
      <ReadmitCard {grants} {onoutcome} />
    {/if}
  {:else}
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-1.5">
        <h2 id="invitations-title" tabindex="-1" class="scroll-mt-20 text-base font-semibold tracking-tight outline-none">Invitations</h2>
        <Popover label="About invitations" align="start" class="max-h-[60dvh] w-72 max-w-[calc(100vw-2rem)] -translate-x-20 overflow-y-auto"
          triggerClass="grid size-8 place-items-center rounded-lg text-muted-foreground hover:bg-accent hover:text-foreground">
          {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
          {#snippet children()}
            <div class="space-y-3 text-sm leading-relaxed [&_strong]:font-semibold">
              <p>Copy each link <strong>when you create it</strong>. You can’t retrieve it later.</p>
              <p><strong>Last check</strong> shows the last known state. The link may have changed since then.</p>
              <p>An <strong>inactive issuer</strong> may have lost access, or the workspace may be archived.</p>
              <p>Retrying the same enrollment doesn’t use another admission. Revoking a link is permanent.</p>
            </div>
          {/snippet}
        </Popover>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        {#if canReadmit && hasCandidate}
          <Button id="invite-readmit" size="sm" variant="ghost" onclick={() => (readmitting = true)}>
            <UserRoundPlus aria-hidden="true" /> Readmit client
          </Button>
        {/if}
        {#if canOpen}
          <Button id="invite-group" size="sm" variant="outline" onclick={() => (configuring = true)}>
            <UsersRound aria-hidden="true" /> {groupDraft.touched ? 'Resume group draft' : 'Configure initial group'}
          </Button>
        {/if}
        {#if canInvite}
          <Button id="invite-individual" size="sm" onclick={() => (composing = true)}>
            <Plus aria-hidden="true" /> {inviteDraft.touched ? 'Resume invitation' : 'Invite client'}
          </Button>
        {/if}
      </div>
    </div>

    {#if workspace.archived}
      <p class="text-sm text-muted-foreground">This workspace is <strong class="font-semibold text-foreground">archived</strong>. New invitations are paused.</p>
    {:else if initialOpen}
      <p class="text-sm text-muted-foreground">Individual invitations are paused until the initial group closes in <strong class="font-semibold text-foreground">Enrollment</strong>.</p>
    {:else if !canInvite}
      <p class="text-sm text-muted-foreground">You don’t have permission to invite clients.</p>
    {:else if enrollment?.can_open && !canOpen}
      <p class="text-sm text-muted-foreground">You don’t have permission to open group enrollment.</p>
    {:else if hasCandidate && !canReadmit}
      <p class="text-sm text-muted-foreground">You don’t have permission to readmit clients.</p>
    {/if}

    {#if error}
      <Alert tone="destructive" title="Couldn’t load invitations" live>
        <p>{error}</p>
        {#if page}<p>Showing the previous list.</p>{/if}
        <Button class="mt-2" variant="outline" size="sm" busy={app.working('invitations-retry')} onclick={() => turn(after, 'invitations-retry')}>
          <RefreshCw aria-hidden="true" /> Try again
        </Button>
      </Alert>
    {/if}
    {#if !page && !error}
      <Delayed>
        <div role="status" class="space-y-4">
          <span class="sr-only">Loading invitations</span>
          {#each [0, 1, 2] as index (index)}
            <div class="flex items-center gap-3 px-3 py-2">
              <Skeleton class="size-8 shrink-0" /><Skeleton class="h-3 w-1/3" /><Skeleton class="ml-auto h-3 w-16" />
            </div>
          {/each}
        </div>
      </Delayed>
    {:else if page && !page.invitations.length}
      {#if !form && !error}
        <Empty art="letter" title={after ? 'No invitations on this page' : 'No invitations yet'} />
      {/if}
    {:else if page}
      <div class="space-y-1">
        <div aria-hidden="true" class={[columns, 'hidden py-2 text-xs font-medium text-muted-foreground @min-[44rem]:grid']}>
          <span>Invitation</span><span>Access requested</span><span>Uses</span><span>Expires</span><span>Last check</span>
        </div>
        <ul aria-label="Invitations" class="grid grid-cols-1 gap-1">
          {#each page.invitations as item (item.status.invitation_id)}
            {@const status = item.status}
            {@const target = status.target_client_id}
            {@const name = target && grants.find(g => g.client_id === target)?.client_name}
            {@const label = stateLabel(item)}
            <li class="min-w-0">
              <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
                <summary class={[columns, 'grid min-h-16 cursor-pointer list-none grid-cols-[minmax(0,1fr)_auto_1rem] items-center gap-y-2 rounded-xl py-3 outline-none hover:bg-muted/60 group-open:hover:bg-transparent focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden']}>
                  <span class="flex min-w-0 items-center gap-3">
                    {#if target}
                      <ClientMark id={target} />
                    {:else}
                      <span class="grid size-8 shrink-0 place-items-center rounded-lg bg-primary/[0.08] text-primary">
                        {#if item.kind === 'initial_group'}<UsersRound class="size-4" aria-hidden="true" />
                        {:else}<PixelArt icon="letter" class="size-4" />{/if}
                      </span>
                    {/if}
                    <span class="min-w-0">
                      <span class="block text-sm font-semibold">{kindLabel(item)}</span>
                      <span class="block truncate font-mono text-[11px] text-muted-foreground" title={status.invitation_id}>…{status.invitation_id.slice(-8)}</span>
                    </span>
                  </span>
                  <span class="hidden text-sm @min-[44rem]:block">{roleLabel(item.role)}</span>
                  <span class="hidden text-sm tabular @min-[44rem]:block">{@render uses(item)}</span>
                  <span class="hidden text-sm @min-[44rem]:block">{status.expires_at === null ? 'No expiry' : stamp(status.expires_at)}</span>
                  <Badge tone={status.revoked ? 'destructive' : status.expired || !status.issuer_authorized ? 'warning' : 'neutral'}>{label}</Badge>
                  <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
                  <span class="col-span-full flex flex-wrap justify-between gap-x-3 gap-y-1 text-xs text-muted-foreground @min-[44rem]:hidden">
                    <span><span class="sr-only">Access requested </span>{roleLabel(item.role)}</span>
                    <span>{status.expires_at === null ? 'No expiry' : 'Deadline ' + stamp(status.expires_at)}</span>
                  </span>
                </summary>
                <div class="space-y-3 px-3 pt-2 pb-4 @min-[44rem]:pl-14">
                  <dl class="grid grid-cols-1 gap-x-6 gap-y-3 text-xs @min-[38rem]:grid-cols-2 [&_dt]:mb-1 [&_dt]:text-muted-foreground">
                    <div><dt>Invitation ID</dt><dd class="font-mono text-[11px] break-all">{status.invitation_id}</dd></div>
                    {#if target}<div><dt>Target client</dt><dd>{#if name}<bdi>{name}</bdi>{/if}<code class="block text-[11px] break-all">{target}</code></dd></div>{/if}
                    <div class="@min-[44rem]:hidden"><dt>Uses</dt><dd>{@render uses(item)}</dd></div>
                    <div><dt>Issuer</dt><dd>{status.issuer_authorized ? 'Currently authorized' : 'Currently unauthorized'}</dd></div>
                    <div><dt>Revocation</dt><dd>{status.revoked ? 'Revoked' : 'Not revoked'}</dd></div>
                    <div><dt>Expiry</dt><dd>{status.expired ? 'Expired' : 'Expiry not observed'}</dd></div>
                    {#if item.kind === 'initial_group'}
                      <div><dt>Initial enrollment</dt><dd>{status.initial_closed ? 'Closed' : 'Closure not observed'}</dd></div>
                    {/if}
                  </dl>
                  {#if mayRevoke(item)}
                    <Button size="sm" variant="ghost" class="-ml-3 text-destructive hover:text-destructive" busy={app.working(`revoke-invitation:${status.invitation_id}`)}
                      onclick={() => revoke(item)} aria-label={`Revoke invitation ${status.invitation_id}`}>
                    {#if !app.working(`revoke-invitation:${status.invitation_id}`)}<Ban aria-hidden="true" />{/if}
                    Revoke invitation
                    </Button>
                  {:else if !status.revoked}
                    <p class="text-xs text-muted-foreground">{canRevoke
                      ? 'Revoking this group link also requires permission to close enrollment.'
                      : 'You don’t have permission to revoke invitations.'}</p>
                  {/if}
                </div>
              </details>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if page && (page.next_cursor || after)}
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs text-muted-foreground">{page.invitations.length} {page.invitations.length === 1 ? 'invitation' : 'invitations'} on this page</span>
        <div class="flex gap-1">
          <Button size="sm" variant="ghost" aria-label="First invitations" disabled={!after} busy={app.working('invitations-first')} onclick={() => turn(null, 'invitations-first')}><ChevronLeft /> First</Button>
          <Button size="sm" variant="ghost" aria-label="Next invitations" disabled={!page.next_cursor} busy={app.working('invitations-next')} onclick={() => turn(page?.next_cursor ?? null, 'invitations-next')}>Next <ChevronRight /></Button>
        </div>
      </div>
    {/if}
  {/if}
</div>

{#snippet uses(item: Invitation)}
  {item.status.uses}{item.status.max_uses === null ? ' (no limit)' : ' of ' + item.status.max_uses}
{/snippet}
