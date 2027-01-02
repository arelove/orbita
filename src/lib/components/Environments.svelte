<script lang="ts">
  import { t } from '#lib/i18n.svelte.ts';
  import { invoke } from '@tauri-apps/api/core';
  import { onMount, onDestroy } from 'svelte';
  import { LoaderCircle, RefreshCw, ChevronRight, ChevronLeft } from '@lucide/svelte';
  import { bytes, palette } from '#lib/stores.ts';
  import SpaceMap from './SpaceMap.svelte';
  import type { Slice } from '#lib/types.ts';
  let { source }: { source: string } = $props();
  type Distro = { name: string; running: boolean; version: number; vhd: number | null };
  type Usage = { files?: [string, number][]; rows: [string, number][]; total: number; errors: string };
  type Docker = { context: string; output: string };
  type Category = {
    Type: string;
    TotalCount: string;
    Active: string;
    Size: string;
    Reclaimable: string;
  };
  let distros = $state<Distro[]>([]),
    distro = $state<Distro>(),
    usage = $state<Usage>(),
    path = $state('/'),
    picked = $state(0),
    limit = $state(80);
  let docker = $state<Docker>(),
    categories = $state<Category[]>([]),
    details = $state('');
  const labels: Record<string, string> = $derived({
    Images: t('images'),
    Containers: t('containers'),
    'Local Volumes': t('volumes'),
    'Build Cache': t('buildCache'),
  });
  function sizeOf(s: string) {
    const match = /^([\d.]+)\s*([kmgtp]?)B/i.exec(s);
    if (!match) return 0;
    return Math.round(Number(match[1]) * 1000 ** ' kmgtp'.indexOf(match[2].toLowerCase() || ' '));
  }
  const dockerSlices = $derived(
    categories
      .map((c, id) => {
        const size = sizeOf(c.Size),
          available = Math.min(size, sizeOf(c.Reclaimable));
        return {
          item: {
            name: labels[c.Type] ?? c.Type,
            path: c.Type,
            id,
            stamp: 0,
            locked: true,
            dir: false,
            size,
            delta: null,
          },
          size,
          parts: [size - available, available].filter(Boolean),
        };
      })
      .filter((s) => s.size > 0),
  );
  let busy = $state(false),
    error = $state(''),
    job = '';
  async function task(f: (id: string) => Promise<void>) {
    const id = (job = crypto.randomUUID());
    busy = true;
    error = '';
    try {
      await f(id);
    } catch (e) {
      if (job === id) error = String(e);
    } finally {
      if (job === id) busy = false;
    }
  }
  function stop() {
    if (job) invoke('stop_source', { id: job }).catch(() => {});
    job = '';
    busy = false;
  }
  function reload() {
    distro = undefined;
    usage = undefined;
    docker = undefined;
    details = '';
    categories = [];
    task(async (id) => {
      if (source === 'WSL') {
        const result = await invoke<Distro[]>('distros');
        if (job === id) distros = result;
      } else {
        const result = await invoke<Docker>('docker_usage', { id, verbose: false });
        if (job !== id) return;
        const parsed = result.output.startsWith('[')
          ? JSON.parse(result.output)
          : result.output
              .split('\n')
              .filter(Boolean)
              .map((s) => JSON.parse(s));
        docker = result;
        categories = parsed;
      }
    });
  }
  function linux(d: Distro, p = '/', start = false) {
    task(async (id) => {
      const result = await invoke<Usage>('linux_usage', { id, name: d.name, path: p, start });
      if (job !== id) return;
      distro = d;
      path = p;
      usage = result;
      limit = 80;
      picked = 0;
    });
  }
  const slices = $derived.by(() => {
    if (!usage) return [];
    let rows: Slice[] = [],
      rest = usage.total;
    for (const [p, size] of usage.rows.slice(0, 30)) {
      if (!size || size < usage.total / 250) break;
      rows.push({
        size,
        parts: [size],
        item: {
          id: rows.length,
          name: p.split('/').at(-1)!,
          size,
          path: p,
          stamp: 0,
          dir: true,
          locked: true,
          delta: null,
        },
      });
      rest -= size;
    }
    if (rest > 0) rows.push({ item: null, size: rest, parts: [rest] });
    return rows;
  });
  function back() {
    if (distro && path !== '/') linux(distro, path.slice(0, path.lastIndexOf('/')) || '/');
    else reload();
  }
  onMount(reload);
  onDestroy(stop);
</script>

<div class="content stack">
  <div class="row wrap">
    <h1 class="grow">{source === 'WSL' ? (distro?.name ?? t('distros')) : 'Docker'}</h1>
    <small>{t('readonly')}</small><button title={t('refresh')} disabled={busy} onclick={reload}>
      <RefreshCw />
    </button>
  </div>
  {#if busy}<div class="row">
      <LoaderCircle class="spin" />{t('reading')}<button onclick={stop}>{t('cancel')}</button>
    </div>{/if}
  {#if error}<div class="error">{error}</div>
    <button onclick={reload}>{t('retry')}</button>{/if}
  {#if source === 'WSL'}
    {#if distro && usage}
      <div class="row">
        <button onclick={back} disabled={busy}><ChevronLeft />{t('back')}</button><b
          class="cut"
          title={path}
        >
          <bdi dir="ltr">{path}</bdi>
        </b>
      </div>
      <div class="split">
        <section class="stack">
          <SpaceMap
            {slices}
            total={usage.total}
            title={path}
            subtitle={'WSL ' + (distro.version || '')}
            selected={picked}
            onpick={(s) => (picked = s.item?.id ?? -2)}
          />
          <small>
            {distro.vhd !== null ? t('windowsDisk') + ' ' + bytes(distro.vhd) + ' · ' : ''}{t(
              'excluded',
            )}
          </small>
        </section>
        <div class="folders">
          {#each usage.rows.slice(0, limit) as [p, n], i}<button
              class:active={picked === i}
              disabled={busy}
              onclick={() => linux(distro!, p)}
              title={p}
            >
              <i
                style:background={i < slices.length && slices[i].item
                  ? palette[i % palette.length]
                  : '#8495b5'}
              ></i><span class="grow cut"><bdi dir="ltr">{p}</bdi></span>{bytes(n)}<ChevronRight />
            </button>{/each}
          {#if limit < usage.rows.length}<button onclick={() => (limit += 80)}>{t('more')}</button>{/if}
          {#if usage.files?.length}<details>
              <summary>
                {t('files')} · {usage.files.length} · {t('logical')}
              </summary>{#each usage.files.slice(0, limit) as [file, n]}<p class="row">
                  <span class="grow cut" title={file}>{file}</span>{bytes(n)}
                </p>{/each}{#if limit < usage.files.length}<button onclick={() => (limit += 80)}>
                  {t('more')}
                </button>{/if}
            </details>{/if}
          <small>
            {t('folderFiles')} · {bytes(
              Math.max(0, usage.total - usage.rows.reduce((a, r) => a + r[1], 0)),
            )}
          </small>
        </div>
      </div>
      {#if usage.errors}<details>
          <summary>{t('partial')}</summary>
          <p class="error">{usage.errors}</p>
        </details>{/if}
    {:else}
      {#each distros as d}
        <div class="panel row wrap">
          <div class="grow">
            <h2>{d.name}</h2>
            <small>
              WSL {d.version || ''} · {d.running ? t('running') : t('stopped')}
              {d.vhd !== null ? '· ' + t('windowsDisk') + ' ' + bytes(d.vhd) : ''}
            </small>
          </div>
          <button class="active" disabled={busy} onclick={() => linux(d, '/', !d.running)}>
            {d.running ? t('analyze') : t('startAnalyze')}<ChevronRight />
          </button>
        </div>
      {:else}{#if !busy && !error}<p>{t('noDistro')}</p>{/if}{/each}
      <small>
        {t('linuxNote')}
      </small>
    {/if}
  {:else if docker}
    <div class="docker">
      <section class="stack">
        <SpaceMap
          slices={dockerSlices}
          total={dockerSlices.reduce((sum, c) => sum + c.size, 0)}
          title={docker.context}
          subtitle={t('dockerTotal')}
          selected={picked}
          onpick={(s) => (picked = s.item?.id ?? 0)}
        />
      </section>
      <div class="stack">
        <div class="overflow-auto">
          <table>
            <thead>
              <tr>
                <th>{t('category')}</th><th>{t('total')}</th><th>{t('active')}</th><th>
                  {t('size')}
                </th><th>{t('reclaimable')}</th>
              </tr>
            </thead>
            <tbody>
              {#each categories as c, i}<tr class:highlight={i === picked}>
                  <td>
                    <button onclick={() => (picked = i)}>
                      <i
                        style:background={palette[
                          Math.max(
                            0,
                            dockerSlices.findIndex((s) => s.item.id === i),
                          )
                        ]}
                      ></i>{labels[c.Type] ?? c.Type}
                    </button>
                  </td><td>{c.TotalCount}</td><td>{c.Active}</td><td dir="ltr">{c.Size}</td><td
                    dir="ltr"
                  >
                    {c.Reclaimable}
                  </td>
                </tr>{/each}
            </tbody>
          </table>
        </div>
        <small>
          {t('dockerNote')}
        </small>
        <button
          class="active"
          disabled={busy}
          onclick={() =>
            task(async (id) => {
              const r = await invoke<Docker>('docker_usage', { id, verbose: true });
              if (job === id) {
                if (r.context !== docker?.context) throw Error(t('contextChanged'));
                details = r.output;
              }
            })}
        >
          {t('dockerDetails')}
        </button>
      </div>
    </div>
    {#if details}<pre>{details}</pre>{/if}
  {/if}
</div>

<style>
  .panel,
  pre {
    background: var(--panel);
    padding: 16px;
    border-radius: 12px;
    overflow: auto;
  }
  pre {
    font-size: 12px;
  }
  .docker {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    gap: 20px;
    align-items: center;
  }
  .highlight {
    background: var(--selection);
  }
  .split {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 18px;
  }
  section,
  .folders {
    height: clamp(340px, 54vh, 600px);
    overflow: auto;
  }
  .folders button {
    width: 100%;
    text-align: start;
    min-height: 42px;
  }
  table {
    width: 100%;
    text-align: end;
    background: var(--panel);
    font-size: 13px;
  }
  th,
  td {
    padding: 14px 10px;
    white-space: nowrap;
    border-bottom: 1px solid var(--line);
  }
  th {
    font-weight: 500;
    color: var(--dim);
  }
  th:first-child,
  td:first-child {
    text-align: start;
  }
  i {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 3px;
    margin-inline-end: 8px;
  }
  @media (max-width: 940px) {
    .docker {
      display: flex;
      flex-direction: column;
      align-items: stretch;
    }
  }
  @media (max-width: 720px) {
    .split {
      display: flex;
      flex-direction: column;
    }
  }
</style>
