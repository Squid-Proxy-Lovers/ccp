<script lang="ts">
  // The squid trailing ink: Paper's gem smoke shader over a pre-solved copy of the mark
  // (public/squid-smoke.png, made by the package's toProcessedGemSmoke). Its smoke runs from
  // the page background into the accent, so it follows the appearance menu. A still frame
  // under reduced motion; the plain mark without WebGL.
  import {onMount} from 'svelte';
  import {ShaderMount, gemSmokeFragmentShader, GemSmokeShapes, ShaderFitOptions} from '@paper-design/shaders';
  import Logo from './Logo.svelte';
  import {theme} from '../lib/theme.svelte';

  type Rgba = [number, number, number, number];
  let {class: className = ''}: {class?: string} = $props();
  let host = $state<HTMLDivElement | null>(null);
  let mount = $state<ShaderMount | null>(null);
  let failed = $state(false);

  // Resolve a theme token or a literal CSS colour (oklch included) to RGBA through a 1x1 canvas.
  function palette(): {back: Rgba; colors: Rgba[]} {
    const style = getComputedStyle(document.documentElement);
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
    // The smoke is the accent itself: white in dark mode and black in light mode for ink,
    // otherwise the chosen colour. Dark smoke rises from the background toward a softened
    // accent, peaking below it; light smoke is ink thinning toward the background.
    const back = read('--background'), accent = read('--primary');
    const colors = theme.dark ? [mix(back, accent, 0.12), mix(back, accent, 0.45), mix(back, accent, 0.75)] : [mix(back, accent, 0.38), mix(back, accent, 0.03)];
    return {back, colors};
  }

  onMount(() => {
    let live = true;
    let shader: ShaderMount | null = null;
    let resize: ResizeObserver | null = null;
    const speed = matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 0.4;
    const image = new Image();
    image.src = `${import.meta.env.BASE_URL}squid-smoke.png`;
    image.decode().then(() => {
      if (!live || !host) return;
      const {back, colors} = palette();
      try {
        // A wide, wavy outer plume so the ink drifts across the whole stage.
        shader = new ShaderMount(host, gemSmokeFragmentShader, {
          u_image: image, u_isImage: true, u_shape: GemSmokeShapes.none,
          u_colorBack: back, u_colorInner: back, u_colors: colors, u_colorsCount: colors.length,
          u_outerGlow: 0.75, u_innerGlow: 1, u_innerDistortion: 0.9, u_outerDistortion: 1,
          u_offset: 0, u_angle: 0, u_size: 0.8,
          u_fit: ShaderFitOptions.contain, u_scale: 0.45, u_rotation: 0, u_offsetX: 0, u_offsetY: 0,
          u_originX: 0.5, u_originY: 0.5, u_worldWidth: 0, u_worldHeight: 0,
        }, undefined, speed, 0, 2, undefined, ['u_image']);
        mount = shader;
        // Pause while the stage is slid shut on narrow screens.
        const running = shader;
        resize = new ResizeObserver(([entry]) => running.setSpeed((entry?.contentRect.width ?? 0) > 8 ? speed : 0));
        resize.observe(host);
      } catch { failed = true; }
    }).catch(() => { failed = true; });
    return () => { live = false; resize?.disconnect(); shader?.dispose(); };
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
  <div class={['flex items-center justify-center', className]}><Logo bare class="size-44 text-foreground" /></div>
{:else}
  <div bind:this={host} class={className} aria-hidden="true"></div>
{/if}
