<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { Trash2, RefreshCw, Bell, History } from '@lucide/svelte';
  import type { HistoryEntry } from '$lib/types';
  import { bytes, delta, scan, date } from '$lib/stores';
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
    <h1 class="grow">История</h1>
    {#if data}
      <label class="row">
        <input
          type="checkbox"
          checked={data.enabled}
          onchange={() => manage(data?.enabled ? 'off' : 'on')}
        />Сохранять снимки
      </label>
      <button class="danger" onclick={() => modal.showModal()}>Очистить</button>{/if}
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  <small>
    Локально сохраняются пути, размеры и даты изменений. До 50 записей и 512 МиБ сжатых деревьев. Рост
    указан относительно предыдущего снимка того же пути.
  </small>
  {#if data}
    <details>
      <summary>Уведомления о росте · {data.watches.length}</summary>
      <p class="muted">
        Orbita проверяет выбранные пути раз в сутки, пока приложение открыто. Нажмите на колокольчик у
        снимка, чтобы следить за этой папкой.
      </p>
      <label>
        Порог для новых наблюдений <select bind:value={threshold}>
          {#each [1, 5, 10, 20, 50] as n}<option value={n}>{n} ГиБ</option>{/each}
        </select>
      </label>
      {#each data.watches as [path, n]}<div class="row wrap">
          <span class="grow">{path} · {bytes(n)}</span><button
            onclick={() => manage('unwatch', undefined, path)}
          >
            Отключить
          </button>
        </div>{/each}
    </details>
    {#each data.entries as e}
      {@const watching = data.watches.some(([p]) => p === e.path)}
      <article class="row wrap">
        <div class="grow">
          <h3>{e.path}</h3>
          <small>
            {date(e.scannedAt)} · {e.itemCount.toLocaleString('ru')} объектов {e.skipped
              ? '· Пропущено ' + e.skipped
              : ''}
          </small>
        </div>
        <div>{bytes(e.totalBytes)}<br /><small>{delta(e.growth)}</small></div>
        <div class="row">
          {#if e.cached}<button class="active" onclick={() => scan(e.path, 'auto', e.id)}>
              <History />Открыть
            </button>{/if}
          <button title="Сканировать заново" onclick={() => scan(e.path)}><RefreshCw /></button>
          <button
            class:active={watching}
            disabled={!!e.skipped && !watching}
            title={watching ? 'Отключить наблюдение' : 'Следить за ростом'}
            onclick={() => manage(watching ? 'unwatch' : 'watch', e.id, e.path)}
          >
            <Bell />
          </button>
          <button title="Удалить снимок" onclick={() => manage('remove', e.id)}><Trash2 /></button>
        </div>
      </article>
    {:else}<p>Снимков пока нет</p>{/each}
  {/if}
</div>
<dialog bind:this={modal}>
  <div class="stack">
    <h2>Очистить историю?</h2>
    <p>Все сохранённые снимки и наблюдения будут удалены.</p>
    <div class="row">
      <button onclick={() => modal.close()}>Отмена</button><button
        class="danger"
        onclick={() => {
          modal.close();
          manage('clear');
        }}
      >
        Очистить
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
