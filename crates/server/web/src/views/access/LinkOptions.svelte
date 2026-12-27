<script lang="ts">
  import {untrack} from 'svelte';
  import {ChevronDown, TriangleAlert} from '@lucide/svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import {linkDateIsLong} from '../../lib/link_issuance.js';
  import type {FormDraft} from './actions';
  let {form, prefix, group = false}: {form: FormDraft; prefix: string; group?: boolean} = $props();
  let addressesOpen = $state(untrack(() => Boolean(form.get('https') || form.get('mtls'))));
  const mode = $derived(form.get('mode') || 'short');
  const long = $derived(mode === 'never' || mode === 'at' && linkDateIsLong(form.get('date')));
  function setLifetime(field: 'mode' | 'date', value: unknown) {
    form.set(field, value);
    form.set('longLived', '');
    if (field === 'mode') form.set('noExpiry', '');
  }
  const lifetimes = [{value: 'short', label: '30 minutes (default)'}, {value: 'at', label: 'Custom expiry date'}, {value: 'never', label: 'No expiry'}];
</script>

<Field id={prefix + '-lifetime'} label="Link lifetime">
  <Select id={prefix + '-lifetime'} options={lifetimes} bind:value={() => mode, value => setLifetime('mode', value)} />
</Field>
{#if mode === 'at'}
  <Field id={prefix + '-date'} label="Expires at" class={group ? 'min-w-0' : 'col-span-full min-w-0'} hint="Use your local time.">
    <Input id={prefix + '-date'} type="datetime-local" required aria-describedby={prefix + '-date-hint'}
      bind:value={() => form.get('date'), value => setLifetime('date', value)} />
  </Field>
{/if}
{#if group}
  <Field id={prefix + '-capacity'} label={long ? 'Maximum clients (required)' : 'Maximum clients (optional)'}
    class={mode === 'at' ? '' : 'col-span-full'}
    hint={long ? 'Enter a positive limit for long-lived links.' : 'Leave blank to admit clients until the link expires.'}>
    <Input id={prefix + '-capacity'} type="number" min="1" max="4294967295" step="1" required={long} aria-describedby={prefix + '-capacity-hint'}
      bind:value={() => form.get('capacity'), value => form.set('capacity', value)} />
  </Field>
{/if}
{#if long}
  <div class="col-span-full space-y-3 text-sm leading-relaxed">
    <div class="flex items-start gap-2">
      <TriangleAlert class="mt-0.5 size-4 shrink-0 text-warning-text" aria-hidden="true" />
      {#if mode === 'never'}
        <p>A leaked link with <strong class="font-semibold">no expiry</strong> can admit clients until it reaches its limit or you revoke it. Revoking the link preserves existing access.</p>
      {:else}
        <p>A leaked link can be used until it expires, reaches its limit or is revoked. For links near or beyond <strong class="font-semibold">seven days</strong>, CCP asks for confirmation up to 10 minutes early to allow for clock differences.</p>
      {/if}
    </div>
    {#if mode === 'never'}
      <label class="flex items-start gap-2">
        <input type="checkbox" required class="mt-0.5 size-4 shrink-0 accent-primary"
          bind:checked={() => form.get('noExpiry') === 'yes', value => form.set('noExpiry', value ? 'yes' : '')} />
        <span>I accept the risk and will revoke this link when it’s no longer needed.</span>
      </label>
    {:else}
      <label class="flex items-start gap-2">
        <input type="checkbox" required class="mt-0.5 size-4 shrink-0 accent-primary"
          bind:checked={() => form.get('longLived') === 'yes', value => form.set('longLived', value ? 'yes' : '')} />
        <span>I understand this link may work for more than seven days.</span>
      </label>
    {/if}
  </div>
{/if}
<details class="group col-span-full min-w-0" bind:open={addressesOpen}>
  <summary class="flex min-h-9 w-fit cursor-pointer list-none items-center gap-1.5 rounded text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
    Public address settings <ChevronDown aria-hidden="true" class="size-4 group-open:rotate-180" />
  </summary>
  <div class="mt-2 grid grid-cols-1 gap-4 @min-[32rem]/invite:grid-cols-2 @min-[32rem]/invite:gap-x-8">
    <p class="col-span-full text-sm leading-relaxed text-muted-foreground">
      Override these for a different public host or port mapping. The certificate must cover both hostnames, and the client needs a direct mTLS endpoint.
    </p>
    <Field id={prefix + '-https'} label="Public HTTPS origin (optional)" hint="Defaults to this browser’s HTTPS address.">
      <Input id={prefix + '-https'} type="url" placeholder="https://ccp.example:8443" aria-describedby={prefix + '-https-hint'}
        bind:value={() => form.get('https'), value => form.set('https', value)} />
    </Field>
    <Field id={prefix + '-mtls'} label="Public mTLS origin (optional)" hint="Defaults to the server’s mTLS port.">
      <Input id={prefix + '-mtls'} type="url" placeholder="https://ccp.example:8444" aria-describedby={prefix + '-mtls-hint'}
        bind:value={() => form.get('mtls'), value => form.set('mtls', value)} />
    </Field>
  </div>
</details>
