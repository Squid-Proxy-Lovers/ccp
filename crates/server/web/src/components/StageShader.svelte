<script lang="ts">
  // Paper Gem Smoke uses a preprocessed mark on the split stage and a
  // texture-free field of ink along the bottom of the recovery screen.
  import {onMount} from 'svelte';
  import {ShaderMount, gemSmokeFragmentShader, GemSmokeShapes, ShaderFitOptions} from '@paper-design/shaders';
  import Logo from './Logo.svelte';
  import {theme} from '../lib/theme.svelte';

  type Rgba = [number, number, number, number];
  let {class: className = '', variant = 'squid'}: {class?: string; variant?: 'squid' | 'tide'} = $props();
  let host = $state<HTMLDivElement | null>(null);
  let mount = $state<ShaderMount | null>(null);
  let failed = $state(false);

  // Resolve a theme token or a literal CSS colour (oklch included) to RGBA through a 1x1 canvas.
  function palette(): {back: Rgba; colors: Rgba[]} {
    const style = getComputedStyle(host ?? document.documentElement);
    const context = document.createElement('canvas').getContext('2d', {willReadFrequently: true});
    const read = (token: string): Rgba => {
      if (!context) return [0, 0, 0, 1];
      context.clearRect(0, 0, 1, 1);
      context.fillStyle = token.startsWith('--') ? style.getPropertyValue(token).trim() || '#000' : token;
      context.fillRect(0, 0, 1, 1);
      const [r = 0, g = 0, b = 0] = context.getImageData(0, 0, 1, 1).data;
      return [r / 255, g / 255, b / 255, 1];
    };
    const mix = (a: Rgba, b: Rgba, t: number): Rgba => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 1];
    // Sample the stage itself so the shader edge matches its surrounding canvas.
    // Keep white highlights in Ink and honor the user's selected accent.
    const back = read('--background'), accent = read('--primary');
    const glow = variant === 'squid' && theme.accent === 'ink' && theme.dark ? read('--primary-ink') : accent;
    const colors = theme.dark
      ? [mix(back, glow, 0.12), mix(back, glow, 0.45), mix(back, accent, 0.75)]
      : [mix(back, accent, 0.38), mix(back, accent, 0.03)];
    return {back, colors};
  }

  async function squidTexture() {
    const image = new Image();
    image.src = `${import.meta.env.BASE_URL}squid-smoke.png`;
    await image.decode();
    return image;
  }

  onMount(() => {
    if (!host) return;
    const container = host;
    const tide = variant === 'tide';
    // Cover the full width of the short canvas. A soft plume doesn't need
    // the high pixel density used to keep the squid's outline sharp.
    const profile = tide
      ? {speed: 0.22, frame: 5600, ratio: 1, pixels: 500_000, mipmaps: [],
          uniforms: {u_fit: ShaderFitOptions.cover, u_scale: 1.1, u_size: 0.4, u_outerGlow: 1}}
      : {speed: 0.4, frame: 0, ratio: 2, pixels: undefined, mipmaps: ['u_image'],
          uniforms: {u_fit: ShaderFitOptions.contain, u_scale: 0.45, u_size: 0.8, u_outerGlow: 0.75}};
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    let live = true;
    let started = false;

    // A phone may never show the stage. Wait for it to open before loading WebGL.
    function updateMotion() {
      const visible = container.clientWidth > 8;
      if (visible && !started) {
        started = true;
        void start();
      }
      mount?.setSpeed(visible && !reduced.matches ? profile.speed : 0);
    }

    async function start() {
      try {
        const image = tide ? undefined : await squidTexture();
        if (!live) return;
        const {back, colors} = palette();
        mount = new ShaderMount(container, gemSmokeFragmentShader, {
          ...profile.uniforms, ...(image && {u_image: image}), u_isImage: Boolean(image), u_shape: GemSmokeShapes.none,
          u_colorBack: back, u_colorInner: back, u_colors: colors, u_colorsCount: colors.length,
          u_innerGlow: 1, u_innerDistortion: 0.9, u_outerDistortion: 1,
          u_offset: 0, u_angle: 0, u_rotation: 0, u_offsetX: 0, u_offsetY: 0,
          u_originX: 0.5, u_originY: 0.5, u_worldWidth: 0, u_worldHeight: 0,
        }, undefined, 0, profile.frame, profile.ratio, profile.pixels, profile.mipmaps);
        updateMotion();
      } catch {
        if (live) failed = true;
      }
    }

    const resize = new ResizeObserver(updateMotion);
    resize.observe(container);
    reduced.addEventListener('change', updateMotion);
    return () => {
      live = false;
      resize.disconnect();
      reduced.removeEventListener('change', updateMotion);
      mount?.dispose();
    };
  });

  // Recolour when the mode or accent changes; theme applies its classes before this runs.
  $effect(() => {
    void theme.dark; void theme.accent;
    if (!mount) return;
    const {back, colors} = palette();
    mount.setUniforms({u_colorBack: back, u_colorInner: back, u_colors: colors, u_colorsCount: colors.length});
  });
</script>

{#if failed}
  {#if variant === 'squid'}
    <div class={['flex items-center justify-center', className]}><Logo bare class="size-44 text-foreground" /></div>
  {/if}
{:else}
  <div bind:this={host} class={['stage-smoke isolate', variant === 'tide' && 'tide', className]} aria-hidden="true"></div>
{/if}

<style>
  .tide {
    height: min(34svh, 38vw);
    opacity: 0.55;
    mask-image: linear-gradient(transparent, black 68%),
      radial-gradient(ellipse 65% 115% at 50% 0%, transparent 45%, black 95%);
    mask-composite: intersect;
  }
  .stage-smoke :global(canvas) {
    contain: strict;
    display: block;
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
</style>
