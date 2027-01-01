<script lang="ts">
  import {ChevronDown} from '@lucide/svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import CopyValue from './CopyValue.svelte';
  import {permissionGroups} from '../lib/permissions';
  import type {Session} from '../lib/types';
  import {stamp} from '../lib/notify.svelte';

  let {open = $bindable(false), session}: {open?: boolean; session: Session} = $props();
  const user = $derived(session.identity);
  const permissions = $derived(user.permissions);
</script>

<Dialog bind:open title="Account details" description={session.discord?.name || user.principal_name}>
  <dl class="grid min-w-0 gap-3 text-sm">
    {#each ([['Principal ID', user.principal_id], ['Key ID', user.key_id], ['Instance ID', session.instance_id]] as const).filter(([label]) => !session.discord?.member || label !== 'Key ID') as [label, value]}
      <div class="grid min-w-0 items-center gap-x-3 sm:grid-cols-[7rem_minmax(0,1fr)]">
        <dt class="text-muted-foreground">{label}</dt>
        <dd class="min-w-0"><CopyValue {label} {value} /></dd>
      </div>
    {/each}
    <div class="flex flex-wrap gap-x-3">
      <dt class="w-28 text-muted-foreground">{session.idle_timeout_seconds ? 'Idle sign-out' : 'Session ends'}</dt>
      <dd><time datetime={new Date(session.expires_at * 1000).toISOString()}>{stamp(session.expires_at)}</time></dd>
    </div>
  </dl>
  {#if permissions}
    <section class="grid gap-1 text-sm">
      <h3 class="mb-1 font-semibold">Current workspace permissions</h3>
      {#if !permissions.length}
        <p>Read only</p>
      {:else}
        {#each permissionGroups as group}
          {@const granted = group.actions.filter(([key]) => permissions?.includes(key))}
          {#if granted.length}
            <details class="group" open={permissions.length <= 5}>
              <summary class="flex min-h-10 cursor-pointer list-none items-center gap-2 rounded-md font-medium focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
                {group.label}
                <span class="ml-auto font-normal text-muted-foreground tabular-nums">{granted.length} of {group.actions.length}</span>
                <ChevronDown aria-hidden="true" class="size-4 text-muted-foreground group-open:rotate-180" />
              </summary>
              <ul class="grid gap-x-4 gap-y-1.5 pb-3 text-muted-foreground sm:grid-cols-2">
                {#each granted as [key, name] (key)}<li>{name}</li>{/each}
              </ul>
            </details>
          {/if}
        {/each}
      {/if}
      {#if user.scope.role === 'owner'}
        <p class={user.key_restricted ? 'text-warning-text' : 'text-muted-foreground'}>
          {user.key_restricted ? 'Owner tools are restricted for this session.' : 'You also have owner tools.'}
        </p>
      {/if}
    </section>
  {/if}
</Dialog>
