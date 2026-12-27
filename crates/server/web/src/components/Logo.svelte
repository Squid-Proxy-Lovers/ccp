<script lang="ts">
  // The CCP mark: a squid banking down and to the right, drawn as one pen-weighted
  // line whose mantle runs on into its arms. Static by default. It only blinks at launch
  // (`once`) or while something loads (`loading`); see app.css. `closed` shuts the eye
  // for good, for a session that has ended. `bare` drops the tile and draws the squid
  // alone in the current text colour, for large stages.
  let {class: className = '', motion = 'none', closed = false, bare = false}: {
    class?: string; motion?: 'none' | 'once' | 'loading'; closed?: boolean; bare?: boolean;
  } = $props();
  const ink = $derived(bare ? 'fill-current' : 'fill-primary-foreground');
</script>
<svg viewBox="0 0 32 32" class={[className, motion !== 'none' && `logo-${motion}`, closed && 'logo-closed']} aria-hidden="true" fill="none">
  {#if !bare}<rect width="32" height="32" rx="7.5" class="fill-primary" />{/if}
  <g transform={bare ? undefined : 'translate(3.2 3.2) scale(0.8)'}>
    <path d="M7.1 3.9C9.4 5.6 13.5 6.1 15.8 8.4C18 10.7 17.2 13.6 19.1 15.9C21 18.2 24.5 18.4 26.4 21.2C27.7 22.9 28.1 25 28.1 26.8L27.9 27C27.2 24.7 26.1 22.7 24.8 21.5C22.9 19.7 19.5 19.3 17.8 17C16 14.7 16.7 12 14.8 9.8C13.2 8 10.6 7.3 8.3 5.9C7.7 8.2 6.6 10.2 7.1 12.5C7.6 15.2 10.3 16.8 11.3 19C11.6 19.7 11.6 20.1 11.4 21C14.7 20 16.8 19.6 18.8 20.2C21.2 21.2 21.4 24.1 23.4 25.9L23.2 26.1C20.7 25 19.9 23.1 18.7 22.1C17.8 21.4 16.9 21.7 16.1 22.2C15.6 22.9 16.6 25.9 15.8 28.3L15.3 28.3C14.8 26.6 15.2 24.3 14 23.5C13.2 22.9 12.4 23.4 11.6 24C9.5 25.7 7 27.4 5 27.2L4.8 26.9C7 25.9 8.9 23.8 9.6 21.8C10.1 20.5 9.8 19.6 8.7 18.6C7.2 17.1 5.8 15.3 5.4 13.4C5.1 11.4 5.4 9.6 6.1 7.7L7.1 3.9Z"
      class={ink} />
    <g class="logo-eye">
      <circle cx="12.3" cy="14.8" r="1" class={ink} />
    </g>
    {#if closed}
      <path d="M10.9 14.5C11.6 15.6 13 15.6 13.7 14.5" class={['logo-lid', bare ? 'stroke-current' : 'stroke-primary-foreground']} stroke-width="0.9" stroke-linecap="round" />
    {/if}
  </g>
</svg>
