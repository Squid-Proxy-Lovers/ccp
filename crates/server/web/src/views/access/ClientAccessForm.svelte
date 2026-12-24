<script lang="ts">
  // Recovery (same client UUID, still-authorized grants) or targeted readmission
  // (a new grant after every prior one was revoked) for one registered client.
  import {onMount} from 'svelte';
  import {ChevronDown, TriangleAlert} from '@lucide/svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {formFrozen} from '../../lib/identitySwitch.js';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {clientRecoveryScope, hasPermission, invitationDeadline} from '../../lib/model.js';
  import {InvitationDraft} from './InviteForm.svelte';
  import {changeClientAccess, FormDraft, roleLabel, type Grant, type RecoveryScope, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {client, action, unused, onclose, onchangeclient, onoutcome}: {
    client: Grant; action: 'recover' | 'readmit'; unused: boolean;
    onclose: () => void; onchangeclient?: () => void; onoutcome: Report;
  } = $props();

  const workspace = $derived(app.workspace!);
  const scope = $derived(clientRecoveryScope(app.session, app.workspace) as RecoveryScope);
  const readmit = $derived(action === 'readmit');
  const draftKey = $derived(`client-access:${app.workspace?.id}:${client.client_id}:${action}`);
  const form = $derived(readmit ? new InvitationDraft(app, draftKey, {hours: '24'}, 'readmit_client')
    : new FormDraft(draftKey, {hours: '24'}));
  const access = $derived(form instanceof InvitationDraft ? form.role : null);
  const allowed = $derived(!client.client_disabled && (readmit
    ? client.revoked_at !== null && Boolean(access?.value)
    : scope.kind === 'instance' || (client.revoked_at === null && hasPermission(app.session, workspace, 'recover_client'))));
  const id = $derived(`client-access-${action}`);
  onMount(() => document.getElementById(`${id}-${readmit ? 'role' : 'hours'}`)?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (frozen || !allowed) return;
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original client access action first.');
      const expires_at = invitationDeadline(submitted.get('hours'));
      const role = access?.value;
      const change = {action, expires_at, role};
      await changeClientAccess(app, onoutcome, workspace, client, change, async () => await confirmAction({
        title: readmit ? 'Readmit this client?' : 'Recover credentials?',
        body: readmit
          ? (unused ? 'This permanently closes group enrollment, even if nobody joins.' : 'The client gets new access when it joins. Earlier grants stay revoked.')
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
      }) && allowed && role === access?.value, () => submitted.drop());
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

<form class="@container/recovery max-w-5xl space-y-6" onsubmit={submit} aria-labelledby={`${id}-title`}>
  <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
    <div class="flex min-w-0 items-center gap-3">
      <ClientMark id={client.client_id} />
      <div class="min-w-0">
        <h2 id={`${id}-title`} class="text-lg font-semibold tracking-tight">{readmit ? 'Readmit client' : 'Recover credentials'}</h2>
        <p class="text-sm text-muted-foreground">
          <bdi class="font-medium text-foreground">{client.client_name}</bdi>
          {#if scope.kind === 'instance'}across all workspaces where it has access
          {:else}in <bdi>{workspace.name}</bdi>{readmit ? '' : ' only'}{/if}
        </p>
      </div>
    </div>
    {#if onchangeclient}
      <Button variant="outline" size="sm" class="@max-[26rem]/recovery:ml-11" disabled={app.busy} onclick={onchangeclient}>Change client</Button>
    {/if}
  </div>
  <fieldset disabled={frozen} class="grid min-w-0 grid-cols-1 items-start gap-4 text-sm @min-[40rem]/recovery:grid-cols-2 @min-[40rem]/recovery:grid-rows-[auto_1fr] @min-[40rem]/recovery:gap-x-8">
    <div class="grid min-w-0 gap-4">
      {#if readmit && access}
        <Field id={`${id}-role`} label="Workspace access" hint={access.hint}>
          <Select id={`${id}-role`} options={access.options} required placeholder={access.value ? undefined : 'Choose access'}
            aria-describedby={access.hint ? `${id}-role-hint` : undefined} bind:value={() => access?.value ?? '', value => form.set('role', value)} />
        </Field>
      {/if}
      <Field id={`${id}-hours`} label="Invitation lifetime">
        <div class="relative">
          <Input id={`${id}-hours`} type="number" min="1" max="168" step="1" required aria-describedby={`${id}-hours-hint`}
            class="pr-16" bind:value={() => form.get('hours'), value => form.set('hours', value)} />
          <span class="pointer-events-none absolute inset-y-0 right-3 flex items-center text-muted-foreground" aria-hidden="true">{form.get('hours') === '1' ? 'hour' : 'hours'}</span>
          <span class="sr-only" id={`${id}-hours-hint`}>1 to 168 whole hours</span>
        </div>
      </Field>
    </div>
    <div role="note" aria-labelledby={`${id}-note`}
      class={['min-w-0 space-y-2.5 leading-relaxed @min-[40rem]/recovery:row-span-2 [&_strong]:font-semibold [&_strong]:text-foreground',
        readmit ? 'text-muted-foreground' : 'rounded-xl bg-primary/[0.055] p-5 text-[15px] text-foreground/80 dark:bg-primary/[0.09]']}>
      {#if readmit}
        <h3 id={`${id}-note`} class="font-medium leading-none text-foreground">When the client rejoins</h3>
        <p>The client needs a <strong>fresh key</strong> for the new grant. Previous grants stay revoked.</p>
        {#if unused}
          <p class="flex items-start gap-2">
            <TriangleAlert aria-hidden="true" class="mt-0.5 size-4 shrink-0 text-warning-text" />
            <span>Creating this invitation <strong>permanently closes group enrollment</strong>, even if nobody joins.</span>
          </p>
        {/if}
      {:else}
        <h3 id={`${id}-note`} class="flex items-center gap-2.5 text-lg font-semibold tracking-tight text-foreground">
          <PixelArt icon="letter" class="w-5 text-primary-ink" /> Before you share
        </h3>
        <p>Share privately. The client needs a <strong>fresh key</strong> and a <strong>new, empty profile</strong>.</p>
        <p>Earlier invitations <strong>aren’t canceled</strong>. Arrange to revoke any you couldn’t deliver.</p>
      {/if}
      <details class="group">
        <summary class="inline-flex min-h-8 cursor-pointer list-none items-center gap-1.5 rounded font-medium text-foreground outline-none hover:text-primary-ink focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          {readmit ? 'How readmission works' : 'Which credentials change?'} <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" />
        </summary>
        {#if readmit}
          <p>All earlier grants here must be revoked. A later admission invalidates this invitation, even if revoked. Other workspaces and the client’s workspace selection stay unchanged.</p>
        {:else}
          <p>When redeemed, the invitation replaces credentials only for grants the client still holds from the time of issue. The client ID stays the same. Recovery can’t restore revoked access or enable a disabled client.</p>
        {/if}
      </details>
    </div>
    <div class="flex min-w-0 flex-wrap gap-2">
      <Button type="submit" disabled={!allowed} busy={app.working(`client-access-submit:${action}`)}>
        {readmit ? 'Create readmission invitation' : 'Create recovery invitation'}
      </Button>
      {#if form.touched}<Button variant="ghost" onclick={discard}>Discard draft</Button>{/if}
    </div>
  </fieldset>
</form>
