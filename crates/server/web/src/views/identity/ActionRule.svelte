<script lang="ts">
  import {ChevronDown, Trash2} from '@lucide/svelte';
  import {permissionGroups, actionNames} from '../../lib/permissions';
  import Button from '../../lib/ui/Button.svelte';
  import RoleCondition from './RoleCondition.svelte';
  import {roleIds, type Policy} from './roles';

  let {rule, number, opened, toggle, remove}: {
    rule: Policy<string>['rules'][number]; number: number; opened: boolean; toggle: () => void; remove: () => void;
  } = $props();

  const id = $derived('rule-' + number);
  const required = $derived(roleIds(rule.condition.require).length);
  const blocked = $derived(roleIds(rule.condition.block).length);
  const summary = $derived([
    required && (required === 1 ? '1 required' : (rule.condition.mode === 'all' ? 'All ' : 'Any of ') + required + ' required'),
    blocked && blocked + ' blocked',
  ].filter(Boolean).join(', '));
</script>

<div>
  <div class="flex min-h-11 items-center gap-2">
    <button type="button" id={id} aria-expanded={opened} aria-controls={id + '-fields'} onclick={toggle}
      class="flex min-h-11 min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md text-left focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
      <ChevronDown aria-hidden="true" class={['size-4 shrink-0 text-muted-foreground', !opened && '-rotate-90']} />
      <span class="min-w-0">
        <span class="block truncate font-semibold">{rule.actions.length ? actionNames(rule.actions) : 'Rule ' + number}</span>
        {#if !opened}<span class="text-[13px] text-muted-foreground">{summary || 'Choose roles'}</span>{/if}
      </span>
    </button>
    <Button variant="ghost" size="icon" aria-label={'Remove rule ' + number} title="Remove rule" onclick={remove}
      class="size-11 text-muted-foreground hover:text-destructive"><Trash2 aria-hidden="true" /></Button>
  </div>

  <div id={id + '-fields'} hidden={!opened}>
    {#if opened}
      <div class="grid gap-4 pb-3">
        <RoleCondition item={rule.condition} {id} />
        <div>
          <h4 class="mb-1 font-semibold">Actions</h4>
          {#each permissionGroups as group}
            {@const selected = group.actions.filter(([value]) => rule.actions.includes(value)).length}
            <details class="group">
              <summary class="flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-md text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none [&::-webkit-details-marker]:hidden">
                <ChevronDown class="size-4 shrink-0 -rotate-90 group-open:rotate-0" aria-hidden="true" />
                <span class="text-foreground">{group.label}</span>
                <span class="ml-auto text-[13px] tabular-nums">{selected} of {group.actions.length}</span>
              </summary>
              <fieldset class="grid min-w-0 gap-x-4 pb-2 pl-6 sm:grid-cols-2">
                <legend class="sr-only">{group.label}</legend>
                {#each group.actions as [value, label]}
                  <label class="flex min-h-11 cursor-pointer items-center gap-2 sm:min-h-9">
                    <input type="checkbox" class="size-4 shrink-0 accent-primary" {value} bind:group={rule.actions} />{label}
                  </label>
                {/each}
              </fieldset>
            </details>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>
