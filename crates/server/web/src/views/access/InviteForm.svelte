<script module lang="ts">
  import type {ViewApp} from '../../lib/app.svelte';
  import {canManageInvitations, hasPermission} from '../../lib/model.js';
  import {FormDraft, roles} from './actions';

  // Individual, group and readmission invitations share the same two roles.
  // Opening a group and readmitting a client each need an additional grant.
  type Requirement = 'open_enrollment' | 'readmit_client';
  export function invitationRoles(app: ViewApp, requires?: Requirement) {
    const {session, workspace} = app;
    if (!session || !workspace || !app.writable() || !canManageInvitations(session, workspace)
      || (requires && !hasPermission(session, workspace, requires))) return [];
    return roles.filter(role => hasPermission(session, workspace, role.value === 'read' ? 'invite_read' : 'invite_write'));
  }

  export class InvitationDraft extends FormDraft {
    readonly view: ViewApp;
    readonly requires?: Requirement;
    constructor(view: ViewApp, key: string, defaults: Record<string, string>, requires?: Requirement) {
      super(key, {role: 'read', ...defaults});
      this.view = view;
      this.requires = requires;
    }

    get role() {
      const options = invitationRoles(this.view, this.requires);
      const only = options.length === 1 ? options[0] : undefined;
      // Prefill fresh forms only. A retained role that is no longer available
      // needs a deliberate choice, especially if it would gain write access.
      const selected = !this.touched && only ? only.value : this.get('role');
      const value = options.some(role => role.value === selected) ? selected : '';
      const hint = only ? `Your permissions only allow “${only.label}” invitations.` : undefined;
      return {options, value, hint};
    }

    override set(name: string, value: unknown) {
      // FormDraft omits default values. Remember a write-only prefill as soon
      // as another field creates a draft, even if the role was never changed.
      const prefill = name !== 'role' && !this.touched && this.role.value;
      super.set(name, value);
      if (prefill && this.touched) super.set('role', prefill);
    }
  }
</script>

<script lang="ts">
  // One individual invitation for this workspace.
  import {onMount} from 'svelte';
  import {Link2, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {formFrozen} from '../../lib/identitySwitch.js';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {LinkAttempt} from '../../lib/link_issuance.js';
  import LinkOptions from './LinkOptions.svelte';
  import {changeLink, linkFields, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {unused, onclose, onoutcome}: {unused: boolean; onclose: () => void; onoutcome: Report} = $props();
  const form = new InvitationDraft(app, `invite:${app.workspace?.id}`, {mode: 'short'});
  const role = $derived(form.role);
  onMount(() => document.getElementById('invite-role')?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (frozen || !role.value) return;
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original invitation action first.');
      const workspace = app.workspace!;
      await changeLink(app, onoutcome, new LinkAttempt(app.session, workspace, role.value, linkFields(submitted)), () => submitted.drop());
    }, 'invite-submit');
  }

  const frozen = $derived(formFrozen(app.busy, app.busyKey, 'invite-submit'));

  async function discard() {
    if (frozen) return;
    if (!await confirmAction({title: 'Discard draft?', body: 'Discard this local invitation draft?', confirm: 'Discard draft', destructive: true})) return;
    form.drop();
    onclose();
    notice('Local invitation draft discarded.');
  }
</script>

<form class="@container/invite max-w-2xl" onsubmit={submit} aria-labelledby="invite-title">
  <fieldset disabled={frozen} class="grid min-w-0 grid-cols-1 items-start gap-4 @min-[32rem]/invite:grid-cols-2 @min-[32rem]/invite:gap-x-8">
    <div class="col-span-full space-y-1">
      <h3 id="invite-title" class="font-semibold tracking-tight">Invite one client</h3>
      <p class="text-sm leading-relaxed text-muted-foreground">The link admits <strong class="font-semibold text-foreground">one client</strong>. An existing client keeps its identity and workspace selection.</p>
    </div>
    {#if unused}
      <div class="col-span-full flex items-start gap-2 text-sm leading-relaxed">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning-text" aria-hidden="true" />
        <p>Creating this link <strong class="font-semibold">permanently closes</strong> unused group enrollment, even if nobody joins. Configure the initial group first if you need it.</p>
      </div>
    {/if}
    <Field id="invite-role" label="Workspace access" hint={role.hint}>
      <Select id="invite-role" options={role.options} required placeholder={role.value ? undefined : 'Choose access'}
        aria-describedby={role.hint ? 'invite-role-hint' : undefined} bind:value={() => role.value, value => form.set('role', value)} />
    </Field>
    <LinkOptions {form} prefix="invite" />
    <div class="col-span-full flex flex-wrap gap-2">
      <Button type="submit" disabled={!role.value} busy={app.working('invite-submit')}><Link2 aria-hidden="true" /> Create enrollment link</Button>
      {#if form.touched}<Button variant="ghost" onclick={discard}>Discard draft</Button>{/if}
    </div>
  </fieldset>
</form>
