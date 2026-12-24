<script lang="ts">
  import {tick} from 'svelte';
  import {Check, ChevronDown, CircleAlert, Minus, Plus, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import Tabs from '../../lib/ui/Tabs.svelte';
  import ActionRule from './ActionRule.svelte';
  import {permissionGroups} from '../../lib/permissions';
  import RoleCondition from './RoleCondition.svelte';
  import {draftCondition, edit, preview, roleError, roleIds, serialize, validate, type Policy, type Settings} from './roles';

  let {settings, guild, busy, save}: {
    settings: Settings; guild: string; busy: boolean; save: (policy: Policy, tenant: string) => Promise<string>;
  } = $props();

  let open = $state(false);
  let draft = $state<Policy<string>>();
  let sample = $state('');
  let server = $state('');
  let saveError = $state('');
  const tenant = $derived(server.trim());
  let tab = $state('login');
  let active = $state<number | null>(null);
  let panel: HTMLDivElement;
  let adminsOpen = $state(false);
  let saving = $state(false);
  const policy = $derived(draft && serialize(draft));
  const adminCount = $derived(policy ? policy.instance.require.length + policy.instance.block.length : 0);
  const serverError = $derived(!tenant || roleError([tenant], '') ? 'Enter a numeric Discord server ID.' : '');
  const error = $derived(serverError || (policy && validate(policy, tenant)));
  const editing = $derived(tab === 'actions' && active !== null ? draft?.rules[active] : undefined);
  const untouched = $derived(editing && !editing.actions.length && !editing.condition.require && !editing.condition.block);
  const sampleIds = $derived(roleIds(sample));
  const changes = $derived(tenant !== guild || JSON.stringify(policy) !== JSON.stringify(serialize(edit(settings.policy))));
  const warnSignOut = $derived(changes && !error && !saveError);
  const sections = [{value: 'login', label: 'Sign-in'}, {value: 'actions', label: 'Actions'}, {value: 'preview', label: 'Preview'}];

  function start() {
    draft = edit(settings.policy);
    sample = '';
    server = guild;
    saveError = '';
    tab = 'login';
    active = null;
    adminsOpen = false;
    open = true;
  }

  async function submit() {
    if (!policy || !changes || busy || error || saveError || saving) return;
    saving = true;
    try {
      saveError = await save(policy, tenant);
      if (!saveError) open = false;
    } finally {
      saving = false;
    }
  }

  async function add() {
    if (!draft || draft.rules.length >= 32) return;
    active = draft.rules.length;
    draft.rules.push({condition: draftCondition(), actions: []});
    const id = 'rule-' + draft.rules.length;
    await tick();
    document.getElementById(id + '-require')?.focus();
  }

  async function remove(index: number) {
    if (!draft) return;
    draft.rules.splice(index, 1);
    if (active === index) active = null;
    else if (active !== null && active > index) active--;
    await tick();
    (document.getElementById('rule-' + (index + 1)) ?? document.getElementById('add-rule'))?.focus();
  }
</script>

{#snippet outcome(pass: boolean)}
  <dd class={['flex items-center gap-1.5 font-medium', pass ? 'text-success-text' : 'text-muted-foreground']}>
    {#if pass}<Check class="size-4" aria-hidden="true" />Passes
    {:else}<Minus class="size-4" aria-hidden="true" />Blocked{/if}
  </dd>
{/snippet}

<Button size="sm" class="min-h-10" variant="outline" disabled={busy} onclick={start}>Role rules</Button>
<Dialog bind:open title="Discord role rules" description={guild ? 'Server ' + guild : undefined}>
  {#snippet navigation()}
    <Tabs bind:value={tab} items={sections} label="Role settings"
      onchange={() => panel.parentElement?.scrollTo(0, 0)}
      class="h-10 w-full [&_button]:flex-1 [&_button]:justify-center [&_button]:px-1" />
  {/snippet}
  <div bind:this={panel} class="min-w-0 space-y-5 text-sm" inert={busy} role="tabpanel"
    aria-label={sections.find(section => section.value === tab)?.label}>
    {#if draft && policy}
      {#if !guild}
        <Field id="server-id" label="Discord server ID" hint="Only members of this server can sign in. Switching servers later requires removing the provider.">
          <Input id="server-id" bind:value={server} maxlength={20} inputmode="numeric" autocomplete="off" />
        </Field>
      {/if}
      {#if tab === 'login'}
        <RoleCondition item={draft.login} id="login" />
        <div class="space-y-2">
          <details class="group" bind:open={adminsOpen}>
            <summary class="flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-md font-medium focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none [&::-webkit-details-marker]:hidden">
              Instance admin roles
              <span class="ml-auto text-[13px] font-normal text-muted-foreground">{adminCount ? adminCount + (adminCount === 1 ? ' role' : ' roles') : 'Optional'}</span>
              <ChevronDown class="size-4 shrink-0 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
            </summary>
            <p class="mb-2 text-[13px] text-muted-foreground">Instance admins must also meet these requirements.</p>
            <div class="pb-4"><RoleCondition item={draft.instance} id="instance" /></div>
          </details>
          <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 gap-y-1">
            <label for="role-minutes" class="font-medium">Session length</label>
            <Select id="role-minutes" value={String(draft.minutes)}
              onchange={e => { if (draft) draft.minutes = Number(e.currentTarget.value); }}
              options={Array.from({length: 15}, (_, i) => ({value: String(i + 1), label: (i + 1) + (i ? ' minutes' : ' minute')}))} />
            <p class="col-span-2 text-[13px] text-muted-foreground">Roles refresh at sign-in.</p>
          </div>
        </div>
      {:else if tab === 'actions'}
        <div class="space-y-1">
          <h3 class="font-semibold">Workspace actions</h3>
          {#if draft.rules.length}
            <p class="text-muted-foreground">Each action requires CCP permission and all its rules.
              <strong class="font-medium text-warning-text">A failed rule also locks owner tools.</strong>
            </p>
          {:else}
            <p class="text-muted-foreground">Require roles for specific actions, like publishing guidance or inviting clients.</p>
          {/if}
        </div>
        {#if draft.rules.length}
          <div class="space-y-2">
            {#each draft.rules as rule, index (rule)}
              <ActionRule {rule} number={index + 1} opened={active === index}
                toggle={() => active = active === index ? null : index} remove={() => remove(index)} />
            {/each}
          </div>
        {/if}
        <Button id="add-rule" variant="outline" onclick={add} disabled={draft.rules.length >= 32}>
          <Plus aria-hidden="true" />Add rule
        </Button>
      {:else}
        {@const invalid = roleError(sampleIds, tenant)}
        {@const result = preview(policy, sampleIds)}
        <Field label="Test role IDs" id="sample-roles" hint="Leave blank to test a member with no roles.">
          <Textarea id="sample-roles" rows={1} class="min-h-10! max-h-28 field-sizing-content resize-none leading-6 tabular-nums"
            bind:value={sample} autocomplete="off" spellcheck={false} placeholder="Paste role IDs" maxlength={8192} />
        </Field>
        <div class="grid gap-5" aria-live="polite">
          {#if invalid}
            <p class="text-destructive">{invalid}</p>
          {:else if !error}
            <dl class="grid grid-cols-[1fr_auto] items-center gap-3">
              <dt>Workspace sign-in</dt>{@render outcome(result.login)}
              <dt>Instance sign-in</dt>{@render outcome(result.instance)}
            </dl>
            {#if result.login && result.denied.length}
              <div>
                <h3 class="mb-2 font-semibold">Blocked actions</h3>
                <ul class="grid gap-1.5 text-muted-foreground sm:grid-cols-2">
                  {#each permissionGroups as group}
                    {#each group.actions as [action, label]}
                      {#if result.denied.includes(action)}<li>{label}</li>{/if}
                    {/each}
                  {/each}
                  <li>Owner tools</li>
                </ul>
              </div>
            {/if}
            <p class="text-[13px] text-muted-foreground">This preview checks roles only. The linked key still limits access.</p>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    <div class="flex flex-wrap items-center justify-end gap-x-3 gap-y-2">
      {#if saveError || (error && !untouched && (server || guild))}
        <p role="alert" class="mr-auto flex items-start gap-2 text-[13px] font-medium leading-5 text-warning-text">
          <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {saveError || error}
        </p>
      {:else if warnSignOut}
        <p id="role-signout" role="status" class="mr-auto flex items-start gap-2 text-[13px] font-medium leading-5 text-warning-text">
          <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          Saving ends all Discord sessions in CCP.
        </p>
      {/if}
      <div class="flex justify-end gap-2">
        <Button variant="ghost" class="min-h-10" disabled={busy} onclick={() => open = false}>Cancel</Button>
        <Button class="min-h-10" busy={saving} aria-describedby={warnSignOut ? 'role-signout' : undefined}
          disabled={!policy || !changes || !!error || !!saveError || busy} onclick={submit}>Save rules</Button>
      </div>
    </div>
  {/snippet}
</Dialog>
