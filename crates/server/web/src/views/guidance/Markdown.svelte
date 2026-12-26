<script lang="ts">
  import type {Token, Tokens} from 'marked';
  import {ImageOff} from '@lucide/svelte';
  import {MAX_BYTES, bytes} from './guidance';
  import {builtins, markdownTokens, webLink} from './markdown';

  let {text, fullPage = false}: {text: string; fullPage?: boolean} = $props();
  const headings = ['h1', 'h2', 'h3', 'h4', 'h5', 'h6'] as const;
  const parsed = $derived(text.length <= MAX_BYTES && bytes(text) <= MAX_BYTES ? markdownTokens(text) : null);
  const alignment = (cell: Tokens.TableCell) => cell.align === 'center' ? 'text-center' : cell.align === 'right' ? 'text-right' : 'text-left';
</script>

<!-- Only these elements are rendered. Raw HTML stays text and images never fetch. -->
{#snippet render(tokens: Token[], depth = 0)}
  {#each builtins(tokens) as token, i (i)}
    {#if depth >= 24}
      {token.raw}
    {:else if token.type === 'heading'}
      <svelte:element this={headings[token.depth + (fullPage ? -1 : 1)] ?? 'h6'}
        class={['font-semibold tracking-tight text-balance', fullPage
          ? token.depth === 1 ? 'stage-heading' : 'mt-9 text-xl'
          : token.depth === 1 ? 'text-base' : token.depth === 2 ? 'text-[15px] leading-6' : 'text-sm leading-6']}>
        {@render render(token.tokens, depth + 1)}
      </svelte:element>
    {:else if token.type === 'paragraph'}
      <p>{@render render(token.tokens, depth + 1)}</p>
    {:else if token.type === 'text' && token.tokens}
      {@render render(token.tokens, depth + 1)}
    {:else if token.type === 'text' || token.type === 'escape'}
      {token.text}
    {:else if token.type === 'html'}
      <span class="whitespace-pre-wrap">{token.raw}</span>
    {:else if token.type === 'strong'}
      <strong class="font-semibold">{@render render(token.tokens, depth + 1)}</strong>
    {:else if token.type === 'em'}
      <em>{@render render(token.tokens, depth + 1)}</em>
    {:else if token.type === 'del'}
      <del>{@render render(token.tokens, depth + 1)}</del>
    {:else if token.type === 'list'}
      <svelte:element this={token.ordered ? 'ol' : 'ul'} start={token.start || undefined}
        class={['space-y-2 ps-6 marker:text-muted-foreground', token.ordered ? 'list-decimal' : 'list-disc']}>
        {#each token.items as item, index (index)}
          <li class={item.task ? '-ms-6 list-none' : ''}>{@render render(item.tokens, depth + 1)}</li>
        {/each}
      </svelte:element>
    {:else if token.type === 'checkbox'}
      <input type="checkbox" class="me-2 align-middle accent-primary" disabled checked={token.checked} aria-label={token.checked ? 'Completed' : 'Incomplete'} />
    {:else if token.type === 'blockquote'}
      <blockquote class="space-y-2 ps-4 text-muted-foreground italic">{@render render(token.tokens, depth + 1)}</blockquote>
    {:else if token.type === 'code'}
      <pre class="rounded-lg bg-foreground/[0.06] p-3 font-mono text-[13px] leading-6 whitespace-pre-wrap"><code>{token.text}</code></pre>
    {:else if token.type === 'codespan'}
      <code class="rounded bg-foreground/[0.08] px-1 py-0.5 font-mono text-[0.88em]">{token.text}</code>
    {:else if token.type === 'link'}
      {@const url = webLink(token.href)}
      {#if url}
        <a href={url} title={token.title ?? url} rel="noopener noreferrer" target="_blank" class="text-primary-ink underline underline-offset-4">{@render render(token.tokens, depth + 1)}</a>
      {:else}
        {@render render(token.tokens, depth + 1)}
      {/if}
    {:else if token.type === 'image'}
      <span class="text-muted-foreground"><ImageOff class="me-1 inline size-4" aria-hidden="true" />{token.text || 'Image'}</span>
    {:else if token.type === 'table'}
      <!-- The focusable preview owns scrolling in both directions. -->
      <div>
        <table class="w-full text-sm">
          <thead><tr>
            {#each token.header as cell, col (col)}
              <th scope="col" class={['bg-foreground/5 px-3 py-2 font-semibold', alignment(cell)]}>{@render render(cell.tokens, depth + 1)}</th>
            {/each}
          </tr></thead>
          <tbody>
            {#each token.rows as row, index (index)}
              <tr>
                {#each row as cell, col (col)}
                  <td class={['px-3 py-2 align-top', alignment(cell)]}>{@render render(cell.tokens, depth + 1)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if token.type === 'hr'}
      <hr class="border-border" />
    {:else if token.type === 'br'}
      <br />
    {/if}
  {/each}
{/snippet}

<div dir="auto" class="max-w-prose space-y-4 text-[15px] leading-6 [overflow-wrap:anywhere] [&_li>ul]:mt-2 [&_li>ol]:mt-2 [&_:is(h3,h4,h5,h6):not(:first-child)]:mt-8">
  {#if parsed}
    {@render render(parsed)}
  {:else}
    <p class="whitespace-pre-wrap">{text}</p>
  {/if}
</div>
