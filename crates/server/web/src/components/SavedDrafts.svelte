<script lang="ts">
  // A changed revision, missing target or non-editable form leaves its copy
  // available here. Restoring an editor removes just that editor's record.
  import {ChevronDown, Copy} from '@lucide/svelte';
  import {app} from '../lib/app.svelte';
  import {draftPreview} from '../lib/drafts.js';
  import {viewLifetime} from '../lib/viewLifecycle.js';
  import Button from '../lib/ui/Button.svelte';

  const scoped = viewLifetime(app);
  const saved = $derived(Object.entries(app.drafts).filter(([key, record]) =>
    key.startsWith('saved:') && record.view === app.view &&
    record.workspaceId === (app.view === 'global-guidance' ? '' : app.workspace?.id ?? '')));

  async function discard(key: string, record: Record<string, string>) {
    const visit = scoped();
    if (!await visit.confirmAction({
      title: 'Discard saved draft?', body: 'This removes the copy in this tab.', confirm: 'Discard draft', destructive: true,
    })) return;
    if (visit.isCurrent() && visit.peekFormDraft(key) === record) visit.dropFormDraft(key);
  }
</script>

{#each saved as [key, record] (key)}
  {@const text = draftPreview(record.text ?? '')}
  <details class="group mb-5 text-sm">
    <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
      {record.label} in this tab <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
    </summary>
    <p class="my-3 max-h-48 overflow-auto leading-relaxed whitespace-pre-wrap select-all [overflow-wrap:anywhere]">{text}</p>
    <div class="flex flex-wrap gap-2">
      <Button variant="outline" onclick={() => scoped().copyText(text)}><Copy aria-hidden="true" /> Copy draft</Button>
      <Button variant="ghost" class="text-destructive" onclick={() => void discard(key, record)}>Discard draft</Button>
    </div>
  </details>
{/each}
