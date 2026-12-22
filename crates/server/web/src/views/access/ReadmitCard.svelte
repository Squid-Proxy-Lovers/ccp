<script lang="ts">
  // Targeted readmission for a client whose grant in this workspace was revoked.
  // Candidates come from the current Clients page.
  import {onMount, tick} from 'svelte';
  import {ChevronRight} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import ClientAccessForm from './ClientAccessForm.svelte';
  import {invitationRoles} from './InviteForm.svelte';
  import {readmissionWindow, type Grant, type Report} from './actions';

  const app = mountedView(panelApp);

  let {grants, onoutcome}: {grants: Grant[]; onoutcome: Report} = $props();
  const candidates = $derived(grants.filter(grant => grant.revoked_at !== null && !grant.client_disabled));
  const canReadmit = $derived(invitationRoles(app, 'readmit_client').length > 0);
  let choice = $state('');
  let target = $state.raw<Grant | null>(null);
  let unused = $state(false);
  const focus = () => document.getElementById('readmit-client')?.focus();
  onMount(focus);

  async function back() {
    target = null;
    await tick();
    app.effect(focus);
  }

  function start() {
    void app.run(async () => {
      const grant = candidates.find(item => item.id === choice);
      if (!canReadmit || !grant || !app.mayLeave()) return;
      const enrollment = await readmissionWindow(app, app.workspace!.id);
      if (!enrollment || !canReadmit) return;
      unused = enrollment.phase === 'unused';
      target = grant;
    }, 'readmit-start');
  }
</script>

{#if !canReadmit}
  <p class="text-sm text-muted-foreground">Readmission requires permission to readmit clients and invite them with a workspace role.</p>
{:else if target}
  {#key target.id}
    <ClientAccessForm client={target} action="readmit" {unused} onclose={back} onchangeclient={back} {onoutcome} />
  {/key}
{:else}
  <section class="max-w-2xl space-y-4" aria-labelledby="readmit-title">
    <h2 id="readmit-title" class="text-lg font-semibold tracking-tight">Readmit client</h2>
    {#if candidates.length}
      <div class="flex flex-wrap items-end gap-3">
        <Field id="readmit-client" label="Revoked client" class="min-w-0 flex-1 basis-64">
          <Select id="readmit-client" placeholder="Choose a client" bind:value={choice} class="min-w-0"
            options={candidates.map(grant => ({value: grant.id, label: `${grant.client_name} (…${grant.client_id.slice(-8)})`}))} />
        </Field>
        <Button busy={app.working('readmit-start')} disabled={!candidates.some(grant => grant.id === choice)} onclick={start}>Continue <ChevronRight aria-hidden="true" /></Button>
      </div>
      <p class="text-xs text-muted-foreground">Only enabled clients on the current Clients page are listed.</p>
    {:else}
      <p class="text-sm text-muted-foreground">No eligible clients on this page. Open <strong class="font-semibold text-foreground">Clients</strong> to check another page.</p>
    {/if}
  </section>
{/if}
