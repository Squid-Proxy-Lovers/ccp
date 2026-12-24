<script lang="ts">
  import {tick} from 'svelte';
  import {ChevronDown, Plus, ShieldCheck, Trash2} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Tabs from '../../lib/ui/Tabs.svelte';
  import {actionNames, permissionGroups} from '../../lib/permissions';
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
  const policy = $derived(draft && serialize(draft));
  const serverError = $derived(!tenant || roleError([tenant], '') ? 'Enter a numeric Discord server ID.' : '');
  const error = $derived(serverError || (policy && validate(policy, tenant)));
  const sampleIds = $derived(roleIds(sample));
  const changes = $derived(tenant !== guild || JSON.stringify(policy) !== JSON.stringify(serialize(edit(settings.policy))));
  const sections = [{value: 'login', label: 'Sign-in'}, {value: 'actions', label: 'Actions'}, {value: 'preview', label: 'Preview'}];

  function start() {
    draft = edit(settings.policy);
    sample = '';
    server = guild;
    saveError = '';
    tab = 'login';
    open = true;
  }
  async function submit() {
    if (policy && changes && !busy && !error && !saveError) {
      saveError = await save(policy, tenant);
      if (!saveError) open = false;
    }
  }
  async function add() {
    if (!draft || draft.rules.length >= 32) return;
    draft.rules.push({condition: draftCondition(), actions: []});
    const id = 'rule-' + draft.rules.length;
    await tick();
    document.getElementById(id + '-require')?.focus();
  }
</script>

<Button variant="outline" disabled={busy} onclick={start}><ShieldCheck aria-hidden="true" />Role rules</Button>
<Dialog bind:open size="lg" title="Discord role rules" description={guild ? 'Server ' + guild : undefined}>
  {#if draft && policy}
    {#if !guild}
      <Field id="server-id" label="Discord server ID" hint="Saving restricts sign-in to this server and keeps existing links. To switch servers later, you’ll need to remove the provider.">
        <Input id="server-id" bind:value={server} maxlength={20} inputmode="numeric" autocomplete="off" />
      </Field>
    {/if}
    <Tabs bind:value={tab} items={sections} label="Role settings" class="max-w-full [&_button]:px-2 sm:[&_button]:px-4" />
    <div class="min-w-0 space-y-5 text-sm" inert={busy} role="tabpanel" aria-label={sections.find(section => section.value === tab)?.label}>
      {#if tab === 'login'}
        <div class="space-y-3">
          <div class="space-y-1">
            <h3 class="text-base font-medium">All Discord sign-ins</h3>
            <p class="text-muted-foreground">Paste role IDs separated by commas. Blocked roles always win.</p>
          </div>
          <RoleCondition item={draft.login} id="login" />
        </div>
        <details class="group">
          <summary class="flex min-h-10 cursor-pointer list-none items-center justify-between gap-2 rounded-lg bg-muted/60 px-3 py-2 font-medium [&::-webkit-details-marker]:hidden">
            Extra roles for instance admins
            <ChevronDown class="size-4 shrink-0 group-open:rotate-180" aria-hidden="true" />
          </summary>
          <div class="pt-3"><RoleCondition item={draft.instance} id="instance" /></div>
        </details>
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <label for="role-minutes" class="font-medium">Session length</label>
            <p class="text-[13px] text-muted-foreground">Roles refresh at the next Discord sign-in.</p>
          </div>
          <Select id="role-minutes" value={String(draft.minutes)}
            onchange={e => { if (draft) draft.minutes = Number(e.currentTarget.value); }}
            options={Array.from({length: 15}, (_, i) => ({value: String(i + 1), label: (i + 1) + (i ? ' minutes' : ' minute')}))} />
        </div>
      {:else if tab === 'actions'}
        <div class="space-y-1">
          <h3 class="text-base font-medium">Workspace actions</h3>
          <p class="leading-relaxed text-muted-foreground">Members need CCP permission and must pass every rule for the action. Failing a rule also locks owner tools for that session.</p>
        </div>
        {#each draft.rules as rule, index (rule)}
          {@const id = 'rule-' + (index + 1)}
          <div class="space-y-3">
            <div class="flex items-center justify-between gap-2">
              <h4 class="font-medium">Rule {index + 1}</h4>
              <Button variant="ghost" size="sm" aria-label={'Remove rule ' + (index + 1)}
                onclick={() => draft?.rules.splice(index, 1)}><Trash2 aria-hidden="true" />Remove</Button>
            </div>
            <RoleCondition item={rule.condition} {id} />
            <details class="group">
              <summary class="flex min-h-10 cursor-pointer list-none items-center justify-between gap-2 rounded-lg bg-muted/60 px-3 py-2 font-medium [&::-webkit-details-marker]:hidden">
                <span>{rule.actions.length ? rule.actions.length + ' selected' : 'Choose actions'}</span>
                <ChevronDown class="size-4 shrink-0 group-open:rotate-180" aria-hidden="true" />
              </summary>
              <div class="grid gap-x-5 gap-y-4 pt-4 sm:grid-cols-2">
                {#each permissionGroups as group}
                  <fieldset class="min-w-0">
                    <legend class="mb-1 font-medium">{group.label}</legend>
                    {#each group.actions as [value, label]}
                      <label class="flex min-h-9 cursor-pointer items-center gap-2 text-sm">
                        <input type="checkbox" class="size-4 shrink-0 accent-primary" {value} bind:group={rule.actions} />{label}
                      </label>
                    {/each}
                  </fieldset>
                {/each}
              </div>
            </details>
            {#if rule.actions.length}
              <p class="text-[13px] text-muted-foreground">{actionNames(rule.actions)}</p>
            {/if}
          </div>
        {/each}
        <Button variant="outline" onclick={add} disabled={draft.rules.length >= 32}><Plus aria-hidden="true" />Add rule</Button>
      {:else}
        {@const invalid = roleError(sampleIds, tenant)}
        {@const result = preview(policy, sampleIds)}
        <Field label="Test role IDs" id="sample-roles" hint="Leave blank to test a member without roles. This preview stays in your browser.">
          <Input id="sample-roles" bind:value={sample} autocomplete="off" spellcheck={false} placeholder="Paste role IDs" maxlength={8192} />
        </Field>
        <div aria-live="polite">
          {#if invalid}
            <p class="text-destructive">{invalid}</p>
          {:else if !error}
            <dl class="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-x-4 gap-y-3 sm:grid-cols-[auto_minmax(0,1fr)]">
              <dt>Workspace sign-in</dt><dd class="font-medium">{result.login ? 'Passes' : 'Blocked'}</dd>
              <dt>Instance sign-in</dt><dd class="font-medium">{result.instance ? 'Passes' : 'Blocked'}</dd>
              {#if result.login}
                <dt>Blocked actions</dt><dd class="font-medium">{result.denied.length ? actionNames(result.denied) + ' and owner tools' : 'None'}</dd>
              {/if}
            </dl>
            <p class="mt-4 text-muted-foreground">A linked key is still required. Its permissions set the access limit.</p>
          {/if}
        </div>
      {/if}
      {#if saveError || (error && (server || guild))}
        <p role="alert" class="text-warning-text">{saveError || error}</p>
      {/if}
      <p class="text-[13px] text-muted-foreground">Saving signs out Discord sessions. Direct keys and Slack are unchanged.</p>
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" disabled={busy} onclick={() => open = false}>Cancel</Button>
    <Button disabled={!policy || !changes || !!error || !!saveError || busy} onclick={submit}>Save rules</Button>
  {/snippet}
</Dialog>
