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
  import {keyExpiry, principalIdentity} from '../../lib/model.js';
  import {changeSecurity, FormDraft, type Admin, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {admin = null, onclose, onoutcome}: {admin?: Admin | null; onclose: () => void; onoutcome: Report} = $props();
  const form = $derived(new FormDraft(admin ? `team-key:${app.workspace?.id}:${admin.id}` : `team-appoint:${app.workspace?.id}`, {mode: 'new_principal'}));
  const identities = [{value: 'new_principal', label: 'Create a new identity'}, {value: 'existing', label: 'Use an existing principal ID'}];
  const existing = $derived(form.get('mode') === 'existing');
  const paused = $derived(!admin && app.workspace?.archived);
  let first: HTMLInputElement | null = $state(null);
  onMount(() => first?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original security action first.');
      const workspace = app.workspace!;
      if (!admin && workspace.archived) throw new Error('Reactivate this workspace before appointing an administrator.');
      const expiry = keyExpiry(submitted.get('expires'));
      let body: Record<string, unknown>;
      if (admin) body = {workspace_id: workspace.id, principal_id: admin.id, name: submitted.get('name'), expires_at: expiry};
      else {
        body = {workspace_id: workspace.id, principal: principalIdentity(submitted.get('mode'), submitted.get('principal')), key_expires_at: expiry};
      }
      await changeSecurity(app, onoutcome, admin ? 'keys/issue' : 'team/appoint', body, () => submitted.drop(), () => confirmAction(admin
        ? {title: 'Create an additional key?', confirm: 'Create key',
          body: 'Existing keys stay unchanged.', details: [
            {label: 'Administrator', value: admin.name}, {label: 'Workspace', value: workspace.name},
            {label: 'Principal ID', value: admin.id, identifier: true},
          ]}
        : {title: 'Appoint workspace administrator?', confirm: 'Appoint and create key',
          body: `Appoint ${submitted.get('principal').trim()} and create their first key for ${workspace.name}? They will be able to admit clients and manage workspace data.`}));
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

<section class="max-w-xl space-y-5 [overflow-wrap:anywhere]" aria-labelledby="key-form-title">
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
  <form class="grid min-w-0 grid-cols-1 gap-5" onsubmit={submit}>
    <fieldset disabled={frozen} class="contents">
      {#if admin}
        <Field id="key-name" label="Key label">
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
      <Field id="key-expires" label="Key expiry (optional)"
        hint="Use local time. Leave blank for a key with no expiry.">
        <Input id="key-expires" type="datetime-local" step="1" aria-describedby="key-expires-hint"
          bind:value={() => form.get('expires'), value => form.set('expires', value)} />
      </Field>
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
