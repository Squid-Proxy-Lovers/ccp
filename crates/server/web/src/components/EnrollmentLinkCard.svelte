<script lang="ts">
  import {tick} from 'svelte';
  import {Check, ChevronDown, Copy, Eye, EyeOff, ShieldAlert, Terminal} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Input from '../lib/ui/Input.svelte';
  import SecretField from '../lib/ui/SecretField.svelte';
  import Command from '../lib/ui/Command.svelte';
  import {parseEnrollmentLink, enrollmentCommand} from '../lib/enrollment_link.js';

  let {value, ondismiss, variant = 'issued'}: {value: string; ondismiss?: () => void; variant?: 'issued' | 'join'} = $props();
  const prefix = $derived(value.slice(0, value.indexOf('#') + 1));
  const command = $derived(enrollmentCommand(parseEnrollmentLink(value)));
  let hiddenPrompt = $state(false);
  let revealed = $state(false);
  let commandField = $state<HTMLInputElement | null>(null);
  let copied = $state(false);
  let message = $state('');
  let copying = $state(false);

  function linkCopied(ok: boolean) {
    copied = false;
    message = ok ? (variant === 'issued' ? 'Enrollment link copied. Share it privately.' : 'Link copied.')
      : 'Clipboard unavailable. Copy the selected link manually.';
  }

  async function switchMethod() {
    hiddenPrompt = !hiddenPrompt;
    revealed = false;
    copied = false;
    message = '';
    await tick();
    document.getElementById('join-method')?.focus();
  }

  async function copyCommand() {
    if (copying) return;
    copying = true;
    message = '';
    try {
      await navigator.clipboard.writeText(command);
      copied = true;
      revealed = false;
      if (variant === 'issued') message = 'Command copied. It contains the private link.';
    } catch {
      copied = false;
      revealed = true;
      message = 'Clipboard unavailable. Copy the selected command manually.';
      await tick();
      commandField?.focus();
      commandField?.select();
    } finally {
      copying = false;
    }
  }
</script>

<section aria-label="Private enrollment link" class={['grid grid-cols-1', variant === 'issued' && 'gap-4 rounded-lg border bg-card p-4']}>
  {#if variant === 'issued'}
    <div class="flex gap-2.5">
      <ShieldAlert class="mt-0.5 size-4 shrink-0 text-warning-text" aria-hidden="true" />
      <div class="space-y-0.5">
        <h3 class="text-sm font-semibold">This enrollment link is shown once</h3>
        <p class="text-sm text-muted-foreground">Anyone with this link can join until it expires or you revoke it. Share it privately.</p>
      </div>
    </div>
    <SecretField id="enrollment-link-value" label="Enrollment link" {prefix} {value} oncopy={linkCopied} />
    <div class="grid gap-1.5">
      <p class="text-sm text-muted-foreground">The recipient runs this and pastes the link at the hidden prompt:</p>
      <Command command="ccp enroll" />
    </div>
    <details class="group text-sm">
      <summary class="flex min-h-10 w-fit cursor-pointer list-none items-center gap-2 rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        One-line command for sh, bash or zsh
        <ChevronDown class="size-3.5 shrink-0 group-open:rotate-180" aria-hidden="true" />
      </summary>
      <div class="mt-1 grid grid-cols-1 gap-3">
        <p class="text-muted-foreground">For long links, pipe a private file into <code class="whitespace-nowrap text-foreground">ccp enroll -</code>.</p>
        <p class="text-muted-foreground">The command can expose your link in shell history and process listings.</p>
        <div><Button variant="outline" size="sm" busy={copying} onclick={copyCommand}>Copy one-line command</Button></div>
        {#if revealed}
          <Input id="enrollment-link-command" bind:ref={commandField} readonly value={command} autocomplete="off" spellcheck={false}
            aria-label="Join command" class="font-mono text-xs" />
        {/if}
      </div>
    </details>
  {:else if hiddenPrompt}
    <div class="grid grid-cols-1 gap-5">
      <div class="grid gap-2">
        <h2 id="join-method" tabindex="-1" class="text-sm font-medium outline-none">Run in your terminal</h2>
        <Command command="ccp enroll" />
      </div>
      <div class="grid grid-cols-1 gap-2">
        <h2 class="text-sm font-medium">Paste this link at the hidden prompt</h2>
        <SecretField id="enrollment-link-value" label="Enrollment link" inlineLink {value} oncopy={linkCopied} />
      </div>
      <p class="text-sm text-muted-foreground">If <code>ccp</code> is unavailable, run <code class="whitespace-nowrap">ccp-client enroll</code>. For long links, pipe a private file to <code class="whitespace-nowrap">ccp enroll -</code>.</p>
    </div>
  {:else}
    <h2 id="join-method" tabindex="-1" class="text-sm font-medium outline-none">Run in sh, bash or zsh</h2>
    <div class="mt-2 flex h-12 min-w-0 items-center gap-3 rounded-md border border-input bg-background pr-1 pl-4 focus-within:border-ring dark:bg-input/30">
      <span class="font-mono text-sm text-muted-foreground select-none" aria-hidden="true">$</span>
      {#if revealed}
        <input bind:this={commandField} class="min-w-0 flex-1 font-mono text-sm outline-none" readonly value={command}
          aria-label="Join command" autocomplete="off" spellcheck={false} onfocus={event => event.currentTarget.select()} />
      {:else}
        <code class="min-w-0 flex-1 truncate text-sm select-none">ccp enroll <span class="text-muted-foreground" aria-hidden="true">'••••••'</span><span class="sr-only">with your private link</span></code>
      {/if}
      <button type="button" class="grid size-10 shrink-0 cursor-pointer place-items-center rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
        aria-label={revealed ? 'Hide join command' : 'Show join command'} aria-pressed={revealed} onclick={() => { revealed = !revealed; message = ''; }}>
        {#if revealed}<EyeOff class="size-4" aria-hidden="true" />{:else}<Eye class="size-4" aria-hidden="true" />{/if}
      </button>
    </div>
    <p id="command-warning" class="mt-2 text-sm text-pretty text-muted-foreground">Shell history and process lists may show your private link.</p>
    <Button class="mt-5 h-11 w-full" busy={copying} onclick={copyCommand} aria-describedby="command-warning" aria-live="polite">
      {#if copied}<Check aria-hidden="true" /> Command copied{:else}<Copy aria-hidden="true" /> Copy join command{/if}
    </Button>
  {/if}
  <p role="status" class={['text-sm text-muted-foreground empty:hidden', variant === 'join' && 'mt-2']}>{message}</p>
  {#if variant === 'join'}
    <button type="button" disabled={copying} onclick={switchMethod}
      class="mt-3 inline-flex min-h-10 cursor-pointer items-center justify-self-center gap-2 rounded text-sm font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
      <Terminal class="size-4" aria-hidden="true" />
      {hiddenPrompt ? 'Use one command' : 'Use a hidden prompt'}
    </button>
  {:else if ondismiss}
    <div><Button variant="ghost" size="sm" class="-ml-2" onclick={ondismiss}>I've saved the link, dismiss</Button></div>
  {/if}
</section>
