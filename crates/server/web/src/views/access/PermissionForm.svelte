<script lang="ts">
  import {onMount, untrack} from 'svelte';
  import {ArrowLeft} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {accountGrant, describePermissions, effectiveDetails, ownerAccess, samePermissions, type Permissions} from '../../lib/permissions';
  import {changePermissions, type Admin, type Report, type WorkspaceKey} from './actions';
  import PermissionPicker from './PermissionPicker.svelte';

  const app = mountedView(panelApp);
  let {admin, key, expired, stale, onclose, onoutcome}: {
    admin: Admin; key?: WorkspaceKey; expired: boolean; stale: boolean; onclose: () => void; onoutcome: Report;
  } = $props();

  const target = $derived(key ?? admin);
  let permissions = $state.raw<Permissions>(untrack(() => target.permissions));
  const changed = $derived(!samePermissions(target.permissions, permissions));
  const workspace = $derived(app.workspace!);
  const review = $derived([
    {label: 'Before', value: describePermissions(target.permissions, !!key)},
    {label: 'After', value: describePermissions(permissions, !!key)},
  ]);
  let heading: HTMLHeadingElement | undefined = $state();
  onMount(() => heading?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!changed || stale || expired) return;
    void app.run(() => changePermissions(app, onoutcome, admin, key, permissions, () => app.confirmAction({
      title: key ? 'Change key permissions?' : 'Change administrator permissions?',
      confirm: 'Save permissions',
      body: key ? admin.is_owner ? ownerAccess(permissions) : 'Only this key changes. The account still limits its access.'
        : 'This changes access for every key belonging to this administrator. Existing key limits stay in place.',
      details: [
        {label: 'Workspace', value: workspace.name},
        {label: key ? 'Key' : 'Administrator', value: target.name},
        {label: key ? 'Key ID' : 'Principal ID', value: target.id, identifier: true},
        ...review,
        ...(key ? effectiveDetails(permissions, accountGrant(admin), workspace.archived) : []),
      ],
    })), 'edit-permissions');
  }
</script>

<section class="max-w-6xl space-y-4 [overflow-wrap:anywhere]" aria-labelledby="permissions-title">
  <div class="space-y-2">
    <Button variant="ghost" size="sm" class="-ml-3 text-muted-foreground" disabled={app.busy} onclick={onclose}>
      <ArrowLeft aria-hidden="true" /> Back to team
    </Button>
    <h2 id="permissions-title" bind:this={heading} tabindex="-1" class="scroll-mt-20 text-lg font-semibold tracking-tight outline-none">
      Edit {key ? 'key' : 'administrator'} permissions
    </h2>
    <p class="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-sm"><strong class="font-semibold"><bdi>{target.name}</bdi></strong>
      {#if key}<span class="text-muted-foreground"><bdi>{admin.name}</bdi> {admin.is_owner ? '(Owner)' : ''}</span>{/if}
    </p>
    <p class="font-mono text-xs break-all text-muted-foreground select-all">{target.id}</p>
    {#if !admin.enabled}<p class="text-sm text-warning-text">This account is disabled. The preview applies once it’s enabled.</p>{/if}
  </div>
  <form class="grid min-w-0 grid-cols-1 gap-4" onsubmit={submit}>
    <fieldset class="contents" disabled={app.busy || stale || expired}>
      <PermissionPicker editing value={permissions} account={key ? admin : null} archived={workspace.archived}
        onchange={next => permissions = next} />
    </fieldset>
    {#if expired}
      <p role="status" class="text-sm text-warning-text">This key has expired. Its permissions can no longer change.</p>
    {:else if stale}
      <p role="status" class="text-sm text-warning-text">The latest team list no longer matches this preview. Return to the team and reopen the account or key to review current access.</p>
    {/if}
    {#if changed}
      <dl class="grid grid-cols-1 gap-3 rounded-xl bg-muted/60 p-3 text-sm @min-[28rem]:grid-cols-2">
        {#each review as item (item.label)}
          <div><dt class="mb-1 text-xs text-muted-foreground">{item.label}</dt><dd>{item.value}</dd></div>
        {/each}
      </dl>
    {/if}
    <div class="flex flex-wrap items-center gap-2">
      <Button type="submit" disabled={!changed || stale || expired || app.busy} busy={app.working('edit-permissions')}>Review changes</Button>
      <Button variant="ghost" disabled={app.busy} onclick={onclose}>Cancel</Button>
    </div>
  </form>
</section>
