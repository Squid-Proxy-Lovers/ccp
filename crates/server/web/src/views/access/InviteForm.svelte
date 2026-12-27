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
  import {changeLink, linkFields, FormDraft, roles, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {unused, onclose, onoutcome}: {unused: boolean; onclose: () => void; onoutcome: Report} = $props();
  const form = new FormDraft(`invite:${app.workspace?.id}`, {role: 'read', mode: 'short'});
  onMount(() => document.getElementById('invite-role')?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original invitation action first.');
      const workspace = app.workspace!;
      await changeLink(app, onoutcome, new LinkAttempt(app.session, workspace, submitted.get('role'), linkFields(submitted)), () => submitted.drop());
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
  <fieldset disabled={frozen} class="grid min-w-0 grid-cols-1 items-start gap-5 @min-[32rem]/invite:grid-cols-2">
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
    <Field id="invite-role" label="Workspace access">
      <Select id="invite-role" options={roles} bind:value={() => form.get('role'), value => form.set('role', value)} />
    </Field>
    <LinkOptions {form} prefix="invite" />
    <div class="col-span-full flex flex-wrap gap-2">
      <Button type="submit" busy={app.working('invite-submit')}><Link2 aria-hidden="true" /> Create enrollment link</Button>
      {#if form.touched}<Button variant="ghost" onclick={discard}>Discard draft</Button>{/if}
    </div>
  </fieldset>
</form>
