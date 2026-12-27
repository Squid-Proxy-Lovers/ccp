<script lang="ts">
  // The workspace's single initial group invitation. It needs a capacity, a
  // lifetime or both, plus explicit consent, and can never reopen once closed.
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
  import {InvitationDraft} from './InviteForm.svelte';
  import {changeLink, linkFields, type Enrollment, type Report} from './actions';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {enrollment, onclose, onoutcome}: {enrollment: Enrollment; onclose: () => void; onoutcome: Report} = $props();
  const form = new InvitationDraft(app, `initial-group:${app.workspace?.id}`, {mode: 'short'}, 'open_enrollment');
  const role = $derived(form.role);
  onMount(() => document.getElementById('group-role')?.focus());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (frozen || !enrollment.can_open || !role.value) return;
    void app.run(async () => {
      const submitted = form;
      if (app.pending) throw new Error('Resolve the original group action first.');
      const workspace = app.workspace!;
      const selected = role.value;
      const attempt = new LinkAttempt(app.session, workspace, selected, linkFields(submitted), enrollment, submitted.get('consent') === 'yes');
      await changeLink(app, onoutcome, attempt, () => submitted.drop(), async () => await confirmAction({
        title: 'Open the single initial group?', confirm: 'Open initial group',
        body: `Open the single initial group in ${workspace.name}? ${attempt.summary()} It cannot reopen once closed. Copy the private link before leaving.`,
      }) && enrollment.can_open && role.value === selected);
    }, 'initial-group-submit');
  }

  const frozen = $derived(formFrozen(app.busy, app.busyKey, 'initial-group-submit'));

  async function discard() {
    if (frozen) return;
    if (!await confirmAction({title: 'Discard draft?', body: 'Discard this local group draft?', confirm: 'Discard draft', destructive: true})) return;
    form.drop();
    onclose();
    notice('Local group draft discarded.');
  }
</script>

<form class="@container/invite max-w-2xl" onsubmit={submit} aria-labelledby="group-title">
  <fieldset disabled={frozen} class="grid min-w-0 grid-cols-1 items-start gap-4 @min-[32rem]/invite:grid-cols-2 @min-[32rem]/invite:gap-x-8">
    <div class="col-span-full space-y-1">
      <h3 id="group-title" class="font-semibold tracking-tight">Configure initial group enrollment</h3>
      <p class="text-sm leading-relaxed text-muted-foreground">
        Share one link with the first clients joining <strong class="font-semibold text-foreground"><bdi>{app.workspace?.name}</bdi></strong>.
      </p>
    </div>
    <Field id="group-role" label="Group access" hint={role.hint}>
      <Select id="group-role" options={role.options} required placeholder={role.value ? undefined : 'Choose access'}
        aria-describedby={role.hint ? 'group-role-hint' : undefined} bind:value={() => role.value, value => form.set('role', value)} />
    </Field>
    <LinkOptions {form} prefix="group" group />
    <div class="col-span-full space-y-3 text-sm leading-relaxed">
      <div class="flex items-start gap-2">
        <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning-text" aria-hidden="true" />
        <p>Copy the private link when it appears. A lost group link <strong class="font-semibold">can’t be retrieved or replaced</strong>.</p>
      </div>
      <label class="flex items-start gap-2">
        <input type="checkbox" required class="mt-0.5 size-4 shrink-0 accent-primary"
          bind:checked={() => form.get('consent') === 'yes', value => form.set('consent', value ? 'yes' : '')} />
        <span>I understand this is the workspace’s <strong class="font-semibold">only initial group</strong>. Once closed, it cannot reopen.</span>
      </label>
    </div>
    <div class="col-span-full flex flex-wrap gap-2">
      <Button type="submit" disabled={!role.value || !enrollment.can_open} busy={app.working('initial-group-submit')}><Link2 aria-hidden="true" /> Create initial group link</Button>
      {#if form.touched}
        <Button variant="ghost" onclick={discard}>Discard group draft</Button>
      {:else}
        <Button variant="ghost" onclick={onclose}>Cancel</Button>
      {/if}
    </div>
  </fieldset>
</form>
