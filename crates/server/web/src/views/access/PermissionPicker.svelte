<script lang="ts">
  import {ChevronDown, LockKeyhole} from '@lucide/svelte';
  import {
    accountGrant, actionNames, effectivePermissions, ownerAccess, permissionIds, permissionGroups,
    permissionChoices, samePermissions, type Permissions,
  } from '../../lib/permissions';
  import type {Admin} from './actions';

  let {value, account = null, archived, onchange, editing = false}: {
    value: Permissions; account?: Admin | null; archived: boolean; onchange: (value: Permissions) => void; editing?: boolean;
  } = $props();

  const grant = $derived(account ? accountGrant(account) : null);
  const choices = $derived(permissionChoices(grant, !!account));
  const access = $derived(effectivePermissions(value, grant, archived));
  const hidden = $derived(permissionIds.filter(id => grant && !grant.includes(id) && !access.selected.includes(id)));
  const custom = $derived(!choices.some(choice => samePermissions(value, choice.ids)));
  const needsRole = $derived(access.effective.some(id => id === 'open_enrollment' || id === 'readmit_client')
    && !access.effective.some(id => id === 'invite_read' || id === 'invite_write'));

  function toggle(id: string, checked: boolean) {
    onchange(permissionIds.filter(action => action === id ? checked : access.selected.includes(action)));
  }
</script>

<fieldset class="@container/permissions min-w-0">
  <legend class="sr-only">{account ? 'Key permissions' : 'Administrator permissions'}</legend>
  <div class="grid min-w-0 gap-4 @min-[54rem]/permissions:grid-cols-[minmax(17rem,0.85fr)_minmax(0,1.75fr)] @min-[54rem]/permissions:gap-9">
    <div class="min-w-0 space-y-3">
      <p class="flex items-center justify-between gap-2 text-sm font-semibold">
        {editing ? 'Preset' : account ? 'Key permissions' : 'Administrator permissions'}
        {#if custom}<span class="text-xs font-medium text-muted-foreground">Custom</span>{/if}
      </p>
      <div class="grid grid-cols-2 gap-1.5 @min-[30rem]/permissions:@max-[54rem]/permissions:grid-cols-3">
        {#each choices as choice (choice.label)}
          <label class="flex min-w-0 cursor-pointer">
            <input class="peer sr-only" type="radio" name="permission-preset" value={choice.label}
              checked={samePermissions(value, choice.ids)} onchange={() => onchange(choice.ids)} />
            <span class="flex min-h-10 w-full items-center justify-center rounded-lg border px-2 py-1.5 text-center text-[13px] font-medium text-muted-foreground peer-[:not(:checked)]:hover:bg-muted/60 peer-checked:border-primary peer-checked:bg-primary peer-checked:text-primary-foreground peer-focus-visible:ring-2 peer-focus-visible:ring-ring peer-focus-visible:ring-offset-2">
              {choice.label}
            </span>
          </label>
        {/each}
      </div>
      <div class="space-y-2 text-[13px] leading-5 text-muted-foreground">
        {#if account}
          <p>{value === null ? 'This key follows the account’s permissions.' : 'This key can only use actions the account allows.'}</p>
          {#if account.is_owner}<p class="font-medium text-foreground">{ownerAccess(value)}</p>{/if}
        {:else if value === null}
          <p>Includes future administrator actions. Only the owner can manage the team and keys.</p>
        {:else if value.length === permissionIds.length}
          <p>Includes all current actions. Future actions stay off until you add them.</p>
        {/if}
        <p><strong class="font-medium text-foreground">Read access</strong> includes workspace content, clients, invitations and recovery details.</p>
        {#if access.blocked.length}
          <p class="text-warning-text">Previously selected actions can become available again if the account regains access. Uncheck them to remove them.</p>
        {/if}
        {#if needsRole}
          <p class="text-warning-text">Opening enrollment and readmitting clients also require an invitation role.</p>
        {/if}
      </div>
    </div>

    <details class="group min-w-0" open={editing}>
      <summary class="flex min-h-12 cursor-pointer list-none items-center justify-between gap-2 rounded-xl bg-muted/60 px-3 py-2 outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        <span class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <span class="text-sm font-semibold">Customize actions</span>
          <span aria-live="polite" class="text-xs text-muted-foreground tabular-nums">
            {access.effective.length} of {grant?.length ?? permissionIds.length} enabled
            {#if access.paused.length}<span class="ml-2">{access.paused.length} paused while archived</span>{/if}
          </span>
        </span>
        <ChevronDown aria-hidden="true" class="size-4 shrink-0 text-muted-foreground group-open:rotate-180" />
      </summary>
      <div class="grid gap-4 pt-4 @min-[34rem]/permissions:grid-cols-2 @min-[34rem]/permissions:gap-x-5">
        {#each permissionGroups as group (group.label)}
          {@const actions = group.actions.filter(([id]) => !hidden.includes(id))}
          {#if actions.length}
            <fieldset class="min-w-0">
              <legend class="mb-1 px-2 text-sm font-semibold">{group.label}</legend>
              {#each actions as [id, label] (id)}
                <label class="flex min-h-9 cursor-pointer items-center gap-2.5 rounded-md px-2 py-1 text-sm hover:bg-muted/60">
                  <input type="checkbox" value={id} checked={access.selected.includes(id)}
                    onchange={event => toggle(id, event.currentTarget.checked)}
                    class="size-4 shrink-0 cursor-pointer accent-primary focus-visible:ring-2 focus-visible:ring-ring" />
                  <span>
                    {label}
                    {#if access.blocked.includes(id)}
                      <span class="block text-xs text-warning-text">Blocked by account</span>
                    {:else if access.paused.includes(id)}
                      <span class="block text-xs text-muted-foreground">Paused while archived</span>
                    {/if}
                  </span>
                </label>
              {/each}
            </fieldset>
          {/if}
        {/each}
      </div>
      {#if hidden.length}
        <details class="mt-3 text-[13px] leading-5 text-muted-foreground">
          <summary class="flex w-fit cursor-pointer list-none items-center gap-2 rounded-md px-2 py-2 hover:text-foreground">
            <LockKeyhole class="size-3.5" aria-hidden="true" /> {hidden.length} unavailable on this account
          </summary>
          <p class="px-2 pt-1">{actionNames(hidden)}</p>
        </details>
      {/if}
    </details>
  </div>
</fieldset>
