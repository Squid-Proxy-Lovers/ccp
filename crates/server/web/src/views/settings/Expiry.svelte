<script lang="ts">
  import {CalendarClock} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import {app as panel} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {archiveTime} from '../../lib/archiveTime.js';
  import {stamp} from '../../lib/notify.svelte';
  import type {Workspace} from '../../lib/types';
  import type {SettingsState} from './state.svelte';

  let {workspace, allowed, ctl}: {workspace: Workspace; allowed: boolean; ctl: SettingsState} = $props();
  const app = mountedView(panel);
  let input = $state('');
  let error = $state('');

  async function change(clear: boolean) {
    if (app.locked || !app.mayLeave() || !allowed || ctl.frozen) return;
    const previous = workspace.archive_at ?? null;
    const at = clear ? null : archiveTime(input);
    if (at === previous || (!clear && !at)) throw new Error('Choose a different future archive time.');
    const request = {workspace_id: workspace.id, expected_archive_at: previous, archive_at: at};
    if (!await app.confirmAction({
      title: clear ? 'Remove automatic archive?' : 'Schedule automatic archive?',
      body: at ? workspace.name + ' will become read-only on ' + new Date(at * 1000).toLocaleString() + '. The workspace and owner key will be retained.'
        : workspace.name + ' will stay active until it is manually archived or a new schedule is set.',
      confirm: clear ? 'Remove schedule' : 'Save schedule',
    })) return;
    let acknowledged = false;
    error = '';
    try {
      const response = await app.request<{completed:boolean}>('/api/v1/admin/workspaces/expiry', request);
      if (response?.completed !== true) throw new Error('The archive schedule could not be verified.');
      acknowledged = true;
      input = '';
      await ctl.refresh();
      app.notice(clear ? 'Automatic archive removed.' : 'Archive schedule saved.', 'success');
    } catch (e) {
      ctl.frozen = true;
      error = (acknowledged ? 'Schedule change confirmed. ' : 'Check the current schedule before trying again. ') + (e as Error).message + ' Use Refresh to read the latest state.';
    }
  }
</script>

<div class="space-y-3 border-y py-4">
  <h3 class="flex items-center gap-2 text-sm font-medium"><CalendarClock class="size-4" /> Automatic archive</h3>
  <p class="text-sm text-muted-foreground">{workspace.archive_at ? 'Scheduled for ' + stamp(workspace.archive_at) + ' local time.' : 'No archive scheduled.'}{allowed ? ' You can archive early below.' : ''}</p>
  {#if allowed}
    <div class="flex flex-wrap items-end gap-2">
      <Field id="archive-date" label="Archive at (local time)">
        <Input type="datetime-local" id="archive-date" step="1" bind:value={input} disabled={ctl.frozen || app.busy} />
      </Field>
      <Button variant="outline" disabled={ctl.frozen || app.busy || !input} onclick={() => app.run(() => change(false), 'schedule')}>
        {workspace.archive_at ? 'Change schedule' : 'Schedule archive'}
      </Button>
      {#if workspace.archive_at}
        <Button variant="ghost" disabled={ctl.frozen || app.busy} onclick={() => app.run(() => change(true), 'schedule')}>Remove schedule</Button>
      {/if}
    </div>
    {#if error && ctl.frozen}<Alert tone="warning" live>{error}</Alert>{/if}
  {/if}
</div>
