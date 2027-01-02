<script lang="ts">
  import { t, reportLabel } from '#lib/i18n.svelte.ts';
  import { invoke } from '@tauri-apps/api/core';
  import { onDestroy, onMount } from 'svelte';
  import { X, LoaderCircle, ChevronRight } from '@lucide/svelte';
  import type { Item } from '#lib/types.ts';
  import { bytes, date } from '#lib/stores.ts';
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
  const modes = $derived([
    ['clean', t('cleanup')],
    ['dev', t('dev')],
    ['copies', t('copies')],
  ]);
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
      <button class="ms-auto" title={t('close')} onclick={close}><X /></button>
    </div>
    {#if kind === 'copies'}
      <div class="row wrap">
        <select
          disabled={busy}
          aria-label={t('minSize')}
          bind:value={min}
          onchange={() => (report = null)}
        >
          {#each [1, 1048576, 10485760, 104857600] as n}<option value={n}>
              {t('from')}
              {bytes(n)}
            </option>{/each}
        </select>
        <button class="primary" disabled={busy} onclick={load}>{t('compare')}</button>
      </div>
      <small>
        {t('hashNote')}
      </small>
    {/if}
    {#if busy}<div class="row">
        <LoaderCircle class="spin" />{t('analyzing')}<button onclick={cancel}>{t('cancel')}</button>
      </div>{/if}
    {#if error}<p class="error">{error}</p>{/if}
    {#if report}
      <h2>{kind === 'copies' ? t('duplicateSize') : t('reviewSize')} · {bytes(report.bytes)}</h2>
      <small>
        {t('objects')} · {report.total}. {t('logicalNote')}
        {report.total > report.rows.length ? t('showing') + ' ' + report.rows.length + '.' : ''}
      </small>
      {#if report.errors.length}<details>
          <summary>{t('readErrors')}</summary>{#each report.errors as e}<p>{e}</p>{/each}
        </details>{/if}
      {#if projects.length}<details>
          <summary>{t('projects')} · {projects.length}</summary>{#each projects as [project, sum]}<p
              class="row"
            >
              <span class="grow">{project}</span>{bytes(sum)}
            </p>{/each}
        </details>{/if}
      {#each report.rows.slice(0, limit) as r}
        <button class="finding" onclick={() => select(r.item)}>
          <div class="stack grow">
            <div class="row">
              <b class="grow">{reportLabel(r.category)}</b>{bytes(r.item.size)}<ChevronRight />
            </div>
            <span><bdi dir="ltr">{r.item.path}</bdi></span>
            <small>
              <b style:color={['#70dec4', '#ffc479', '#ffa9b7'][r.risk]}>
                {[t('regenerated'), t('review'), t('protected')][r.risk]}
              </b>
              · {r.item.stamp ? date(r.item.stamp / 1000) : ''} · {reportLabel(r.why)}
            </small>
          </div>
        </button>
      {:else}<p>{t('noResults')}</p>{/each}
      {#if report.rows.length > limit}<button onclick={() => (limit += 60)}>
          {t('showMore')}
        </button>{/if}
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
    text-align: start;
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
