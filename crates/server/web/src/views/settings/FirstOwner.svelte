<script lang="ts">
  import {tick} from 'svelte';
  import {UserPlus} from '@lucide/svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import type {Workspace} from '../../lib/types';
  import {hasDraftContent} from '../../lib/drafts.js';
  import {stamp} from '../../lib/notify.svelte';
  import {ownerProvisioning} from '../../lib/workspaceCreate.js';
  import Button from '../../lib/ui/Button.svelte';
  import Secret from '../../lib/ui/Secret.svelte';
  import OwnerFields from '../OwnerFields.svelte';
  import SettingRow from './SettingRow.svelte';

  const app = mountedView(panelApp);
  let {workspace, frozen}: {workspace: Workspace; frozen: boolean} = $props();
  // The shell remounts this view on workspace change. Acquiring a draft writes
  // to the shared store, so do it at initialization, never in a derived value.
  const key = 'first-owner:' + app.workspace!.id;
  let draft = $state.raw(app.formDraft(key));
  const unowned = $derived(app.inspection?.workspace.id === workspace.id && app.inspection.owner_id === null);
  let editing = $state(false);
  const blocked = $derived(frozen || app.busy || !!app.createdWorkspace || app.dirty || !!app.pending);

  async function toggle() {
    editing = !editing;
    await tick();
    app.effect(() => document.getElementById(editing ? 'first-identity' : 'first-open')?.focus());
  }

  function appoint(event: SubmitEvent) {
    event.preventDefault();
    if (blocked || !unowned) return;
    const submitted = draft;
    void app.run(async () => {
      const {owner, key_expires_at: expires} = ownerProvisioning(submitted.owner ?? '', submitted);
      const ok = await app.confirmAction({
        title: 'Appoint the first owner?',
        body: 'This assigns ownership once. Save the new owner key before leaving.',
        details: [
          {label: 'Workspace', value: workspace.name},
          {label: owner.kind === 'existing' ? 'Principal ID' : 'New identity', value: owner.principal_id ?? owner.name},
          {label: 'Key expiry', value: expires === null ? 'No expiry' : stamp(expires)},
        ],
        confirm: 'Appoint owner',
      });
      if (!ok || !app.mayLeave()) return;
      const result = await app.createWorkspace(workspace.name, submitted.owner ?? '', key, submitted, workspace.id);
      if (result) draft = app.formDraft(key);
      editing = false;
    }, key);
  }
</script>

{#if app.createdWorkspace?.workspace_id === workspace.id}
  <Secret title={'Owner key for ' + workspace.name} value={app.createdWorkspace.owner_key}
    ondismiss={() => { app.createdWorkspace = null; }} />
{:else if unowned}
  <SettingRow icon={UserPlus} title="First owner">
    {#snippet description()}
      {app.createdWorkspace ? 'Save and dismiss the previous key in Workspaces first.' : 'This workspace has no owner. Appoint one to manage its team and keys.'}
    {/snippet}
    {#snippet action()}
      <Button id="first-open" variant="outline" aria-expanded={editing} disabled={blocked} onclick={toggle}>
        {editing ? 'Close' : hasDraftContent(draft) ? 'Resume appointment' : 'Appoint first owner'}
      </Button>
    {/snippet}
    {#if editing}
      <form class="grid min-w-0 gap-4 @min-[36rem]:grid-cols-2" onsubmit={appoint}>
        <OwnerFields {draft} frozen={blocked} prefix="first" />
        <div class="col-span-full flex flex-wrap gap-2">
          <Button type="submit" disabled={blocked} busy={app.working(key)}>Review appointment</Button>
          {#if hasDraftContent(draft)}
            <Button variant="ghost" disabled={blocked} onclick={() => app.run(async () => {
              if (await app.confirmAction({title: 'Discard appointment draft?', body: 'No owner will be appointed.', confirm: 'Discard draft', destructive: true})) {
                app.dropFormDraft(key);
                draft = app.formDraft(key);
                await toggle();
              }
            }, 'discard-first-owner')}>Discard draft</Button>
          {/if}
        </div>
      </form>
    {/if}
  </SettingRow>
{:else if hasDraftContent(draft)}
  <div class="flex flex-wrap items-center justify-between gap-3 text-sm">
    <p class="text-warning-text">{app.inspection ? 'An owner is already assigned.' : 'Refresh to check ownership.'} Your appointment draft is still here.</p>
    <Button size="sm" variant="outline" disabled={app.busy} onclick={() => {
      app.dropFormDraft(key);
      draft = app.formDraft(key);
      editing = false;
    }}>Discard appointment draft</Button>
  </div>
{/if}
