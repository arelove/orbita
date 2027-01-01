<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onDestroy, onMount } from 'svelte';
  import { X, LoaderCircle, ChevronRight } from '@lucide/svelte';
  import type { Item } from '$lib/types';
  import { bytes, date } from '$lib/stores';
  let {
    run,
    close,
    select,
    readonly,
  }: { run: string; close: () => void; select: (item: Item) => void; readonly: boolean } = $props();
  type Finding = { item: Item; category: string; risk: number; why: string; project: string };
  type Report = { rows: Finding[]; total: number; bytes: number; errors: string[] };
  let report = $state.raw<Report | null>(null),
    kind = $state('clean'),
    busy = $state(false),
    error = $state(''),
    min = $state(1048576),
    limit = $state(60),
    modal: HTMLDialogElement;
  const modes = [
    ['clean', 'Что освободить'],
    ['dev', 'Разработка'],
    ['copies', 'Дубликаты'],
  ];
  const projects = $derived.by(() => {
    const map = new Map<string, number>();
    if (kind === 'dev')
      for (const r of report?.rows ?? []) map.set(r.project, (map.get(r.project) ?? 0) + r.item.size);
    return [...map].sort((a, b) => b[1] - a[1]);
  });
  function cancel() {
    invoke('stop_hash', { run }).catch(() => {});
  }
  async function load() {
    busy = true;
    report = null;
    error = '';
    limit = 60;
    try {
      report = await invoke<Report>('analyze', { run, kind, min });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  onMount(() => {
    modal.showModal();
    load();
  });
  onDestroy(cancel);
</script>

<dialog bind:this={modal} onclose={close}>
  <div class="stack">
    <div class="row wrap">
      {#each modes as [key, title]}<button
          disabled={busy || (readonly && key === 'copies')}
          class:active={kind === key}
          onclick={() => {
            kind = key;
            report = null;
            error = '';
            if (key !== 'copies') load();
          }}
        >
          {title}
        </button>{/each}
      <button class="ml-auto" title="Закрыть" onclick={close}><X /></button>
    </div>
    {#if kind === 'copies'}
      <div class="row wrap">
        <select
          disabled={busy}
          aria-label="Минимальный размер"
          bind:value={min}
          onchange={() => (report = null)}
        >
          {#each [1, 1048576, 10485760, 104857600] as n}<option value={n}>От {bytes(n)}</option>{/each}
        </select>
        <button class="primary" disabled={busy} onclick={load}>Сравнить содержимое</button>
      </div>
      <small>
        Чтение содержимого может занять время. Ссылки на один и тот же файл учитываются один раз.
      </small>
    {/if}
    {#if busy}<div class="row">
        <LoaderCircle class="spin" />Анализ…<button onclick={cancel}>Отменить</button>
      </div>{/if}
    {#if error}<p class="error">{error}</p>{/if}
    {#if report}
      <h2>{kind === 'copies' ? 'Объём повторных копий' : 'К проверке'} · {bytes(report.bytes)}</h2>
      <small>
        Объектов: {report.total}. Это логический размер, объём освобождённого места может отличаться. {report.total >
        report.rows.length
          ? 'Показаны первые ' + report.rows.length + '.'
          : ''}
      </small>
      {#if report.errors.length}<details>
          <summary>Ошибки чтения</summary>{#each report.errors as e}<p>{e}</p>{/each}
        </details>{/if}
      {#if projects.length}<details>
          <summary>По проектам · {projects.length}</summary>{#each projects as [project, sum]}<p
              class="row"
            >
              <span class="grow">{project}</span>{bytes(sum)}
            </p>{/each}
        </details>{/if}
      {#each report.rows.slice(0, limit) as r}
        <button class="finding" onclick={() => select(r.item)}>
          <div class="stack grow">
            <div class="row"><b class="grow">{r.category}</b>{bytes(r.item.size)}<ChevronRight /></div>
            <span>{r.item.path}</span>
            <small>
              <b style:color={['#70dec4', '#ffc479', '#ffa9b7'][r.risk]}>
                {['Восстанавливается', 'Проверить', 'Защищено'][r.risk]}
              </b>
              · {r.item.stamp ? date(r.item.stamp / 1000) : ''} · {r.why}
            </small>
          </div>
        </button>
      {:else}<p>Подходящих объектов нет</p>{/each}
      {#if report.rows.length > limit}<button onclick={() => (limit += 60)}>Показать ещё</button>{/if}
    {/if}
  </div>
</dialog>

<style>
  dialog {
    width: min(94%, 760px);
    max-height: 85vh;
    overflow: auto;
  }
  .finding {
    text-align: left;
    padding: 12px;
    overflow-wrap: anywhere;
    background: var(--base);
  }
  .finding .stack {
    gap: 4px;
  }
  .finding b {
    font-weight: 600;
  }
</style>
