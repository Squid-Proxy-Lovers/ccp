<script lang="ts">
  // Instance keys only: read the status of an earlier deletion by its IDs.
  // This never starts or repeats a deletion. Results appear in DeletionTracker.
  import {Search} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {lookupDeletion} from './deletion';

  const app = mountedView(panelApp);

  function acquire() {
    const draft = app.formDraft('deletion-lookup');
    draft.workspace ??= '';
    draft.operation ??= '';
    return draft;
  }
  let fields = $state.raw(acquire());

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void app.run(async () => {
      await lookupDeletion(app, (fields.workspace ?? '').trim(), (fields.operation ?? '').trim());
      if (app.deletion && app.isCurrent() && app.peekFormDraft('deletion-lookup') === fields) {
        app.dropFormDraft('deletion-lookup');
        fields = acquire();
      }
    }, 'deletion-lookup');
  }
</script>

<div class="space-y-3">
  {#if app.deletion}
    <p class="text-sm text-muted-foreground">Forget the current tracker before looking up another deletion.</p>
  {:else}
    <p class="text-sm text-muted-foreground">Enter both IDs from the original deletion request. This only checks status.</p>
    <form class="space-y-4" onsubmit={submit}>
      <div class="grid gap-4 md:grid-cols-2">
        <Field id="deletion-lookup-workspace" label="Workspace ID">
          <Input id="deletion-lookup-workspace" required disabled={app.working('deletion-lookup')} autocomplete="off" spellcheck={false} class="font-mono" bind:value={fields.workspace} />
        </Field>
        <Field id="deletion-lookup-operation" label="Operation ID">
          <Input id="deletion-lookup-operation" required disabled={app.working('deletion-lookup')} autocomplete="off" spellcheck={false} class="font-mono" bind:value={fields.operation} />
        </Field>
      </div>
      <Button type="submit" variant="outline" busy={app.working('deletion-lookup')}><Search /> Check status</Button>
    </form>
  {/if}
</div>
