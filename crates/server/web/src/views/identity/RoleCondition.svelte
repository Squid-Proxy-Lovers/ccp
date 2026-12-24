<script lang="ts">
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import type {Condition} from './roles';

  let {item, id}: {item: Condition<string>; id: string} = $props();
</script>

<div class="grid min-w-0 gap-3 sm:grid-cols-[9rem_minmax(0,1fr)]">
  <Field id={id + '-match'} label="Match">
    <Select id={id + '-match'} bind:value={item.mode}
      options={[{value: 'any', label: 'Any of these'}, {value: 'all', label: 'All of these'}]} />
  </Field>
  <Field id={id + '-require'} label="Required role IDs" class="min-w-0">
    <Input id={id + '-require'} bind:value={item.require} autocomplete="off" spellcheck={false}
      placeholder="No requirement" maxlength={2048} />
  </Field>
  <Field id={id + '-block'} label="Blocked role IDs" class="min-w-0 sm:col-span-2">
    <Input id={id + '-block'} bind:value={item.block} autocomplete="off" spellcheck={false}
      placeholder="None" maxlength={2048} />
  </Field>
</div>
