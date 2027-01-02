<script lang="ts">
  import { t } from '#lib/i18n.svelte.ts';
  import { arc, hierarchy, treemap } from 'd3';
  import { onMount } from 'svelte';
  import { LayoutGrid, CornerLeftUp } from '@lucide/svelte';
  import { bytes, palette } from '#lib/stores.ts';
  import type { Slice } from '#lib/types.ts';
  let {
    slices,
    total,
    title,
    subtitle,
    selected,
    onpick,
    up,
  }: {
    slices: Slice[];
    total: number;
    title: string;
    subtitle: string;
    selected: number;
    onpick: (row: Slice) => void;
    up?: () => void;
  } = $props();
  const uid = $props.id();
  let mode = $state('3D');
  onMount(() => {
    const saved = localStorage.getItem('orbita.map');
    if (saved && ['3D', '2D', 'grid'].includes(saved)) mode = saved;
  });
  const depth = $derived(mode === '3D');
  const scale = $derived(depth ? 0.72 : 1);
  const cells = $derived.by(() => {
    const root = hierarchy<{ children?: Slice[]; size?: number }>({ children: slices }).sum(
      (d) => d.size || 0,
    );
    return (
      treemap<{ children?: Slice[]; size?: number }>().size([462, 412]).paddingInner(3)(root)
        .children || []
    );
  });
  function ring(r: number, R: number, startAngle: number, endAngle: number) {
    return (
      arc()({
        innerRadius: r,
        outerRadius: R,
        startAngle,
        endAngle,
        padAngle: Math.min(0.016, (endAngle - startAngle) / 5),
      }) || ''
    );
  }
  const marks = $derived.by(() => {
    let a = -0.48;
    const unit = (2 * Math.PI) / (total || 1);
    return slices.map((row, i) => {
      const start = a,
        end = a + unit * row.size,
        mid = (start + end) / 2;
      const active = (row.item?.id ?? -2) === selected;
      a = end;
      let p = start;
      const parts = row.parts.map((size) => {
        const t = p;
        p += size * unit;
        return ring(154, 201, t, p);
      });
      const main = ring(92, 150, start, end);
      const shift = active ? 8 : 0;
      return {
        row,
        i,
        parts,
        active,
        main,
        color: palette[i % palette.length],
        z: active ? 3 : -Math.cos(mid),
        x: Math.sin(mid) * shift,
        y: -Math.cos(mid) * shift * scale - (active && depth ? 12 : 0),
      };
    });
  });
  const sorted = $derived([...marks].sort((a, b) => a.z - b.z));
  function label(s: Slice) {
    return (s.item?.name ?? t('other')) + ' · ' + bytes(s.size);
  }
</script>

<div class="mapbar row wrap">
  <div class="grow cut" {title}>
    <h2 class="cut"><bdi>{title}</bdi></h2>
    <small>{subtitle}</small>
  </div>
  <div class="switch">
    {#each ['2D', '3D', 'grid'] as m}
      <button
        title={m === 'grid' ? t('treemap') : m}
        aria-pressed={m === mode}
        onclick={() => {
          mode = m;
          localStorage.setItem('orbita.map', m);
        }}
      >
        {#if m === 'grid'}<LayoutGrid />{:else}{m}{/if}
      </button>
    {/each}
  </div>
</div>
<div class="figure">
  {#key title + mode}
    <svg direction="ltr" viewBox="-236 -222 472 444" aria-label={t('distribution')} role="group">
      {#if mode === 'grid'}
        {#each cells as rect, i}
          {@const m = marks[i]}
          <g
            role="button"
            tabindex="0"
            aria-label={label(m.row)}
            onclick={() => onpick(m.row)}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') onpick(m.row);
            }}
          >
            <title>{label(m.row)}</title>
            <rect
              x={rect.x0 - 231}
              y={rect.y0 - 206}
              width={rect.x1 - rect.x0}
              height={rect.y1 - rect.y0}
              fill={m.color}
              opacity={m.active ? 1 : 0.76}
              rx="4"
              stroke={m.active ? 'white' : 'none'}
              stroke-width="2"
            />
            {#if rect.x1 - rect.x0 > 76 && rect.y1 - rect.y0 > 52}
              <text x={rect.x0 - 222} y={rect.y0 - 185} font-size="13" fill="#060d21" font-weight="600">
                {(m.row.item?.name ?? t('other')).slice(0, Math.floor((rect.x1 - rect.x0 - 18) / 10))}
              </text>
              <text x={rect.x0 - 222} y={rect.y0 - 166} font-size="11" fill="#060d21">
                {bytes(m.row.size)}
              </text>
            {/if}
          </g>
        {/each}
      {:else}
        <ellipse
          rx="218"
          ry={218 * scale}
          cy={depth ? -8 : 0}
          stroke="#596897"
          stroke-dasharray="1 7"
          fill="none"
        />
        {#each sorted as m (m.i)}
          <g
            role="button"
            tabindex="0"
            aria-label={label(m.row)}
            aria-pressed={m.active}
            style:transform={'translate(' + m.x + 'px,' + (m.y - (depth ? 8 : 0)) + 'px)'}
            onclick={() => onpick(m.row)}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') onpick(m.row);
            }}
          >
            <title>{label(m.row)}</title>
            <g transform={'scale(1 ' + scale + ')'}>
              {#if depth}
                <defs>
                  <path
                    id={uid + '-wall-' + m.i}
                    d={m.main + m.parts.join('')}
                    fill={'color-mix(in srgb,' + m.color + ' 55%,#0a0c1e)'}
                  />
                </defs>
                {#each Array(m.active ? 30 : 18) as _, j}<use
                    href={'#' + uid + '-wall-' + m.i}
                    y={(j + 1) / scale}
                  />{/each}
              {/if}
              <path d={m.main} fill={m.color} />
              {#each m.parts as d, j}<path
                  {d}
                  fill={'color-mix(in srgb,' + m.color + ' ' + [85, 62, 97, 73][j % 4] + '%,white)'}
                />{/each}
            </g>
          </g>
        {/each}
      {/if}
    </svg>
  {/key}
  {#if mode !== 'grid' || !total}
    <button
      class="sum"
      class:raised={depth}
      disabled={!up}
      title={up ? t('levelUp') : title}
      onclick={up}
    >
      <b>{bytes(total)}</b><span>
        {#if up}<CornerLeftUp />{t('back')}{:else}{t('counted')}{/if}
      </span>
    </button>
  {/if}
</div>

<style>
  .mapbar {
    justify-content: space-between;
    width: 100%;
  }
  .switch {
    display: flex;
    gap: 2px;
    background: var(--panel);
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: 11px;
  }
  .figure {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 0;
    flex: 1;
    width: 100%;
    container-type: size;
  }
  .figure > svg {
    width: 100%;
    height: 100%;
    position: absolute;
    inset: 0;
    animation: zoom 0.26s ease-out;
  }
  g[role] {
    cursor: pointer;
    transition:
      transform 0.23s ease,
      filter 0.15s;
  }
  g[role]:hover,
  g[role]:focus-visible {
    filter: brightness(1.17);
  }
  .sum {
    display: flex;
    flex-direction: column;
    gap: 0;
    z-index: 1;
    opacity: 1;
    padding: 3px;
    font-size: clamp(12px, 5cqmin, 29px);
    letter-spacing: -0.4px;
  }
  .sum.raised {
    transform: translateY(-8%);
  }
  .sum span {
    font-size: clamp(10px, 2.9cqmin, 14px);
    color: var(--dim);
    display: flex;
    align-items: center;
    gap: 3px;
  }
  @keyframes zoom {
    from {
      transform: scale(0.91);
      opacity: 0.4;
    }
  }
</style>
