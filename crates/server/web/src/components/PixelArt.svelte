<script module lang="ts">
  // All glyphs share a 16 by 17 grid. Dots are open pixels.
  const sprites = {
    squid: [
      '.......##.......',
      '......####......',
      '.....######.....',
      '....########....',
      '...##########...',
      '..############..',
      '.##############.',
      '################',
      '##.##########.##',
      '...##########...',
      '...#..####..#...',
      '...##########...',
      '....########....',
      '...##.#..#.##...',
      '..##..#..#..##..',
      '.##..##..##..##.',
      '....##....##....',
    ],
    book: [
      '................',
      '................',
      '..####....####..',
      '.######..######.',
      '##########....##',
      '##....####....##',
      '##########.##.##',
      '##....####....##',
      '##########.##.##',
      '##..######....##',
      '##########....##',
      '##########....##',
      '##....####....##',
      '.#####.##.#####.',
      '......####......',
    ],
    letter: [
      '................',
      '................',
      '................',
      '.##############.',
      '##............##',
      '####........####',
      '##.##......##.##',
      '##..##....##..##',
      '##...######...##',
      '##....####....##',
      '##..##....##..##',
      '####........####',
      '##............##',
      '.##############.',
    ],
    message: [
      '................',
      '..############..',
      '.##############.',
      '################',
      '################',
      '###..##..##..###',
      '###..##..##..###',
      '################',
      '################',
      '.##############.',
      '..############..',
      '...####.........',
      '...###..........',
      '...##...........',
      '...#............',
    ],
    channel: [
      '................',
      '.....##.....##..',
      '.....##.....##..',
      '.....##.....##..',
      '..##############',
      '..##############',
      '....##.....##...',
      '....##.....##...',
      '....##.....##...',
      '....##.....##...',
      '##############..',
      '##############..',
      '...##.....##....',
      '...##.....##....',
      '...##.....##....',
    ],
    key: [
      '................',
      '.........#####..',
      '........#######.',
      '.......####..###',
      '.......####..###',
      '.......#########',
      '.......#########',
      '......#########.',
      '.....####.####..',
      '....####........',
      '...####.........',
      '..######........',
      '.####.##........',
      '#####...........',
      '##.##...........',
      '##..............',
    ],
    search: [
      '................',
      '....######......',
      '..##########....',
      '.###......###...',
      '.##...##...##...',
      '##..##......##..',
      '##..#.......##..',
      '##..........##..',
      '.##........##...',
      '.###......###...',
      '..###########...',
      '....######.###..',
      '............###.',
      '.............###',
      '..............##',
    ],
  };
  export type PixelIcon = keyof typeof sprites;
  function pixels(rows: string[]) {
    return rows.map((row, y) =>
      [...row.matchAll(/#+/g)].map(run => `M${run.index} ${y}h${run[0].length}v1h-${run[0].length}z`).join('')
    ).join('');
  }
  const paths = new Map(Object.entries(sprites).map(([name, rows]) => [name, pixels(rows)]));

  // Keep the face intact. The first frame is the original resting pose.
  const mantle = pixels(sprites.squid.slice(0, 13));
  const arms = [
    sprites.squid.slice(13),
    ['...##.#..#.##...', '..##..#..#..##..', '..#..##..##..#..', '....##....##....'],
    ['...##.#..#.##...', '...#..#..#..#...', '..##..#..#..##..', '..#..##..##..#..'],
    ['...##.#..#.##...', '....#.#..#.#....', '....#.#..#.#....', '...##.#..#.##...', '...#..#..#..#...'],
  ].map(pixels);
</script>

<script lang="ts">
  let {icon = 'squid', scene = false, swim = false, class: className = ''}: {
    icon?: PixelIcon; scene?: boolean; swim?: boolean; class?: string;
  } = $props();
</script>

<svg class={className} viewBox={scene ? '0 0 128 38' : '0 0 16 17'} fill="currentColor" shape-rendering="crispEdges" aria-hidden="true">
  <g transform={scene ? 'translate(56 9)' : undefined}>
    {#if swim && icon === 'squid'}
      <g class="swimmer">
        <path d={mantle} />
        <svg y="13" width="16" height="5" overflow="hidden">
          <g class="arms">
            {#each arms as pose, i}
              <path d={pose} transform={`translate(${i * 16} 0)`} />
            {/each}
          </g>
        </svg>
      </g>
      <path class="wake" d="M-2 11h2v2h-2zM-4 15h1v1h-1zM0 17h1v1H0z" />
    {:else}
      <path d={paths.get(icon)} />
    {/if}
  </g>
  {#if scene}
    <g opacity=".6">
      <path d="M76 10h2v2h-2zM74 15h1v1h-1zM81 5h1v1h-1z" />
      <path d="M42 16h1v1h1v1h-1v1h-1v-1h-1v-1h1zM88 22h1v1h1v1h-1v1h-1v-1h-1v-1h1z" />
    </g>
    <path d="M52 29h24v1H52zM57 31h14v1H57zM27 23h8v1h-8zM18 25h5v1h-5zM97 13h6v1h-6zM107 15h4v1h-4z" opacity=".16" />
    <path d="M34 10h1v1h-1zM46 25h1v1h-1zM13 18h1v1h-1zM52 12h1v1h-1zM81 18h1v1h-1zM98 26h1v1h-1zM117 9h1v1h-1z" opacity=".4" />
  {/if}
</svg>

<style>
  .wake { opacity: 0; }
  @media (prefers-reduced-motion: no-preference) {
    .swimmer { animation: lift 2.6s steps(3) infinite; }
    .arms { animation: stroke 2.6s steps(3) infinite; }
    .wake { animation: bubbles 2.6s steps(10) infinite; }
    @keyframes lift {
      0%, 8%, 92%, 100% { transform: translateY(0); }
      29%, 38% { transform: translateY(-3px); }
    }
    /* Move the strip one 16-pixel pose at a time inside its viewport. */
    @keyframes stroke {
      0%, 75%, 100% { transform: translateX(0); }
      24%, 32% { transform: translateX(-48px); }
    }
    @keyframes bubbles {
      0%, 10% { transform: translateY(0); opacity: 0; }
      24%, 46% { opacity: 0.55; }
      72%, 100% { transform: translateY(-10px); opacity: 0; }
    }
  }
</style>
