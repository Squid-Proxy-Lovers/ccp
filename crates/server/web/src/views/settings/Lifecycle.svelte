<script lang="ts">
  import {Archive, ArchiveRestore, LockKeyhole} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {canChangeLifecycle} from '../../lib/model.js';
  import type {Session, Workspace} from '../../lib/types';
  import SettingRow from './SettingRow.svelte';
  import type {SettingsState} from './state.svelte';

  const app = mountedView(panelApp);

  let {ctl, workspace, session}: {ctl: SettingsState; workspace: Workspace; session: Session} = $props();
  const allowed = $derived(canChangeLifecycle(session, workspace));
</script>

<SettingRow icon={workspace.archived ? ArchiveRestore : Archive} title="Workspace access">
  {#snippet description()}
    {#if workspace.archived}
      Context is <strong>read-only</strong>. Reactivating resumes writes, enrollment and any paused cleanup timers.
    {:else}
      Archiving keeps context readable and pauses writes, enrollment and timed cleanup.
    {/if}
  {/snippet}
  {#snippet action()}
    {#if allowed}
      <Button variant={workspace.archived ? 'default' : 'outline'} size="sm" class="min-h-9"
        disabled={ctl.frozen || app.busy} busy={app.working('lifecycle')}
        onclick={() => app.run(() => ctl.toggleLifecycle(), 'lifecycle')}>
        {workspace.archived ? 'Reactivate workspace' : 'Archive workspace'}
      </Button>
    {:else}
      <span class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        <LockKeyhole class="size-3.5" aria-hidden="true" />
        {session.identity.scope.role === 'owner' ? 'Unrestricted owner key required' : 'Owner or instance admin only'}
      </span>
    {/if}
  {/snippet}
  {#if ctl.lifecycleAck}
    <Alert tone="success" title="Workspace change confirmed" live>{ctl.lifecycleAck}</Alert>
  {/if}
  {#if ctl.lifecycleNote}<p role="status">{ctl.lifecycleNote}</p>{/if}
</SettingRow>
