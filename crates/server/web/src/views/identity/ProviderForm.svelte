<script lang="ts">
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import {providers} from '../../lib/oauth.js';

  let {provider, busy, cancel, save}: {
    provider: keyof typeof providers;
    busy: boolean;
    cancel: () => void;
    save: (data: Record<string, string>) => void;
  } = $props();
  let setupForm: HTMLFormElement;
  const discord = $derived(provider === 'discord');
  function submit(event: SubmitEvent & {currentTarget: HTMLFormElement}) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget;
    const data = new FormData(form);
    const field = (name: string) => String(data.get(name) ?? '').trim();
    const credentials = {provider, client_id: field('client'), client_secret: field('secret'), tenant: field('tenant')};
    form.reset();
    save(credentials);
  }
</script>

<svelte:window onkeydown={event => {
  if (event.key === 'Escape' && !event.isComposing && !event.defaultPrevented && !busy
    && event.target instanceof Node && setupForm.contains(event.target)) {
    event.preventDefault();
    cancel();
  }
}} />

<form bind:this={setupForm} class="grid gap-4" autocomplete="off" onsubmit={submit}>
  <Field id={provider + '-client'} label="Client ID">
    <Input id={provider + '-client'} name="client" required maxlength={41} spellcheck={false}
      pattern={discord ? '[1-9][0-9]*' : '[1-9][0-9]*[.][1-9][0-9]*'} disabled={busy} />
  </Field>
  <Field id={provider + '-secret'} label="Client secret">
    <Input id={provider + '-secret'} name="secret" required type="password" autocomplete="off" maxlength={1024} disabled={busy} />
  </Field>
  <Field id={provider + '-tenant'} label={discord ? 'Discord server ID (optional)' : 'Slack workspace ID'}
    hint={discord ? 'Enter a server ID to require membership and set role rules. Leave blank for any linked account.' : 'Only members of this Slack workspace can sign in.'}>
    <Input id={provider + '-tenant'} name="tenant" required={!discord} maxlength={64} spellcheck={false}
      aria-describedby={provider + '-tenant-hint'} pattern={discord ? '[1-9][0-9]*' : 'T[A-Z0-9]+'} disabled={busy} />
  </Field>
  <div class="flex flex-wrap items-center gap-2">
    <Button type="submit" disabled={busy}>Save {providers[provider]} setup</Button>
    <Button variant="ghost" disabled={busy} onclick={cancel}>Cancel</Button>
  </div>
</form>
