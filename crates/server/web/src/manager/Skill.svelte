<script lang="ts">
  import {onMount, untrack} from 'svelte';
  import Button from '../lib/ui/Button.svelte';
  import Select from '../lib/ui/Select.svelte';
  import {app} from '../lib/app.svelte';
  import {activeWorkspace, type Skill} from './manager';

  let {skills, suggested, confirm, cancel}: {
    skills: Skill[]; suggested?: Skill; confirm: (skill: Skill) => void; cancel: () => void;
  } = $props();
  const workspace = $derived(activeWorkspace(app));
  const actions: Record<Skill, string> = {
    grants: 'List client grants', guidance: 'Read guidance', invitations: 'List invitations',
    shelves: 'Check configured shelf state', workspaces: 'List workspaces',
  };
  let selected = $state(untrack(() => suggested ?? skills[0]));
  onMount(() => document.getElementById('manager-skill')?.focus());
</script>

<section class="grid gap-4 leading-relaxed">
  <h3 class="font-semibold">Review CLI skill</h3>
  <div class="grid gap-1.5">
    <label for="manager-skill" class="text-[13px] font-medium">Read-only command</label>
    <Select id="manager-skill" bind:value={selected} class="max-xl:[&>select]:h-11"
      options={skills.map(value => ({value, label: actions[value]}))} />
  </div>
  <div class="grid gap-1 text-[13px]">
    <p>Instance <code class="block text-xs text-muted-foreground">{app.session?.instance_id}</code></p>
    {#if workspace}
      <p>Workspace <code class="block text-xs text-muted-foreground">{workspace.id}</code></p>
    {/if}
    {#if selected === 'shelves'}<p>The operator selects the shelf in the host terminal.</p>{/if}
  </div>
  <p>This runs a read-only command on the CCP host using a separately configured operator key.
    Only the status returns to Manager. Command output stays on the host.</p>
  <div class="flex flex-wrap justify-end gap-2">
    <Button class="max-xl:min-h-11" variant="outline" onclick={cancel}>Cancel</Button>
    <Button class="max-xl:min-h-11" disabled={!selected || !skills.includes(selected)}
      onclick={() => selected && confirm(selected)}>Confirm CLI skill</Button>
  </div>
</section>
