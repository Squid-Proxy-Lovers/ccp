<script lang="ts">
  import {onDestroy, tick, untrack} from 'svelte';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Input from '../lib/ui/Input.svelte';
  import {app} from '../lib/app.svelte';
  import {canPropose, propose, type Change} from './manager';

  let {kind, suggested, sending = $bindable(), finish}: {
    kind: Change; suggested: string; sending: boolean; finish: (message: string) => void;
  } = $props();
  const workspace = $derived(kind === 'create_workspace');
  const label = $derived(workspace ? 'workspace' : 'shelf');
  let name = $state(untrack(() => suggested));
  let owner = $state('');
  let proposal = $state.raw<ReturnType<typeof propose>>(null);
  let error = $state('');
  let cancelButton: HTMLButtonElement | null = $state(null);

  onDestroy(() => proposal?.cancel());

  async function review(event: SubmitEvent) {
    event.preventDefault();
    if (app.busy || !canPropose(app, kind)) return;
    proposal = propose(app, kind, name, owner);
    if (!proposal) {
      error = 'Use a name of 1 to 256 bytes without control or formatting characters.';
      return;
    }
    await tick();
    cancelButton?.focus();
  }

  function confirm() {
    const intent = proposal;
    if (!intent || app.busy || sending) return;
    void app.run(async () => {
      sending = true;
      let outcome = 'uncertain';
      try { outcome = await intent.confirm(); }
      catch { /* A failed request can already have committed. Never replay it. */ }
      finally { sending = false; }
      if (outcome === 'created') {
        finish(workspace ? 'Workspace created. Close Manager and save the owner key in Workspaces.'
          : 'Shelf created. Refresh Context to see it.');
      } else if (outcome === 'retired') {
        finish('This proposal expired. Nothing was sent.');
      } else {
        finish(`Creation unconfirmed. Check ${workspace ? 'Workspaces' : 'Context'} before creating another ${label}. No retry was sent.`);
      }
    }, 'manager-create');
  }
</script>

{#if proposal}
  <div class="grid gap-3">
    <h3 class="font-semibold">Create {label} “<bdi>{proposal.name}</bdi>”?</h3>
    <p class="text-muted-foreground">{workspace ? 'Instance' : 'Workspace'} <code class="text-xs">{proposal.target}</code></p>
    {#if workspace}
      <p>Creates an empty workspace and a new owner named <bdi class="font-medium">{proposal.owner}</bdi>.
        The owner gets full workspace access. Save the non-expiring key shown once in Workspaces.</p>
    {:else}
      <p>Adds an empty shelf visible to readers of this workspace. Access stays the same.</p>
    {/if}
    <div class="flex flex-wrap justify-end gap-2">
      <Button bind:ref={cancelButton} variant="outline" disabled={sending} onclick={() => finish('Cancelled.')}>Cancel</Button>
      <Button disabled={app.busy || !canPropose(app, kind)} busy={sending} onclick={confirm}>Confirm {label} creation</Button>
    </div>
  </div>
{:else}
  <form class="grid gap-4" onsubmit={review}>
    <p class="text-muted-foreground">Names stay in CCP. Review the change before creating anything.</p>
    <Field id="manager-name" label={workspace ? 'Workspace name' : 'Shelf name'}>
      <Input id="manager-name" bind:value={name} required autocomplete="off" />
    </Field>
    {#if workspace}
      <Field id="manager-owner" label="New owner’s name">
        <Input id="manager-owner" bind:value={owner} required autocomplete="off" />
      </Field>
    {/if}
    {#if error}<p role="alert" class="text-destructive">{error}</p>{/if}
    <div class="flex flex-wrap justify-end gap-2">
      <Button variant="ghost" onclick={() => finish('Cancelled.')}>Cancel</Button>
      <Button type="submit" disabled={app.busy || !canPropose(app, kind)}>Review change</Button>
    </div>
  </form>
{/if}
