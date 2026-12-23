<script lang="ts">
  import {Check, MessageSquare, Pencil, Plus, Trash2, Users} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import {app as panel} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {byteSize, endpoint, type Board, type Directory, type Group, type Changed} from './model';

  let {board, directory, frozen, editing = $bindable(false), broadcast, refresh}: {
    board: Board; directory: Directory; frozen: boolean; editing: boolean;
    broadcast: (group: Group) => void; refresh: () => Promise<void>;
  } = $props();
  const app = mountedView(panel);
  let original = $state.raw<Group | null>(null);
  let name = $state('');
  let members = $state<string[]>([]);
  let failure = $state('');
  let retry = $state.raw<{workspace_id: string; command: Record<string, unknown>} | null>(null);
  const stale = $derived(original && board.groups.find(g => g.id === original?.id)?.revision !== original.revision);
  const disabled = $derived(frozen || app.busy || !!retry);
  const valid = $derived(name.trim().length > 0 && byteSize(name.trim()) <= 64 && members.length <= 128);
  const missing = $derived(members.filter(member => !directory.agents.some(a => a.name === member)));

  function edit(group: Group | null) {
    original = group;
    name = group?.name ?? '';
    members = group?.members.slice() ?? [];
    editing = true;
  }
  function cancel() {
    editing = false; retry = null; failure = ''; app.clean();
  }
  $effect(() => {
    if (!editing || retry) return;
    if (name !== (original?.name ?? '') || members.join(',') !== (original?.members.join(',') ?? '')) {
      app.setDraft(JSON.stringify({name, members}));
    } else app.clean();
  });

  function submit(remove = false) {
    if (app.busy || frozen || (!retry && ((!remove && !valid) || stale))) return;
    const identity = original ? {id: original.id, revision: original.revision} : {};
    const command = {
      operation_id: crypto.randomUUID(), ...identity,
      ...(remove ? {action: 'group_delete'} : {action: original ? 'group_update' : 'group_create', name: name.trim(), members: members.slice()}),
    };
    const request = retry ?? {workspace_id: app.workspace!.id, command};
    void app.run(async () => {
      if (remove && !retry && !await app.confirmAction({
        title: 'Delete group?', body: 'Remove ' + original?.name + ' and its membership list from this workspace? The agents keep their workspace access.',
        confirm: 'Delete group', destructive: true,
      })) return;
      app.setDraft(JSON.stringify(request));
      try {
        const response = await app.request<Changed>(endpoint, request);
        if (response.result !== 'changed' || !response.id) throw new Error('Missing group receipt.');
      } catch (e) {
        const error = e as Error & {status?: number};
        if ([400, 404, 409].includes(error.status ?? 0)) {
          failure = 'The server refused the change. Check the name, current members and latest group revision.';
          await refresh();
        } else {
          retry = request;
          failure = error.message + ' Retry uses the original group request.';
        }
        return;
      }
      app.notice(request.command.action === 'group_delete' ? 'Group deleted.' : 'Group saved.', 'success');
      cancel();
      await refresh();
    }, 'group-write');
  }
</script>

<div class="space-y-4">
  <div class="flex flex-wrap items-start justify-between gap-3">
    <div class="space-y-1">
      <h2 class="font-semibold">{editing ? (original ? 'Edit group' : 'New group') : 'Agent groups'}</h2>
      <p class="max-w-2xl text-sm text-muted-foreground">Group agents for assignments and broadcasts. Membership can overlap and does not change workspace access or visibility.</p>
    </div>
    {#if !editing && !frozen}
      <Button size="sm" disabled={app.busy || board.groups.length >= 64} onclick={() => edit(null)}><Plus /> New group</Button>
    {/if}
  </div>
  {#if editing}
    <section class="max-w-3xl space-y-5 rounded-xl border bg-card p-5 shadow-xs">
      {#if stale}<Alert tone="warning" live>Group membership changed while you were editing. Reopen the group to review the latest roster.</Alert>{/if}
      <Field id="group-name" label="Group name" hint="Use a unique name of up to 64 bytes." error={byteSize(name.trim()) > 64 ? 'Name exceeds 64 bytes.' : ''}>
        <Input id="group-name" placeholder="Reviewers" bind:value={name} disabled={disabled} />
      </Field>
      <fieldset class="space-y-2">
        <legend class="text-sm font-medium">Members · {members.length} / 128</legend>
        <div class="max-h-72 divide-y overflow-y-auto rounded-lg border">
          {#each directory.agents as agent (agent.name)}
            <label class="flex cursor-pointer items-center gap-3 px-3 py-2.5 text-sm hover:bg-muted">
              <input type="checkbox" value={agent.name} bind:group={members} disabled={disabled || (members.length >= 128 && !members.includes(agent.name))} />
              <bdi class="min-w-0 break-all font-medium">{agent.name}</bdi>
              <span class="ml-auto text-xs capitalize text-muted-foreground">{agent.state}</span>
            </label>
          {:else}
            <p class="p-3 text-sm text-muted-foreground">No agents registered yet.</p>
          {/each}
          {#each missing as member}
            <div class="flex items-center justify-between gap-2 p-3 text-sm">
              <span class="break-all">{member} · unavailable</span>
              <Button variant="outline" size="sm" disabled={disabled} onclick={() => members = members.filter(m => m !== member)}>Remove</Button>
            </div>
          {/each}
        </div>
      </fieldset>
      {#if failure}<Alert tone="destructive" live>{failure}</Alert>{/if}
      <div class="flex flex-wrap items-center gap-2">
        {#if original && !retry}
          <Button variant="ghost" class="text-destructive" size="sm" disabled={disabled || !!stale} onclick={() => submit(true)}><Trash2 /> Delete group</Button>
        {/if}
        <Button class="ml-auto" variant="outline" size="sm" disabled={app.busy} onclick={cancel}>{retry ? 'Discard retry' : 'Cancel'}</Button>
        <Button size="sm" disabled={app.busy || frozen || (!retry && (!valid || !!stale))} busy={app.working('group-write')} onclick={() => submit()}>
          <Check /> {retry ? 'Retry ' + (retry.command.action === 'group_delete' ? 'deletion' : 'save') : original ? 'Save group' : 'Create group'}
        </Button>
      </div>
    </section>
  {:else if !board.groups.length}
    <Empty icon={Users} title="No groups yet" description="Create a group to send a message to a subset of agents or route tasks to its members." />
  {:else}
    <div class="grid gap-4 md:grid-cols-2">
      {#each board.groups as group (group.id)}
        {@const online = directory.agents.filter(a => a.state !== 'offline' && group.members.includes(a.name)).length}
        <section class="flex min-w-0 flex-col gap-4 rounded-xl border bg-card p-5 shadow-xs">
          <div class="flex items-start gap-3">
            <Users class="mt-1 size-4 shrink-0 text-muted-foreground" />
            <div class="min-w-0 flex-1">
              <h3 class="break-all text-[15px] font-semibold"><bdi>{group.name}</bdi></h3>
              <p class="text-xs text-muted-foreground">{online} of {group.members.length} connected · {board.tasks.filter(t => t.group_id === group.id && t.state !== 'completed').length} open tasks</p>
            </div>
          </div>
          <div class="flex flex-wrap gap-2">
            {#each group.members as member}<bdi class="break-all rounded-md bg-muted px-2 py-1 text-xs">{member}</bdi>
            {:else}<p class="text-sm text-muted-foreground">No members yet.</p>{/each}
          </div>
          {#if !frozen}
            <div class="mt-auto flex flex-wrap gap-2 border-t pt-3">
              <Button size="sm" variant="outline" disabled={app.busy} onclick={() => edit(group)}><Pencil /> Edit group</Button>
              <Button size="sm" variant="outline" disabled={app.busy || !group.members.length} onclick={() => broadcast(group)}><MessageSquare /> Message group</Button>
            </div>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
</div>
