<script lang="ts">
  // Owner-only security administration: administrators and workspace keys.
  // A principal ID identifies the administrator; names and shared keys do not
  // prove which person uses them.
  import {onMount, tick} from 'svelte';
  import {ChevronDown, ChevronLeft, ChevronRight, CircleHelp, KeyRound, RefreshCw, SlidersHorizontal, UserPlus} from '@lucide/svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import {hasDraftContent} from '../../lib/drafts.js';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {ReadTask} from '../../lib/readTask.js';
  import {stamp} from '../../lib/notify.svelte';
  import {accountGrant, describePermissions, effectiveDetails, knownPermissions, ownerAccess, permissionLabel, samePermissions} from '../../lib/permissions';
  import KeyForm from './KeyForm.svelte';
  import PermissionForm from './PermissionForm.svelte';
  import {changeSecurity, keyExpired, type Admin, type Report, type WorkspaceKey} from './actions';

  const app = mountedView(panelApp);
  const {confirmAction} = app;

  let {onoutcome}: {onoutcome: Report} = $props();

  const workspace = $derived(app.workspace!);
  const currentKey = $derived(app.session?.identity.key_id);
  type AdminPage = {admins: Admin[]; next_cursor: string | null};
  let admins = $state.raw<AdminPage | null>(null);
  let keys = $state.raw<{keys: WorkspaceKey[]; next_cursor: string | null} | null>(null);
  let adminAfter = $state<string | null>(null);
  let keyAfter = $state<string | null>(null);
  let adminError = $state(''), keyError = $state('');
  let adminLoading = $state(false), keyLoading = $state(false);
  const accounts = $derived(new Map(admins?.admins.map(admin => [admin.id, admin])));
  let otherAccounts = $state.raw<Record<string, Admin>>({});
  const appointmentDraft = $derived(hasDraftContent(app.peekFormDraft(`team-appoint:${workspace.id}`)));
  let opener: Element | null = null;
  let editor = $state.raw<{kind: 'appoint'} | {kind: 'key'; admin: Admin}
    | {kind: 'permissions'; admin: Admin; key?: WorkspaceKey} | null>(null);

  // Refresh replaces the list objects while the editor retains its original
  // selection. Never offer to issue a key against a stale account preview.
  const issuingTo = $derived(editor?.kind === 'key' ? accounts.get(editor.admin.id) : undefined);
  const stalePermissions = $derived.by(() => {
    if (editor?.kind !== 'permissions') return false;
    const {admin, key} = editor;
    const account = accounts.get(admin.id) ?? otherAccounts[admin.id];
    if (adminError || !account || account.enabled !== admin.enabled || account.is_owner !== admin.is_owner
      || !knownPermissions(accountGrant(account)) || !samePermissions(accountGrant(account), accountGrant(admin))) return true;
    if (!key) return false;
    const current = keys?.keys.find(item => item.id === key.id);
    return Boolean(keyError) || !current || current.principal_id !== admin.id || !current.role_active || current.revoked_at !== null
      || !knownPermissions(current.permissions) || !samePermissions(current.permissions, key.permissions);
  });

  // Expiry can cross while the list or confirmation is open.
  let now = $state(Date.now());
  $effect(() => {
    const expiries = (keys?.keys ?? []).map(key => (key.expires_at ?? 0) * 1000).filter(at => at > now);
    if (!expiries.length) return;
    const timer = setTimeout(() => now = Date.now(), Math.min(Math.min(...expiries) - Date.now(), 2_147_483_647));
    return () => clearTimeout(timer);
  });

  const adminRead = new ReadTask(app), keyRead = new ReadTask(app);
  async function readAdmins(cursor: string | null) {
    await adminRead.run(readApp => readApp.read<AdminPage>('/api/v1/admin/team/list',
      {workspace_id: workspace.id, after: cursor, limit: 16}), {
      start: () => { adminLoading = true; },
      receive: data => { admins = data; adminAfter = cursor; adminError = ''; },
      error: failure => { if (!app.locked) adminError = (failure as Error).message; },
      finish: () => { adminLoading = false; },
    });
  }
  async function readKeys(cursor: string | null) {
    await keyRead.run(readApp => readApp.read<{keys: WorkspaceKey[]; next_cursor: string | null}>('/api/v1/admin/keys/list',
      {workspace_id: workspace.id, after: cursor, limit: 16}), {
      start: () => { keyLoading = true; },
      receive: data => { keys = data; keyAfter = cursor; keyError = ''; otherAccounts = {}; now = Date.now(); },
      error: failure => { if (!app.locked) keyError = (failure as Error).message; },
      finish: () => { keyLoading = false; },
    });
  }
  async function readAll(adminCursor: string | null, keyCursor: string | null) { await Promise.all([readAdmins(adminCursor), readKeys(keyCursor)]); }
  reloadView(app, () => readAll(adminAfter, keyAfter));
  onMount(() => { void readAll(null, null); });

  // The two pagers are independent. Never treat an off-page account as full.
  function loadAccount(key: WorkspaceKey) {
    const id = key.principal_id;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      let after: string | null = null;
      do {
        const page: AdminPage = await app.read('/api/v1/admin/team/list', {workspace_id: workspace.id, after, limit: 100});
        const admin = page.admins.find(item => item.id === id);
        if (admin) {
          app.effect(() => otherAccounts = {...otherAccounts, [id]: admin});
          await tick();
          app.effect(() => document.getElementById(`key-access-${key.id}`)?.focus());
          return;
        }
        if (!page.next_cursor || (after && page.next_cursor <= after)) break;
        after = page.next_cursor;
      } while (after);
      throw new Error('This account is no longer on the team. Refresh to check current access.');
    }, `account:${id}`);
  }

  function turn(read: () => Promise<void>, key: string, heading: string) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      await read();
      await tick();
      app.effect(() => document.getElementById(heading)?.focus());
    }, key);
  }

  function open(next: NonNullable<typeof editor>) {
    if (app.busy || !app.mayLeave()) return;
    opener = document.activeElement;
    editor = next;
  }

  async function close() {
    editor = null;
    await tick();
    app.effect(() => {
      if (opener instanceof HTMLElement && opener.isConnected && opener.getClientRects().length) opener.focus();
      else document.getElementById('team-admins')?.focus();
    });
  }

  function initials(name: string) {
    return (name.trim() || '?').split(/\s+/).slice(0, 2).map(part => Array.from(part)[0]).join('').toUpperCase();
  }

  function revokeAdmin(admin: Admin) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      if (!await confirmAction({title: 'Revoke administrator?', confirm: 'Revoke administrator', destructive: true,
        body: `Remove ${admin.name} (${admin.id}) from ${workspace.name} and revoke all their keys for this workspace? Stored content and other workspaces stay unchanged.`})) return;
      await changeSecurity(app, onoutcome, 'team/revoke', {workspace_id: workspace.id, principal_id: admin.id});
    }, `revoke-admin:${admin.id}`);
  }

  function revokeKey(key: WorkspaceKey) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      const own = key.id === currentKey;
      if (!await confirmAction({title: own ? 'Revoke your current login key?' : 'Revoke workspace key?', confirm: 'Revoke key', destructive: true,
        body: `Revoke ${key.name} (${key.id}) in ${workspace.name}?${own ? ' This will sign you out. Have another unrestricted owner key ready.' : ''} Other keys and the administrator’s role stay unchanged.`})) return;
      if (keyExpired(key)) throw new Error('This key has expired.');
      await changeSecurity(app, onoutcome, 'keys/revoke', {workspace_id: workspace.id, key_id: key.id});
    }, `revoke-key:${key.id}`);
  }

  const summary = 'grid min-h-16 cursor-pointer list-none grid-cols-[2rem_minmax(0,1fr)_auto] items-center gap-3 rounded-xl px-3 py-2.5 outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring group-open:hover:bg-transparent [&::-webkit-details-marker]:hidden';
  const heading = 'scroll-mt-20 rounded-sm section-heading outline-none focus-visible:ring-2 focus-visible:ring-ring';
  const danger = 'min-h-9 text-destructive hover:text-destructive';
</script>

{#snippet loading(label: string)}
  <Delayed>
    <div role="status" class="space-y-4 px-3 py-2">
      <span class="sr-only">{label}</span>
      {#each [0, 1] as i (i)}
        <div class="flex items-center gap-3">
          <Skeleton class="size-8 shrink-0" />
          <div class="flex-1 space-y-2"><Skeleton class="h-3 w-1/2" /><Skeleton class="h-3 w-1/3" /></div>
        </div>
      {/each}
    </div>
  </Delayed>
{/snippet}

{#snippet pager(kind: 'admins' | 'keys', after: string | null, next: string | null, read: (cursor: string | null) => Promise<void>)}
  {@const label = kind === 'admins' ? 'administrators' : 'keys'}
  {#if after || next}
    <div class="flex justify-end gap-1">
      <Button size="sm" variant="ghost" aria-label={`First ${label}`} disabled={!after || app.busy} busy={app.working(`${kind}-first`)}
        onclick={() => turn(() => read(null), `${kind}-first`, `team-${kind}`)}><ChevronLeft /> First</Button>
      <Button size="sm" variant="ghost" aria-label={`Next ${label}`} disabled={!next || app.busy} busy={app.working(`${kind}-next`)}
        onclick={() => turn(() => read(next), `${kind}-next`, `team-${kind}`)}>Next <ChevronRight /></Button>
    </div>
  {/if}
{/snippet}

{#if editor}
  {#key editor}
    {#if editor.kind === 'permissions'}
      <PermissionForm admin={editor.admin} key={editor.key} stale={stalePermissions} expired={!!editor.key && keyExpired(editor.key, now)}
        onclose={close} {onoutcome} />
    {:else if editor.kind === 'key' && (adminError || !issuingTo?.enabled || !knownPermissions(accountGrant(issuingTo)))}
      <Alert tone="warning" title="Administrator unavailable" live>
        <p>Return to the team to check the account before issuing a key.</p>
        <Button variant="outline" size="sm" class="mt-2" onclick={close}>Back to team</Button>
      </Alert>
    {:else}
      <KeyForm admin={issuingTo ?? null} onclose={close} {onoutcome} />
    {/if}
  {/key}
{/if}

<!-- Keep both pages and their expanded rows in place while editing. -->
<div class="@container/team space-y-6" hidden={Boolean(editor)}>
  {#if workspace.archived}
    <Alert tone="warning" title="Appointments paused">
      <p><strong class="font-semibold text-foreground">Reactivate the workspace</strong> to appoint administrators. You can still manage keys and revoke access.</p>
    </Alert>
  {/if}

  <div class="grid min-w-0 grid-cols-1 items-start gap-8 @min-[48rem]/team:grid-cols-2">
    <section aria-labelledby="team-admins" class="min-w-0 space-y-4">
      <div class="flex min-h-9 flex-wrap items-center justify-between gap-2">
        <h2 id="team-admins" tabindex="-1" class={heading}>Administrators</h2>
        {#if !workspace.archived}
          <Button size="sm" disabled={app.busy} onclick={() => open({kind: 'appoint'})}
            aria-label={appointmentDraft ? 'Resume administrator draft' : 'Appoint administrator'}>
            <UserPlus aria-hidden="true" /> {appointmentDraft ? 'Resume draft' : 'Appoint'}
          </Button>
        {/if}
      </div>
      {#if adminError}
        <Alert tone="destructive" title="Couldn’t load administrators" live>
          <p>{adminError}</p>
          {#if admins}<p>Showing the previous list.</p>{/if}
          <Button size="sm" class="mt-2" variant="outline" busy={app.working('team-retry')}
            onclick={() => turn(() => readAdmins(adminAfter), 'team-retry', 'team-admins')}><RefreshCw /> Retry administrators</Button>
        </Alert>
      {/if}
      {#if !admins}
        {#if adminLoading && !adminError}{@render loading('Loading administrators')}{/if}
      {:else if !admins.admins.length}
        <Empty art="squid" title="No administrators on this page" />
      {:else}
        <ul class="grid grid-cols-1 gap-1" aria-label="Administrators">
          {#each admins.admins as admin (admin.id)}
            {@const known = knownPermissions(accountGrant(admin))}
            {@const draft = hasDraftContent(app.peekFormDraft(`team-key:${workspace.id}:${admin.id}`))}
            <li class="min-w-0">
              <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
                <summary class={summary}>
                  <span aria-hidden="true" class="grid size-8 place-items-center rounded-full bg-foreground/10 text-xs font-semibold">{initials(admin.name)}</span>
                  <span class="min-w-0 space-y-1 text-sm [overflow-wrap:anywhere]">
                    <bdi class="block truncate font-semibold group-open:whitespace-normal">{admin.name}</bdi>
                    <span class="flex flex-wrap items-center gap-x-3 gap-y-1">
                      <Badge tone={admin.is_owner ? 'info' : 'neutral'}>{admin.is_owner ? 'Owner' : 'Administrator'}</Badge>
                      {#if !known}<Badge tone="warning">Permissions unavailable</Badge>
                      {:else if !admin.is_owner}<Badge>{permissionLabel(admin.permissions, false)}</Badge>{/if}
                      {#if !admin.enabled}<Badge tone="warning">Principal disabled</Badge>{/if}
                      {#if draft}<Badge>Key draft</Badge>{/if}
                    </span>
                  </span>
                  <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
                </summary>
                <div class="min-w-0 space-y-4 px-3 pt-1 pb-4 @min-[32rem]/team:pl-14">
                  <dl class="text-xs">
                    <dt class="mb-1 text-muted-foreground">Principal ID</dt>
                    <dd class="font-mono text-[11px] break-all select-all">{admin.id}</dd>
                    <dt class="mt-2 mb-1 text-muted-foreground">Account permissions</dt>
                    <dd>{admin.is_owner ? 'Full owner access' : known ? describePermissions(admin.permissions, false) : 'Refresh to verify permissions.'}</dd>
                  </dl>
                  <div class="-ml-3 flex flex-wrap items-center gap-1">
                    {#if admin.enabled && known}
                      <Button size="sm" variant="ghost" class="min-h-9" disabled={app.busy} onclick={() => open({kind: 'key', admin})}
                        aria-label={draft ? `Resume key draft for ${admin.name}` : `Issue key for ${admin.name}`}>
                        <KeyRound aria-hidden="true" /> {draft ? 'Resume key draft' : 'Issue key'}
                      </Button>
                    {/if}
                    {#if !admin.is_owner && known}
                      <Button size="sm" variant="ghost" class="min-h-9" disabled={app.busy} onclick={() => open({kind: 'permissions', admin})}
                        aria-label={`Edit permissions for administrator ${admin.name}`}>
                        <SlidersHorizontal aria-hidden="true" /> Edit permissions
                      </Button>
                    {/if}
                    {#if !admin.is_owner}
                      <Button size="sm" variant="ghost" class={danger} disabled={app.busy} busy={app.working(`revoke-admin:${admin.id}`)}
                        onclick={() => revokeAdmin(admin)} aria-label={`Revoke administrator ${admin.name}`}>Revoke administrator</Button>
                    {/if}
                  </div>
                </div>
              </details>
            </li>
          {/each}
        </ul>
      {/if}
      {#if admins}{@render pager('admins', adminAfter, admins.next_cursor, readAdmins)}{/if}
    </section>

    <section aria-labelledby="team-keys" class="min-w-0 space-y-4">
      <div class="flex min-h-9 items-center justify-between gap-2">
        <h2 id="team-keys" tabindex="-1" class={heading}>Workspace keys</h2>
        <Popover label="About workspace keys" class="max-h-[55dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
          triggerClass="grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
          {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
          {#snippet children()}
            <div class="space-y-3 text-sm leading-relaxed [&_strong]:font-semibold">
              <p>Expand an administrator to <strong>issue a key</strong>. Deliver it privately before revoking an older one.</p>
              <p>Match the <strong>principal ID</strong> to identify the account. A shared key can’t identify the person using it.</p>
              <p>Keys appear here without their secrets. An active role can’t restore an <strong>expired or revoked key</strong>.</p>
            </div>
          {/snippet}
        </Popover>
      </div>
      {#if keyError}
        <Alert tone="destructive" title="Couldn’t load workspace keys" live>
          <p>{keyError}</p>
          {#if keys}<p>Showing the previous list.</p>{/if}
          <Button size="sm" class="mt-2" variant="outline" busy={app.working('keys-retry')}
            onclick={() => turn(() => readKeys(keyAfter), 'keys-retry', 'team-keys')}><RefreshCw /> Retry keys</Button>
        </Alert>
      {/if}
      {#if !keys}
        {#if keyLoading && !keyError}{@render loading('Loading keys')}{/if}
      {:else if !keys.keys.length}
        <Empty art="key" title="No workspace keys on this page" />
      {:else}
        <ul class="grid grid-cols-1 gap-1" aria-label="Workspace keys">
          {#each keys.keys as key (key.id)}
            {@const admin = accounts.get(key.principal_id) ?? otherAccounts[key.principal_id]}
            {@const known = knownPermissions(key.permissions) && (!admin || knownPermissions(accountGrant(admin)))}
            {@const expired = keyExpired(key, now)}
            {@const active = !expired && key.revoked_at === null && key.role_active && admin?.enabled !== false}
            <li class="min-w-0">
              <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
                <summary class={summary}>
                  <span class="grid size-8 place-items-center rounded-lg bg-primary/[0.08] text-primary-ink">
                    <PixelArt icon="key" class="size-4" />
                  </span>
                  <span class="min-w-0 space-y-1 text-sm [overflow-wrap:anywhere]">
                    <bdi class="block truncate font-semibold group-open:whitespace-normal">{key.name}</bdi>
                    <span class="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                      {#if admin}
                        <bdi class="min-w-0 truncate group-open:whitespace-normal">{admin.name}</bdi>
                      {:else}
                        <span title={key.principal_id}>Principal <span class="font-mono text-[11px]">{key.principal_id.slice(0, 8)}…{key.principal_id.slice(-6)}</span></span>
                      {/if}
                      {#if known}<Badge>{permissionLabel(key.permissions, true)}</Badge>
                      {:else}<Badge tone="warning">Permissions unavailable</Badge>{/if}
                      {#if key.id === currentKey}<Badge tone="info">Current login key</Badge>{/if}
                      {#if key.revoked_at !== null}<Badge tone="destructive">Revoked</Badge>
                      {:else if expired}<Badge tone="warning">Expired</Badge>
                      {:else if !key.role_active}<Badge tone="warning">Role inactive</Badge>
                      {:else if admin?.enabled === false}<Badge tone="warning">Principal disabled</Badge>
                      {:else if key.expires_at !== null}<span>Expires {stamp(key.expires_at)}</span>
                      {:else}<span>No expiry</span>{/if}
                    </span>
                  </span>
                  <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
                </summary>
                <div class="min-w-0 space-y-4 px-3 pt-1 pb-4 @min-[32rem]/team:pl-14">
                  <dl id={`key-access-${key.id}`} tabindex="-1" class="space-y-2 text-xs outline-none [&_dt]:mb-1 [&_dt]:text-muted-foreground">
                    <div><dt>Key ID</dt><dd class="font-mono text-[11px] break-all select-all">{key.id}</dd></div>
                    <div><dt>Principal ID</dt><dd class="font-mono text-[11px] break-all select-all">{key.principal_id}</dd></div>
                    <div><dt>Workspace role</dt><dd>{key.role_active ? 'Active' : 'Inactive'}</dd></div>
                    <div><dt>Revocation</dt><dd>{key.revoked_at === null ? 'Not revoked' : stamp(key.revoked_at)}</dd></div>
                    <div><dt>Expiry</dt><dd>{key.expires_at === null ? 'No expiry' : stamp(key.expires_at)}</dd></div>
                    {#if !active}
                      <div><dt>Effective access</dt><dd>None</dd></div>
                    {:else if admin && known}
                      {#each effectiveDetails(key.permissions, accountGrant(admin), workspace.archived) as item (item.label)}
                        <div><dt>{item.label}</dt><dd>{item.value}</dd></div>
                      {/each}
                    {/if}
                  </dl>
                  {#if active && known && !admin}
                    <Button size="sm" variant="outline" disabled={app.busy} busy={app.working(`account:${key.principal_id}`)}
                      onclick={() => loadAccount(key)}>Show effective permissions</Button>
                  {:else if active && known && admin?.is_owner}
                    <p class="text-xs leading-5">{ownerAccess(key.permissions)}</p>
                  {/if}
                  {#if key.revoked_at === null && !expired}
                    {#if key.id === currentKey}
                      <p class="text-sm leading-relaxed">Your login key must stay unrestricted. Revoking it <strong class="font-semibold">signs you out</strong>. Keep another unrestricted owner key for recovery.</p>
                    {/if}
                    <div class="-ml-3 flex flex-wrap items-center gap-1">
                      {#if active && known && admin && key.id !== currentKey}
                        <Button size="sm" variant="ghost" class="min-h-9" disabled={app.busy} onclick={() => open({kind: 'permissions', admin, key})}
                          aria-label={`Edit permissions for key ${key.name}`}>
                          <SlidersHorizontal aria-hidden="true" /> Edit permissions
                        </Button>
                      {/if}
                      <Button size="sm" variant="ghost" class={danger} disabled={app.busy} busy={app.working(`revoke-key:${key.id}`)}
                        onclick={() => revokeKey(key)} aria-label={`Revoke key ${key.name}`}>Revoke key</Button>
                    </div>
                  {/if}
                </div>
              </details>
            </li>
          {/each}
        </ul>
      {/if}
      {#if keys}{@render pager('keys', keyAfter, keys.next_cursor, readKeys)}{/if}
    </section>
  </div>
</div>
