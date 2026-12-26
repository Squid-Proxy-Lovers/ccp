<script module lang="ts">
  import join from '../../../../../getting-started/join.md?raw';
  import server from '../../../../../getting-started/server.md?raw';
  import use from '../../../../../getting-started/use.md?raw';

  export const guides = [
    {path: '/admin/guides/server', label: 'Host', source: server},
    {path: '/admin/guides/join', label: 'Join', source: join},
    {path: '/admin/guides/use', label: 'Connect a tool', source: use},
  ] as const;
</script>

<script lang="ts">
  import Markdown from '../views/guidance/Markdown.svelte';
  import Appearance from './Appearance.svelte';
  import Logo from './Logo.svelte';

  let {guide}: {guide: typeof guides[number]} = $props();
  // The articles ship in the panel. Only explicit reference links leave the server.
  const root = 'https://github.com/Squid-Proxy-Lovers/ccp/blob/HEAD/';
</script>

<svelte:head><title>{guide.label} | CCP guides</title></svelte:head>

<div class="mx-auto w-full max-w-2xl px-5 py-6 sm:px-8 sm:py-10">
  <header class="flex items-center justify-between gap-4">
    <div class="flex items-center gap-2 text-lg font-medium tracking-tight">
      <Logo bare class="size-7" /> CCP guides
    </div>
    <Appearance />
  </header>
  <nav aria-label="Getting started" class="mt-6 flex flex-wrap gap-1">
    {#each guides as item (item.path)}
      <a href={item.path} aria-current={guide === item ? 'page' : undefined}
        class="inline-flex min-h-10 items-center rounded-lg px-3 text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current=page]:bg-muted aria-[current=page]:text-foreground">
        {item.label}
      </a>
    {/each}
  </nav>
  <main class="mt-9 pb-10">
    <Markdown fullPage text={guide.source.replaceAll('](../', '](' + root)} />
  </main>
</div>
