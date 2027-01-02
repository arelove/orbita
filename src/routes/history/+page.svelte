<script lang="ts">
  import { t, i18n } from '#lib/i18n.svelte.ts';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Trash2, RefreshCw, Bell, History } from '@lucide/svelte';
  import type { HistoryEntry } from '#lib/types.ts';
  import { bytes, delta, scan, date } from '#lib/stores.ts';
  type HistoryData = { entries: HistoryEntry[]; enabled: boolean; watches: [string, number][] };
  let data = $state<HistoryData>(),
    error = $state(''),
    threshold = $state(5),
    modal: HTMLDialogElement;
  async function load() {
    try {
      data = await invoke('get_history');
      error = '';
    } catch (e) {
      error = String(e);
    }
  }
  async function manage(action: string, id?: number, path?: string) {
    try {
      await invoke('manage_history', { action, id, path, threshold: threshold * 1073741824 });
      await load();
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    load();
  });
</script>

<div class="content stack">
  <div class="row wrap">
    <h1 class="grow">{t('history')}</h1>
    {#if data}
      <label class="row">
        <input
          type="checkbox"
          checked={data.enabled}
          onchange={() => manage(data?.enabled ? 'off' : 'on')}
        />{t('save')}
      </label>
      <button class="danger" onclick={() => modal.showModal()}>{t('clear')}</button>{/if}
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  <small>
    {t('retention')}
  </small>
  {#if data}
    <details>
      <summary>{t('alerts')} · {data.watches.length}</summary>
      <p class="muted">
        {t('monitor')}
      </p>
      <label>
        {t('threshold')}
        <select bind:value={threshold}>
          {#each [1, 5, 10, 20, 50] as n}<option value={n}>{n} {t('gib')}</option>{/each}
        </select>
      </label>
      {#each data.watches as [path, n]}<div class="row wrap">
          <span class="grow"><bdi dir="ltr">{path}</bdi> · {bytes(n)}</span><button
            onclick={() => manage('unwatch', undefined, path)}
          >
            {t('disable')}
          </button>
        </div>{/each}
    </details>
    {#each data.entries as e}
      {@const watching = data.watches.some(([p]) => p === e.path)}
      <article class="row wrap">
        <div class="grow">
          <h3><bdi dir="ltr">{e.path}</bdi></h3>
          <small>
            {date(e.scannedAt)} · {e.itemCount.toLocaleString(i18n.lang)}
            {t('items')}
            {e.skipped ? '· ' + t('skipped') + ' ' + e.skipped : ''}
          </small>
        </div>
        <div>{bytes(e.totalBytes)}<br /><small>{delta(e.growth)}</small></div>
        <div class="row">
          {#if e.cached}<button class="active" onclick={() => scan(e.path, 'auto', e.id)}>
              <History />{t('open')}
            </button>{/if}
          <button title={t('rescan')} onclick={() => scan(e.path)}><RefreshCw /></button>
          <button
            class:active={watching}
            disabled={!!e.skipped && !watching}
            title={watching ? t('unwatch') : t('watch')}
            onclick={() => manage(watching ? 'unwatch' : 'watch', e.id, e.path)}
          >
            <Bell />
          </button>
          <button title={t('removeSnapshot')} onclick={() => manage('remove', e.id)}><Trash2 /></button>
        </div>
      </article>
    {:else}<p>{t('noSnapshots')}</p>{/each}
  {/if}
</div>
<dialog bind:this={modal}>
  <div class="stack">
    <h2>{t('clearHistory')}</h2>
    <p>{t('clearWarning')}</p>
    <div class="row">
      <button onclick={() => modal.close()}>{t('cancel')}</button><button
        class="danger"
        onclick={() => {
          modal.close();
          manage('clear');
        }}
      >
        {t('clear')}
      </button>
    </div>
  </div>
</dialog>

<style>
  article {
    background: var(--panel);
    padding: 16px;
    border-radius: 12px;
    overflow-wrap: anywhere;
    gap: 16px;
  }
  article .grow {
    min-width: min(100%, 215px);
  }
  details p {
    margin: 12px 0;
  }
</style>
