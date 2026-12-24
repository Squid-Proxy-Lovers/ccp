<script lang="ts">
  import Field from '../lib/ui/Field.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Select from '../lib/ui/Select.svelte';

  let {draft, frozen, prefix}: {draft: Record<string, string>; frozen: boolean; prefix: string} = $props();
  const existing = $derived(draft.ownerMode === 'existing');
  const identities = [{value: '', label: 'New identity'}, {value: 'existing', label: 'Existing principal ID'}];
  const expiry = [{value: '', label: 'No expiry'}, {value: 'custom', label: 'Set date and time'}];
</script>

<Field id={prefix + '-identity'} label="Owner identity">
  <Select id={prefix + '-identity'} options={identities} disabled={frozen}
    bind:value={() => draft.ownerMode ?? '', value => { draft.ownerMode = value; draft.owner = ''; }} />
</Field>
<Field id={prefix + '-owner'} label={existing ? 'Owner principal ID' : 'Owner name'}
  hint={existing ? 'Use the full UUID from the owner’s account.' : 'A matching name still creates a new identity.'}>
  <Input id={prefix + '-owner'} aria-describedby={prefix + '-owner-hint'} required disabled={frozen}
    autocomplete="off" maxlength={existing ? 36 : 256} bind:value={() => draft.owner ?? '', value => draft.owner = value} />
</Field>
<Field id={prefix + '-expiry'} label="Owner key expiry">
  <Select id={prefix + '-expiry'} options={expiry} disabled={frozen}
    bind:value={() => draft.ownerExpiry ?? '', value => { draft.ownerExpiry = value; draft.ownerUntil = ''; }} />
</Field>
{#if draft.ownerExpiry === 'custom'}
  <Field id={prefix + '-until'} label="Expires at (local time)" class="min-w-0">
    <Input id={prefix + '-until'} type="datetime-local" required disabled={frozen} bind:value={() => draft.ownerUntil ?? '', value => draft.ownerUntil = value} />
  </Field>
{/if}
