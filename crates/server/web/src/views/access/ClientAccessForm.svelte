<script lang="ts">
  // Recovery (same client UUID, still-authorized grants) or targeted readmission
  // (a new grant after every prior one was revoked) for one registered client.
  import {onMount} from 'svelte';
  import {ChevronDown, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {formFrozen} from '../../lib/identitySwitch.js';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {clientRecoveryScope, invitationDeadline} from '../../lib/model.js';
  import {changeClientAccess, FormDraft, roleLabel, roles, type Grant, type RecoveryScope, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {client, action, onclose, onoutcome}: {
    client: Grant; action: 'recover' | 'readmit'; onclose: () => void; onoutcome: Report;
  } = $props();

  const workspace = $derived(app.workspace!);
  const scope = $derived(clientRecoveryScope(app.session, app.workspace) as RecoveryScope);
  const readmit = $derived(action === 'readmit');
  const form = $derived(new FormDraft(`client-access:${app.workspace?.id}:${client.client_id}:${action}`, {role: 'read', hours: '24'}));
  const id = $derived(`client-access-${action}`);
  let hoursInput: HTMLInputElement | null = $state(null);
  onMount(() => hoursInput?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original client access action first.');
      const expires_at = invitationDeadline(submitted.get('hours'));
      const role = readmit ? submitted.get('role') : undefined;
      const change = {action, expires_at, role};
      await changeClientAccess(app, onoutcome, workspace, client, change, () => confirmAction({
        title: readmit ? 'Readmit this client?' : 'Recover credentials?',
        body: readmit ? 'This creates a new grant and permanently closes any unused group enrollment.'
          : 'Redeeming this invitation replaces credentials for the client’s eligible grants.',
        details: [
          {label: 'Client', value: client.client_name},
          {label: 'Client ID', value: client.client_id, identifier: true},
          {label: 'Scope', value: scope.kind === 'instance' ? 'All workspaces with access' : workspace.name},
          ...(scope.kind === 'workspace' ? [{label: 'Workspace ID', value: workspace.id, identifier: true}] : []),
          ...(role ? [{label: 'New role', value: roleLabel(role)}] : []),
          {label: 'Expires', value: stamp(expires_at)},
        ],
        confirm: readmit ? 'Create readmission invitation' : 'Create recovery invitation',
      }), () => submitted.drop());
    }, `client-access-submit:${action}`);
  }

  const frozen = $derived(formFrozen(app.busy, app.busyKey, `client-access-submit:${action}`));

  async function discard() {
    if (frozen) return;
    if (!await confirmAction({title: 'Discard draft?', body: 'Discard this local client access draft?', confirm: 'Discard draft', destructive: true})) return;
    form.drop();
    onclose();
    notice('Local client access draft discarded.');
  }
</script>

<form class="@container/recovery max-w-2xl space-y-4" onsubmit={submit} aria-labelledby={`${id}-title`}>
  <h3 id={`${id}-title`} class="font-semibold tracking-tight">{readmit ? 'Readmit client' : 'Recover credentials'}</h3>
  <fieldset disabled={frozen} class="grid min-w-0 grid-cols-1 items-start gap-4 text-sm leading-relaxed @min-[32rem]/recovery:grid-cols-2 [&_strong]:font-semibold">
    {#if readmit}
      <p class="col-span-full">Give <strong><bdi>{client.client_name}</bdi></strong> a new grant for <strong><bdi>{workspace.name}</bdi></strong>. Previous revocations stay in effect.</p>
      <div class="col-span-full flex items-start gap-2">
        <TriangleAlert aria-hidden="true" class="mt-0.5 size-4 shrink-0 text-warning-text" />
        <p>Issuing this invitation <strong>permanently closes unused group enrollment</strong>, even if you revoke it or nobody joins.</p>
      </div>
      <Field id={`${id}-role`} label="Workspace access">
        <Select id={`${id}-role`} options={roles} bind:value={() => form.get('role'), value => form.set('role', value)} />
      </Field>
    {:else}
      <p class="col-span-full">Replace credentials for <strong><bdi>{client.client_name}</bdi></strong> when the invitation is redeemed.
        {#if scope.kind === 'instance'}This covers <strong>all workspaces</strong> where the client still has access.
        {:else}This covers <strong><bdi>{workspace.name}</bdi> only</strong>.{/if}
      </p>
      <p class="col-span-full">Use a <strong>fresh key</strong> and a <strong>separate empty recovery profile</strong>. Share the invitation privately.</p>
    {/if}
    <Field id={`${id}-hours`} label="Invitation lifetime (hours)" hint="1 to 168 whole hours.">
      <Input id={`${id}-hours`} type="number" min="1" max="168" step="1" required aria-describedby={`${id}-hours-hint`}
        bind:ref={hoursInput} bind:value={() => form.get('hours'), value => form.set('hours', value)} />
    </Field>
    <details class="group col-span-full text-sm text-muted-foreground">
      <summary class="inline-flex min-h-8 cursor-pointer list-none items-center gap-1.5 rounded outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        {readmit ? 'Readmission requirements' : 'Which credentials change?'} <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" />
      </summary>
      {#if readmit}
        <p>Use a fresh client key. CCP checks that all previous grants here were revoked. A later admission invalidates this invitation, even if revoked. Other workspaces and the client’s workspace selection stay unchanged.</p>
      {:else}
        <p>CCP keeps the client ID. Only grants held at issuance and still valid at redemption get new credentials. Later grants and unrelated workspaces stay unchanged. Recovery cannot reinstate revoked access or enable a disabled client.</p>
      {/if}
    </details>
    {#if !readmit}
      <p class="col-span-full text-muted-foreground">Creating an invitation <strong class="text-foreground">doesn’t revoke earlier ones</strong>. Revoke any you couldn’t deliver.</p>
    {/if}
    <div class="col-span-full flex flex-wrap gap-2">
      <Button type="submit" busy={app.working(`client-access-submit:${action}`)}>
        {readmit ? 'Create readmission invitation' : 'Create recovery invitation'}
      </Button>
      {#if form.touched}<Button variant="ghost" onclick={discard}>Discard draft</Button>{/if}
    </div>
  </fieldset>
</form>
