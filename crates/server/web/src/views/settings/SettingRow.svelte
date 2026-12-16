<script lang="ts">
  import type {Snippet} from 'svelte';
  import type {Timer} from '@lucide/svelte';

  let {icon: Icon, title, description, action, children, destructive = false}: {
    icon: typeof Timer; title: string; description: Snippet; action?: Snippet; children?: Snippet; destructive?: boolean;
  } = $props();
  const id = $props.id();
</script>

<section aria-labelledby={id}
  class="grid min-w-0 grid-cols-[1.25rem_minmax(0,1fr)] items-center gap-x-3 gap-y-3 @min-[39rem]:grid-cols-[1.25rem_minmax(0,1fr)_auto] @min-[39rem]:gap-x-4">
  <Icon aria-hidden="true" class={['mt-0.5 size-5 self-start', destructive ? 'text-destructive' : 'text-muted-foreground']} />
  <div class="min-w-0 space-y-1">
    <h2 {id} class="text-base font-semibold tracking-tight">{title}</h2>
    <div class="max-w-prose text-sm leading-relaxed text-pretty text-muted-foreground [&_strong]:font-semibold [&_strong]:text-foreground">
      {@render description()}
    </div>
  </div>
  {#if action}
    <div class="col-start-2 flex min-w-0 flex-wrap items-center gap-2 empty:hidden @min-[39rem]:col-start-3 @min-[39rem]:justify-self-end">
      {@render action()}
    </div>
  {/if}
  {#if children}
    <div class="col-span-full min-w-0 space-y-4 text-sm leading-relaxed @min-[39rem]:pl-9 [&:not(:has(>*))]:hidden">
      {@render children()}
    </div>
  {/if}
</section>
