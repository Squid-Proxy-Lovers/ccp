<script lang="ts">
  import {untrack} from 'svelte';
  import {Send} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {app as panel} from '../../lib/app.svelte';
  import {endpoint, byteSize, type Changed, type Recipient, type Board} from './model';
  const app = mountedView(panel);
  const workspace = app.workspace!;
  let {selected, board, refresh, dismiss, initial = ''}: {
    selected: Recipient; board: Board | null; refresh: () => Promise<void>; dismiss: () => void; initial?: string;
  } = $props();
  const frozen = $derived(Boolean(app.workspace?.archived));
  let body = $state(untrack(() => initial));
  let failed = $state('');
  let retry = $state('');
  const bytes = $derived(byteSize(body));
  const targetGroup = $derived(selected.kind === 'broadcast' ? selected.group : undefined);
  const changed = $derived(targetGroup && board?.groups.find(g => g.id === targetGroup?.id)?.revision !== targetGroup.revision);

  function close() {
    app.clean(); dismiss();
  }
  function send() {
    if (!body.trim() || bytes > 4096 || app.busy || frozen || (changed && !retry)) return;
    const operation_id = retry || crypto.randomUUID();
    const recipient = selected;
    const command = recipient.kind === 'direct' ? {action: 'send', to: recipient.name, body, operation_id}
      : {action: 'broadcast', body, operation_id, ...(recipient.group ? {group_id: recipient.group.id} : {})};
    const request = {workspace_id: workspace.id, command};
    void app.run(async () => {
      if (recipient.kind === 'broadcast' && !retry && !await app.confirmAction({
        title: 'Send broadcast?', confirm: 'Send broadcast',
        body: 'Queue this message for all eligible agents in ' + (recipient.group ? 'the group “' + recipient.group.name + '”' : 'this workspace') + ', including offline agents? The recipient list is determined at delivery.',
      })) return;
      app.setDraft(JSON.stringify(request));
      try {
        const receipt = await app.request<Changed | {result:'sent'; message_id:string; acknowledged:boolean}>(endpoint, request);
        if (recipient.kind === 'broadcast' ? receipt.result !== 'changed' || !receipt.id : receipt.result !== 'sent' || !receipt.message_id) throw new Error('Missing delivery receipt.');
        const notice = recipient.kind === 'broadcast' ? 'Broadcast queued.' :
          receipt.result === 'sent' && receipt.acknowledged ? recipient.name + ' already acknowledged this message.' : 'Message queued for ' + recipient.name + '.';
        close();
        app.notice(notice, 'success');
        await refresh();
      } catch (e) {
        retry = operation_id;
        failed = (e as Error).message + ' Retry sends the same message with its original ID.';
      }
    }, 'agent-send');
  }
</script>

    <section class="space-y-3 rounded-xl border bg-card p-5 shadow-xs">
      <label class="break-all text-sm font-semibold" for="agent-body">
        {selected.kind === 'direct' ? 'Message to ' + selected.name : targetGroup ? 'Message group · ' + targetGroup.name : 'Broadcast to all agents'}
      </label>
      {#if selected.kind === 'broadcast'}
        <p class="text-xs text-muted-foreground [overflow-wrap:anywhere]">
          {targetGroup ? 'Members · ' + targetGroup.members.join(', ') : 'All eligible agents in ' + workspace.name + ', including offline agents.'}
        </p>
      {/if}
      <Textarea id="agent-body" class="mt-2" placeholder="Write a message…" bind:value={body} readonly={!!retry || app.busy || frozen}
        oninput={event => { const text = event.currentTarget.value; if (text) app.setDraft(text); else app.clean(); }} />
      {#if changed && !retry}<Alert tone="warning">The group changed. Review the current roster before composing again.</Alert>{/if}
      {#if failed}<p role="alert" class="text-sm text-destructive">{failed}</p>{/if}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p class="text-xs text-muted-foreground">Sent as administrator · <span class:text-destructive={bytes > 4096}>{bytes} / 4096 bytes</span></p>
        <div class="flex gap-2">
          <Button size="sm" variant="outline" disabled={app.busy} onclick={close}>{retry ? 'Discard retry' : 'Cancel'}</Button>
          <Button size="sm" busy={app.working('agent-send')} disabled={!body.trim() || bytes > 4096 || app.busy || frozen || (!!changed && !retry)} onclick={send}><Send /> {retry ? 'Retry' : selected.kind === 'direct' ? 'Send message' : 'Send broadcast'}</Button>
        </div>
      </div>
    </section>
