<script lang="ts">
  // The server's preview supplies the exact ID and lifecycle revision.
  // Starting a deletion and tracking a previous request are separate actions.
  import {ChevronDown, History, Trash2} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {canDeleteWorkspace} from '../../lib/model.js';
  import type {Session, Workspace} from '../../lib/types';
  import DeletionLookup from './DeletionLookup.svelte';
  import SettingRow from './SettingRow.svelte';
  import type {SettingsState} from './state.svelte';

  const app = mountedView(panelApp);

  let {ctl, workspace, session}: {ctl: SettingsState; workspace: Workspace; session: Session} = $props();

  const deletable = $derived(canDeleteWorkspace(session, workspace));
  let typed: HTMLInputElement | null = $state(null);
  $effect(() => { if (ctl.preview && typed && !app.working('deletion-prepare')) typed.focus(); });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (deletable) void app.run(() => ctl.submitDeletion(), 'deletion-start');
  }
</script>

<SettingRow icon={Trash2} title="Permanent workspace deletion" destructive>
  {#snippet description()}
    {#if deletable}
      Remove all entries, archives, revision history, guidance and status messages. <strong>This cannot be undone.</strong>
    {:else}
      <strong>Archive this workspace</strong> first. Deleting its content and history cannot be undone.
    {/if}
  {/snippet}
  {#snippet action()}
    {#if deletable && !ctl.preview}
      <div class="min-w-0 [&>button]:h-auto [&>button]:max-w-full [&>button]:py-2 [&>button]:whitespace-normal">
        <Button variant="destructive" size="sm" class="min-h-9" disabled={ctl.frozen || app.busy} busy={app.working('deletion-prepare')}
          onclick={() => app.run(() => ctl.prepareDeletion(), 'deletion-prepare')}>Prepare permanent deletion</Button>
      </div>
    {/if}
  {/snippet}
  {#if ctl.preview}
    {@const preview = ctl.preview}
    <div class="space-y-2">
      <p>Deleting <strong class="font-semibold"><bdi>{preview.name}</bdi></strong> ends access immediately. Cleanup can take hours.</p>
      <p class="text-muted-foreground">Shared client identities, access to other workspaces and minimal deletion and security records remain. Backups follow a separate policy.</p>
    </div>
    <Alert tone="warning" title="Save the receipt">
      Workspace keys and browser sessions lose access when deletion starts. An <strong class="font-semibold text-foreground">instance admin</strong> can check completion or investigate a missing response.
    </Alert>
    <form class="space-y-4" onsubmit={submit} oninput={() => ctl.deletionDraft()} onchange={() => ctl.deletionDraft()}>
      <Field id="deletion-confirm-id" label="Type the exact workspace UUID" class="max-w-lg">
        <code id="deletion-workspace-id" class="font-mono text-[13px] break-all">{preview.workspace_id}</code>
        <Input id="deletion-confirm-id" bind:ref={typed} required autocomplete="off" spellcheck={false}
          aria-describedby="deletion-workspace-id" class="font-mono" disabled={app.busy} bind:value={ctl.deletion.typed} />
      </Field>
      <label class="flex items-start gap-3">
        <input type="checkbox" required class="mt-1 size-4 shrink-0 accent-destructive" disabled={app.busy} bind:checked={ctl.deletion.confirmed} />
        <span>I confirm <strong class="font-semibold">permanent deletion</strong> of this archived workspace, its contents and history.</span>
      </label>
      <div class="flex flex-wrap gap-2 [&>button]:h-auto [&>button]:min-h-9 [&>button]:max-w-full [&>button]:py-2 [&>button]:whitespace-normal">
        <Button type="submit" variant="destructive" disabled={app.busy || !deletable} busy={app.working('deletion-start')}>Permanently delete workspace</Button>
        <Button variant="ghost" disabled={app.busy} busy={app.working('deletion-cancel')}
          onclick={() => app.run(() => ctl.cancelDeletion(), 'deletion-cancel')}>Cancel deletion preparation</Button>
      </div>
    </form>
  {/if}
</SettingRow>

{#if session.identity.scope.kind === 'instance' && !ctl.preview}
  <details class="group">
    <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded-md text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
      <History class="size-4" aria-hidden="true" /> Check deletion status <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
    </summary>
    <div class="mt-3"><DeletionLookup /></div>
  </details>
{/if}
