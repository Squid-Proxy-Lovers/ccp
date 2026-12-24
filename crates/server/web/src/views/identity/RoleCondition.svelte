<script lang="ts">
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {roleIds, type Condition} from './roles';

  let {item, id}: {item: Condition<string>; id: string} = $props();
  const multiple = $derived(roleIds(item.require).length > 1);
  const fieldStyle = 'min-h-10! max-h-28 field-sizing-content resize-none leading-6 tabular-nums [overflow-wrap:anywhere]';
</script>

<div class="grid min-w-0 gap-4">
  <div class="grid min-w-0 gap-1">
    <div class="flex min-h-9 items-center justify-between gap-2">
      <label class="font-semibold" for={id + '-require'}>Required role IDs</label>
      {#if multiple}
        <fieldset class="flex shrink-0 gap-1 text-[13px]">
          <legend class="sr-only">Match required roles</legend>
          {#each ['any', 'all'] as mode}
            <label class="cursor-pointer">
              <input type="radio" name={id + '-match'} class="peer sr-only" bind:group={item.mode} value={mode} />
              <span class="grid h-9 min-w-11 place-items-center rounded-md text-muted-foreground hover:text-foreground peer-checked:bg-muted peer-checked:font-semibold peer-checked:text-foreground peer-focus-visible:ring-2 peer-focus-visible:ring-ring">
                {mode === 'any' ? 'Any' : 'All'}
              </span>
            </label>
          {/each}
        </fieldset>
      {/if}
    </div>
    <Textarea id={id + '-require'} class={fieldStyle} rows={1} bind:value={item.require} autocomplete="off"
      placeholder="Paste comma-separated IDs" spellcheck={false} maxlength={2048} />
  </div>
  <div class="grid min-w-0 gap-2">
    <label class="font-semibold" for={id + '-block'}>Blocked role IDs</label>
    <Textarea id={id + '-block'} class={fieldStyle} rows={1} bind:value={item.block} autocomplete="off"
      placeholder="None" aria-describedby={item.block ? id + '-hint' : undefined} spellcheck={false} maxlength={2048} />
    {#if item.block}
      <p id={id + '-hint'} class="text-[13px] text-muted-foreground">Blocked roles take priority.</p>
    {/if}
  </div>
</div>
