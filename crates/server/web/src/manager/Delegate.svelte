<script lang="ts">
  import {onMount, untrack} from 'svelte';
  import {ArrowUpRight} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import ChatGPT from './ChatGPT.svelte';
  import {briefError, reviewExcerpt, taskRoles, type Brief, type Effort, type TaskRole} from './manager';

  let {initial, effort, run, cancel}: {
    initial: Brief; effort: Effort; run: (value: Brief) => void; cancel: () => void;
  } = $props();
  let role: TaskRole = $state(untrack(() => initial.role));
  let brief = $state(untrack(() => initial.brief));
  const error = $derived(briefError(brief));
  const bytes = $derived(new TextEncoder().encode(brief.trim()).length);
  const roles = Object.keys(taskRoles) as TaskRole[];
  let field: HTMLTextAreaElement | null = $state(null);
  onMount(() => { field?.focus({preventScroll: true}); });
</script>

<form class="grid min-w-0 gap-5" onsubmit={event => {
  event.preventDefault();
  if (!error) run({role, brief: brief.trim()});
}}>
  <div class="flex items-center justify-between gap-2">
    <h3 class="section-heading">Delegate task</h3>
    <span class="inline-flex items-center gap-1.5 text-[13px]">
      <ChatGPT /> ChatGPT <span class="text-muted-foreground capitalize">{effort}</span>
    </span>
  </div>
  <fieldset class="grid min-w-0 gap-2">
    <legend class="sr-only">Specialist</legend>
    <div class="grid grid-cols-2 gap-1 rounded-xl bg-muted p-1">
      {#each roles as id}
        <label class="cursor-pointer">
          <input type="radio" name="specialist" class="peer sr-only" value={id} bind:group={role} />
          <span class="flex min-h-11 items-center justify-center rounded-lg text-sm text-muted-foreground peer-checked:bg-background peer-checked:font-medium peer-checked:text-foreground peer-checked:shadow-xs peer-focus-visible:ring-2 peer-focus-visible:ring-ring xl:min-h-9">{taskRoles[id].name}</span>
        </label>
      {/each}
    </div>
    <p class="text-[13px] leading-5 text-muted-foreground">{taskRoles[role].hint}</p>
  </fieldset>
  <div class="grid gap-2">
    <div class="flex items-center justify-between">
      <label class="font-medium" for="manager-brief">Task brief</label>
      <span class={['text-xs tabular-nums', bytes > 2000 ? 'text-destructive' : 'text-muted-foreground']}>{bytes} / 2,000 bytes</span>
    </div>
    <Textarea id="manager-brief" bind:ref={field} bind:value={brief} rows={7} required
      placeholder="What should the specialist deliver?" aria-describedby="task-sharing"
      class="max-h-[45dvh] resize-y leading-relaxed" />
    {#if bytes > 2000 && role === 'reviewer'}
      <Button variant="outline" class="justify-self-start" onclick={() => { brief = reviewExcerpt(brief); field?.focus(); }}>
        Use an excerpt instead
      </Button>
    {/if}
    {#if error && brief}<p class="text-sm text-destructive" role="alert">{error}</p>{/if}
    <p id="task-sharing" class="text-[13px] leading-5 text-muted-foreground">Run once with your ChatGPT plan. Only this brief and the selected role are shared as task input. Review the result before sharing it in a book.</p>
  </div>
  <div class="flex flex-wrap justify-end gap-2">
    <Button variant="ghost" class="max-xl:min-h-11" onclick={cancel}>Cancel</Button>
    <Button type="submit" class="max-xl:min-h-11" disabled={!!error}>Run task <ArrowUpRight aria-hidden="true" /></Button>
  </div>
</form>
