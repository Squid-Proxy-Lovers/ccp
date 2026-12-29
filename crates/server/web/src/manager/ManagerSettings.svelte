<script lang="ts">
  import {Settings, X, Plug, ArrowUpRight} from '@lucide/svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import type {ManagerPreferences, Provider, ReplyStyle} from './manager';
  import {providers} from './manager';
  import ChatGPT from './ChatGPT.svelte';

  let {preferences = $bindable(), local, connectors, provider, waiting, oncontext, onconnect, ondisconnect}: {
    preferences: ManagerPreferences;
    local: boolean; connectors: boolean; provider?: Provider; waiting: boolean;
    oncontext: (include: boolean) => void;
    onconnect: () => void;
    ondisconnect: () => void;
  } = $props();

  const styles: {id: ReplyStyle; label: string}[] = [
    {id: 'concise', label: 'Concise'}, {id: 'balanced', label: 'Balanced'}, {id: 'detailed', label: 'Detailed'},
  ];
  const row = 'flex min-h-11 w-full cursor-pointer items-center justify-between gap-3 rounded-lg px-2 py-1.5 text-left text-sm hover:bg-muted focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-50';
</script>

{#snippet switchTrack(on: boolean)}
  <span aria-hidden="true" class={['flex h-5 w-9 shrink-0 rounded-full p-0.5', on ? 'bg-primary' : 'bg-foreground/25']}>
    <span class={['size-4 rounded-full transition-transform', on ? 'translate-x-4 bg-primary-foreground' : 'bg-background']}></span>
  </span>
{/snippet}

<Popover label="Manager settings"
  triggerClass="grid size-11 place-items-center rounded-full text-muted-foreground hover:bg-muted hover:text-foreground aria-expanded:bg-muted aria-expanded:text-foreground xl:size-8"
  class="right-[-2.75rem]! max-h-[calc(100dvh-4.5rem)] w-[min(20rem,calc(100vw-1.5rem))] overflow-auto overscroll-contain p-2! xl:right-[-2rem]!">
  {#snippet trigger()}<Settings class="size-[17px]" aria-hidden="true" />{/snippet}
  {#snippet children(close)}
    <div class="flex items-center justify-between gap-2 pl-2">
      <h3 class="text-[15px] font-semibold tracking-tight">Manager settings</h3>
      <button type="button" aria-label="Close options" onclick={close}
        class="grid size-11 cursor-pointer place-items-center rounded-full text-muted-foreground hover:bg-muted hover:text-foreground xl:size-9">
        <X class="size-4" />
      </button>
    </div>
    {#if provider}
      <div class="mx-1 my-2 rounded-xl bg-muted/70 p-3">
        <div class="flex items-center gap-2 font-medium">
          {#if provider === 'chatgpt'}<ChatGPT />{:else}<Plug class="size-4" aria-hidden="true" />{/if}
          {provider === 'chatgpt' ? 'Using ChatGPT plan' : providers[provider]}
        </div>
        <p class="mt-1 text-[13px] leading-5 text-muted-foreground">{provider === 'chatgpt' ? 'Routing shares topics. Delegation shares the brief you approve.' : 'Only previewed topics and a fixed task list are shared.'}</p>
        <div class="mt-2 flex flex-wrap items-center justify-between gap-x-3 text-[13px]">
          {#if provider === 'chatgpt'}
            <a class="inline-flex min-h-9 items-center gap-1 underline-offset-4 hover:underline" href="https://chatgpt.com/settings/usage" target="_blank" rel="noreferrer noopener">
              Manage usage <ArrowUpRight class="size-3.5" aria-hidden="true" />
            </a>
          {/if}
          <button type="button" class="min-h-9 cursor-pointer text-destructive hover:underline disabled:opacity-50" disabled={waiting}
            onclick={() => { close(); ondisconnect(); }}>Disconnect</button>
        </div>
      </div>
    {:else if connectors}
      <button type="button" class={row} disabled={waiting} onclick={() => { close(); onconnect(); }}>
        Connect a provider <Plug class="size-4 text-muted-foreground" aria-hidden="true" />
      </button>
    {/if}
    {#if local}
      <fieldset class="px-2 pt-1 pb-2">
        <legend class="text-sm">Reply length</legend>
        <div class="grid grid-cols-3 gap-0.5 rounded-xl bg-muted p-1">
          {#each styles as style}
            <label class="min-w-0 cursor-pointer">
              <input type="radio" name="reply-length" class="peer sr-only" value={style.id} bind:group={preferences.style} />
              <span class="flex min-h-11 items-center justify-center rounded-lg text-[13px] text-muted-foreground peer-checked:bg-background peer-checked:font-medium peer-checked:text-foreground peer-checked:shadow-xs peer-focus-visible:ring-2 peer-focus-visible:ring-ring xl:min-h-9">{style.label}</span>
            </label>
          {/each}
        </div>
      </fieldset>
      <button type="button" role="switch" aria-label="Workspace context" aria-checked={preferences.includeWorkspace}
        class={row} disabled={waiting} onclick={() => oncontext(!preferences.includeWorkspace)}>
        <span>Workspace context<span class="block text-xs leading-4 text-muted-foreground">Include counts, access and recent messages</span></span>
        {@render switchTrack(preferences.includeWorkspace)}
      </button>
    {/if}
    <button type="button" role="switch" aria-checked={preferences.pin} class={row}
      onclick={() => preferences.pin = !preferences.pin}>
      Keep shortcuts visible {@render switchTrack(preferences.pin)}
    </button>
    <button type="button" role="switch" aria-label="Enter to send" aria-checked={preferences.enterSends} class={row}
      onclick={() => preferences.enterSends = !preferences.enterSends}>
      <span>Enter to send{#if !preferences.enterSends}<span class="block text-xs text-muted-foreground">Ctrl or ⌘ + Enter sends</span>{/if}</span>
      {@render switchTrack(preferences.enterSends)}
    </button>
    <p class="px-2 py-2 text-xs leading-5 text-muted-foreground">Chats are saved on this server. Start a temporary chat from History to skip saving.</p>
  {/snippet}
</Popover>
