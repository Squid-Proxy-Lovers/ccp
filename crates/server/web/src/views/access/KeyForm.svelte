<script lang="ts">
  // Appoint an administrator (new principal or existing UUID) with a first key,
  // or issue an additional key for an existing administrator.
  import {onMount} from 'svelte';
  import {ArrowLeft, KeyRound, UserPlus} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {formFrozen} from '../../lib/identitySwitch.js';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {keyExpiry, principalIdentity} from '../../lib/model.js';
  import {accountGrant, describePermissions, effectiveDetails, ownerAccess, type Permissions} from '../../lib/permissions';
  import {changeSecurity, FormDraft, type Admin, type Report} from './actions';
  import PermissionPicker from './PermissionPicker.svelte';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {admin = null, onclose, onoutcome}: {admin?: Admin | null; onclose: () => void; onoutcome: Report} = $props();
  const form = $derived(new FormDraft(admin ? `team-key:${app.workspace?.id}:${admin.id}` : `team-appoint:${app.workspace?.id}`,
    {mode: 'new_principal', expiry: 'never', permissions: 'null'}));
  const permissions: Permissions = $derived(JSON.parse(form.get('permissions')));
  const expiryOptions = [{value: 'never', label: 'No expiry'}, {value: 'custom', label: 'Set date'}];
  const picker = 'relative [&::-webkit-calendar-picker-indicator]:absolute [&::-webkit-calendar-picker-indicator]:right-3 [&::-webkit-calendar-picker-indicator]:cursor-pointer';
  const identities = [{value: 'new_principal', label: 'Create a new identity'}, {value: 'existing', label: 'Use an existing principal ID'}];
  const existing = $derived(form.get('mode') === 'existing');
  const paused = $derived(!admin && app.workspace?.archived);
  let first: HTMLInputElement | null = $state(null);
  onMount(() => first?.focus());

  function chooseExpiry(value: string) {
    form.set('expiry', value);
    if (value === 'never') {
      form.set('date', '');
      form.set('time', '');
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original security action first.');
      const workspace = app.workspace!;
      if (!admin && workspace.archived) throw new Error('Reactivate this workspace before appointing an administrator.');
      const expiry = submitted.get('expiry') === 'custom'
        ? keyExpiry(`${submitted.get('date')}T${submitted.get('time')}`)
        : null;
      const expiryDetail = {label: 'Key expiry', value: expiry === null ? 'No expiry' : stamp(expiry)};
      let body: Record<string, unknown>;
      if (admin) body = {workspace_id: workspace.id, principal_id: admin.id, name: submitted.get('name'), expires_at: expiry};
      else {
        const principal = principalIdentity(submitted.get('mode'), submitted.get('principal'));
        if (principal.kind === 'existing' && principal.principal_id === app.session?.identity.principal_id) {
          throw new Error('This principal owns the workspace. Issue a key from the owner’s row instead.');
        }
        body = {workspace_id: workspace.id, principal, key_expires_at: expiry};
      }
      body.permissions = permissions;
      await changeSecurity(app, onoutcome, admin ? 'keys/issue' : 'team/appoint', body, () => submitted.drop(), () => confirmAction(admin
        ? {title: 'Create an additional key?', confirm: 'Create key',
          body: admin.is_owner ? ownerAccess(permissions) : 'Existing keys stay unchanged.', details: [
            {label: 'Administrator', value: admin.name}, {label: 'Workspace', value: workspace.name},
            {label: 'Principal ID', value: admin.id, identifier: true},
            {label: 'Key label', value: submitted.get('name')},
            {label: 'Key permissions', value: describePermissions(permissions, true)},
            ...effectiveDetails(permissions, accountGrant(admin), workspace.archived), expiryDetail,
          ]}
        : {title: 'Appoint workspace administrator?', confirm: 'Appoint and create key',
          body: `Appoint ${submitted.get('principal').trim()} to ${workspace.name}? Their first key inherits the account permissions.`,
          details: [{label: 'Administrator permissions', value: describePermissions(permissions, false)}, expiryDetail]}));
    }, 'key-form-submit');
  }

  const frozen = $derived(formFrozen(app.busy, app.busyKey, 'key-form-submit'));

  async function discard() {
    if (frozen) return;
    if (!await confirmAction({title: 'Discard draft?', body: 'This removes your unsaved changes from this tab.', confirm: 'Discard draft', destructive: true})) return;
    if (frozen) return;
    form.drop();
    onclose();
    notice('Draft discarded.');
  }
</script>

<section class="max-w-6xl space-y-4 [overflow-wrap:anywhere]" aria-labelledby="key-form-title">
  <div class="space-y-2">
    <Button variant="ghost" size="sm" class="-ml-3 text-muted-foreground" disabled={frozen} onclick={onclose}>
      <ArrowLeft aria-hidden="true" /> Back to team
    </Button>
    <h2 id="key-form-title" class="text-lg font-semibold tracking-tight">
      {admin ? 'Issue a workspace key' : 'Appoint administrator'}
    </h2>
    {#if admin}
      <p class="text-sm"><strong class="font-semibold"><bdi>{admin.name}</bdi></strong></p>
      <p class="font-mono text-xs break-all text-muted-foreground select-all">{admin.id}</p>
    {/if}
  </div>
  <form class="grid min-w-0 grid-cols-1 gap-4" onsubmit={submit}>
    <fieldset disabled={frozen} class="contents">
      <div class="mb-4 grid min-w-0 grid-cols-1 items-start gap-4 @min-[45rem]:grid-cols-3 @min-[45rem]:gap-x-8">
      {#if admin}
        <Field id="key-name" label="Key label" class="@min-[45rem]:col-span-2">
          <Input id="key-name" required autocomplete="off" placeholder="e.g. Work laptop" bind:ref={first}
            bind:value={() => form.get('name'), value => form.set('name', value)} />
        </Field>
      {:else}
        <Field id="appoint-mode" label="Administrator identity">
          <Select id="appoint-mode" options={identities}
            bind:value={() => form.get('mode'), value => { form.set('mode', value); form.set('principal', ''); }} />
        </Field>
        <Field id="appoint-principal" label={existing ? 'Principal ID' : 'Administrator name'}
          hint={existing ? 'Enter the full UUID for the existing account.' : 'A matching name still creates a new identity.'}>
          <Input id="appoint-principal" required aria-describedby="appoint-principal-hint" bind:ref={first}
            autocomplete="off" spellcheck={false} bind:value={() => form.get('principal'), value => form.set('principal', value)} />
        </Field>
      {/if}
      <fieldset class="@container/expiry min-w-0">
        <legend class="mb-2 text-sm leading-snug font-medium">Key expiry</legend>
        <div class="inline-flex h-9 items-center rounded-lg bg-muted p-[3px]">
          {#each expiryOptions as option (option.value)}
            <label class="h-full">
              <input type="radio" name="key-expiry" value={option.value} checked={form.get('expiry') === option.value}
                class="peer sr-only" onchange={() => chooseExpiry(option.value)} />
              <span class="flex h-full cursor-pointer items-center rounded-md px-3 text-sm font-medium text-muted-foreground peer-checked:bg-background peer-checked:text-foreground peer-checked:shadow-sm peer-focus-visible:ring-2 peer-focus-visible:ring-ring dark:peer-checked:bg-input/40">
                {option.label}
              </span>
            </label>
          {/each}
        </div>
        {#if form.get('expiry') === 'custom'}
          <div class="mt-4 grid min-w-0 gap-4 @min-[22rem]/expiry:grid-cols-[3fr_2fr]">
            <Field id="key-date" label="Expiry date" class="min-w-0">
              <Input id="key-date" type="date" class={picker} required bind:value={() => form.get('date'), value => form.set('date', value)} />
            </Field>
            <Field id="key-time" label="Local time" class="min-w-0">
              <Input id="key-time" type="time" class={picker} required bind:value={() => form.get('time'), value => form.set('time', value)} />
            </Field>
          </div>
        {/if}
      </fieldset>
      </div>
      <PermissionPicker value={permissions} account={admin} archived={Boolean(app.workspace?.archived)}
        onchange={value => form.set('permissions', JSON.stringify(value))} />
      <div class="space-y-1 text-sm leading-relaxed text-muted-foreground [&_strong]:font-semibold [&_strong]:text-foreground">
        {#if paused}
          <p><strong>Reactivate the workspace</strong> to appoint administrators.</p>
        {:else}
          <p>The key is <strong>shown once</strong>. Deliver it privately. A lost key can’t be retrieved.</p>
          {#if admin}<p>Issuing a key <strong>keeps existing keys</strong> in place.</p>{/if}
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button type="submit" disabled={paused} busy={app.working('key-form-submit')}>
          {#if admin}<KeyRound aria-hidden="true" /> Create workspace key
          {:else}<UserPlus aria-hidden="true" /> Appoint and create key{/if}
        </Button>
        {#if form.touched}
          <Button variant="ghost" onclick={discard}>Discard draft</Button>
        {/if}
      </div>
    </fieldset>
  </form>
</section>
