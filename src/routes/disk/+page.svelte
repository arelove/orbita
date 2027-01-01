<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { goto } from '$app/navigation';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import {
    FolderOpen,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Trash2,
    ChevronLeft,
    ChevronRight,
    LoaderCircle,
    File,
    Folder,
    Download,
    X,
  } from '@lucide/svelte';
  import { getIconForFile, getIconForFolder } from 'vscode-icons-js';
  import { bytes, delta, scanParams, palette, date } from '$lib/stores';
  import type { Progress, Page, Item, Slice } from '$lib/types';
  import Insights from '$lib/components/Insights.svelte';
  let insights = $state(false);
  import SpaceMap from '$lib/components/SpaceMap.svelte';
  let run = $state(''),
    status = $state<Progress | null>(null),
    page = $state.raw<Page | null>(null);
  let error = $state(''),
    note = $state(''),
    busy = $state(false),
    loading = $state(true),
    alive = true;
  let text = $state(''),
    min = $state(0),
    days = $state(0),
    kind = $state(''),
    filters = $state(false),
    folder = $state(0),
    offset = $state(0);
  let chosen = $state.raw<Item[]>([]),
    selected = $state.raw<Item | null>(null),
    other = $state(0),
    modal: HTMLDialogElement;
  let list = $state<HTMLDivElement>(),
    drag: Item | undefined;
  let scroll = $state(0),
    height = $state(450);
  const first = $derived(Math.max(0, Math.floor(scroll / 41) - 6));
  const end = $derived(Math.min(page?.items.length ?? 0, first + Math.ceil(height / 41) + 12));
  let timer: ReturnType<typeof setTimeout>,
    serial = 0;
  const searching = $derived(!!(text || min || days || kind));
  const current = $derived(page?.crumbs.at(-1));
  const parent = $derived(page?.crumbs.at(-2));
  const selectedId = $derived(other ? -2 : (selected?.id ?? -1));
  function reset() {
    text = '';
    min = 0;
    days = 0;
    kind = '';
    offset = 0;
  }
  function query() {
    return { text, min, days, kind, folder, offset };
  }
  async function read() {
    const req = ++serial;
    clearTimeout(timer);
    try {
      const p = await invoke<Page>('inspect', { run, query: query() });
      if (!alive || req !== serial) return;
      scroll = 0;
      page = p;
      selected = p.items[0] ?? null;
      other = 0;
      if (list) list.scrollTop = 0;
    } catch (e) {
      if (req === serial) error = String(e);
    }
  }
  function search() {
    offset = 0;
    serial++;
    clearTimeout(timer);
    timer = setTimeout(read, 230);
  }
  function enter(id: number) {
    reset();
    folder = id;
    read();
  }
  function pick(item: Item) {
    selected = item;
    other = 0;
  }
  function selectSlice(s: Slice) {
    if (s.item) {
      if (selected?.id === s.item.id && s.item.dir) enter(s.item.id);
      else pick(s.item);
    } else {
      other = s.size;
      selected = null;
    }
  }
  function toggle(item: Item) {
    if (item.locked) return;
    chosen = chosen.some((x) => x.id === item.id)
      ? chosen.filter((x) => x.id !== item.id)
      : [...chosen, item];
  }
  async function reveal(item: Item) {
    try {
      await invoke('reveal', { run, id: item.id });
    } catch (e) {
      note = String(e);
    }
  }
  async function start(mode?: string) {
    const params = $scanParams;
    if (!params) {
      goto('/');
      return;
    }
    serial++;
    clearTimeout(timer);
    reset();
    folder = 0;
    page = null;
    status = null;
    chosen = [];
    selected = null;
    error = '';
    loading = true;
    const id = (run = crypto.randomUUID());
    try {
      if (!mode && params.snapshot) await invoke('open_snapshot', { run, id: params.snapshot });
      else await invoke('start_scanning', { run, path: params.disk, mode: mode ?? params.mode });
      if (alive && id === run) await read();
    } catch (e) {
      if (id === run) error = String(e);
    } finally {
      if (id === run) loading = false;
    }
  }
  onMount(() => {
    const sub = listen<Progress>('scan_status', (e) => {
      if (alive && e.payload.run === run) status = e.payload;
    });
    sub
      .then(() => {
        if (alive) start();
      })
      .catch((e) => {
        error = String(e);
        loading = false;
      });
    return () => {
      sub.then((f) => f()).catch(() => {});
    };
  });
  onDestroy(() => {
    alive = false;
    clearTimeout(timer);
    if (run) invoke('stop_scanning', { run }).catch(() => {});
  });
  async function remove() {
    busy = true;
    modal.close();
    try {
      const errs = await invoke<string[]>('trash_items', { run, ids: chosen.map((i) => i.id) });
      note = errs.length
        ? 'Не удалось переместить в корзину: ' + errs.join('\n')
        : 'Перемещено в корзину';
      if (alive) await start('full');
    } catch (e) {
      note = String(e);
    } finally {
      busy = false;
    }
  }
  async function save(json: boolean) {
    busy = true;
    try {
      if (await invoke('export_scan', { run, json })) note = 'Экспорт завершён';
    } catch (e) {
      note = String(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if note}<div class="notice row" role="status">
    <span class="grow">{note}</span><button onclick={() => (note = '')} title="Закрыть"><X /></button>
  </div>{/if}
{#if error}
  <section class="center stack">
    <h2>Сканирование не завершено</h2>
    <p class="error">{error}</p>
    <div class="row wrap">
      <button onclick={() => goto('/')}>К дискам</button><button
        class="primary"
        onclick={() => start('full')}
      >
        Повторить
      </button>
    </div>
  </section>
{:else if loading || !page || !current}
  <section class="center stack" aria-live="polite">
    <LoaderCircle class="spin" size={40} color="#91a5ff" />
    <h2>{$scanParams?.disk}</h2>
    {#if status}<p>{status.count.toLocaleString('ru')} объектов · {bytes(status.bytes)}</p>
      <small>{status.folder}</small>
      {#if status.skipped}<span class="warn">Пропущено {status.skipped}</span>{/if}
    {:else}<p>Подготовка индекса…</p>{/if}
    <button onclick={() => goto('/')}>Отменить</button>
  </section>
{:else}
  {#if insights}<Insights
      {run}
      readonly={page.readonly}
      close={() => (insights = false)}
      select={(item) => {
        insights = false;
        pick(item);
      }}
    />{/if}
  <div class="workspace">
    <section class="map stack">
      <SpaceMap
        slices={page.slices}
        total={current.size}
        title={current.name}
        subtitle={page.engine}
        selected={selectedId}
        onpick={selectSlice}
        up={parent ? () => enter(parent!.id) : undefined}
      />
      <div class="row foot">
        <button class="active" onclick={() => (insights = true)}>Что освободить</button>
        <button disabled={!parent} onclick={() => parent && enter(parent.id)} title="Наверх">
          <ChevronLeft />
        </button>
        <div class="crumbs grow">
          {#each page.crumbs as c}<button title={c.path} onclick={() => enter(c.id)}>
              {c.name}
            </button>{/each}
        </div>
        <button onclick={() => reveal(current!)} title="Показать в папке"><FolderOpen /></button>
      </div>
      <div class="row wrap foot">
        <small class="grow">
          {page.count.toLocaleString('ru')} объектов · {date(page.time)}{page.baseline
            ? ' · ' + delta(page.crumbs[0].delta) + ' с ' + date(page.baseline)
            : ''}
        </small>
        <button disabled={busy} title="Обновить" onclick={() => start('auto')}><RefreshCw /></button>
        <button disabled={busy} title="Экспорт CSV" onclick={() => save(false)}><Download />CSV</button>
        <button disabled={busy} title="Экспорт JSON" onclick={() => save(true)}>JSON</button>
      </div>
    </section>
    <section class="inspect stack">
      <div class="row">
        <Search class="icon" /><input
          class="grow"
          type="search"
          placeholder="Поиск по всему индексу"
          aria-label="Поиск"
          bind:value={text}
          oninput={search}
        />
        <button
          class:active={filters || !!min || !!kind || !!days}
          title="Фильтры"
          onclick={() => (filters = !filters)}
        >
          <SlidersHorizontal />
        </button>
      </div>
      {#if filters}<div class="row wrap">
          <select aria-label="Тип" bind:value={kind} onchange={search}>
            <option value="">Всё</option><option value="file">Файлы</option><option value="dir">
              Папки
            </option>
          </select>
          <select aria-label="Размер" bind:value={min} onchange={search}>
            {#each [0, 10485760, 104857600, 1073741824, 10737418240] as n}<option value={n}>
                {n ? 'От ' + bytes(n) : 'Размер'}
              </option>{/each}
          </select>
          <select aria-label="Дней без изменений" bind:value={days} onchange={search}>
            {#each [0, 30, 90, 180, 365] as n}<option value={n}>
                {n ? n + '+ дней' : 'Возраст'}
              </option>{/each}
          </select>
          <button
            title="Сбросить"
            onclick={() => {
              reset();
              read();
            }}
          >
            <X />
          </button>
        </div>{/if}
      <div class="columns small">
        <span>{searching ? 'Найдено' : 'Объекты'} · {page.total.toLocaleString('ru')}</span><span
          title={page.baseline
            ? 'Сравнение с ' + date(page.baseline)
            : 'Нет предыдущего полного снимка'}
        >
          {page.baseline ? 'С ' + date(page.baseline).slice(0, 5) : 'Изменение'}
        </span><span>Размер</span>
      </div>
      <div
        class="list grow"
        bind:this={list}
        bind:clientHeight={height}
        onscroll={(e) => (scroll = e.currentTarget.scrollTop)}
      >
        <div style:height={first * 41 + 'px'}></div>
        {#each page.items.slice(first, end) as item (item.id)}
          {@const pos = page.slices.findIndex((s) => s.item?.id === item.id)}
          <div
            class="entry row"
            class:current={selected?.id === item.id}
            style:--tone={pos >= 0 ? palette[pos % palette.length] : '#8495b5'}
          >
            {#if !page.readonly}<input
                type="checkbox"
                aria-label={'Выбрать ' + item.name}
                checked={chosen.some((x) => x.id === item.id)}
                disabled={item.locked || busy}
                onchange={() => toggle(item)}
              />{/if}
            <button
              class="columns grow"
              draggable={!item.locked}
              ondragstart={() => (drag = item)}
              ondragend={() => (drag = undefined)}
              title={item.path}
              onclick={() => pick(item)}
              ondblclick={() => (item.dir ? enter(item.id) : reveal(item))}
              oncontextmenu={(e) => {
                e.preventDefault();
                reveal(item);
              }}
            >
              <span class="row cut">
                <i></i><img
                  alt=""
                  width="17"
                  height="17"
                  src={'/fileicons/' +
                    (item.dir ? getIconForFolder(item.name) : getIconForFile(item.name))}
                  onerror={(e) => {
                    (e.currentTarget as HTMLImageElement).src =
                      '/fileicons/default_' + (item.dir ? 'folder' : 'file') + '.svg';
                  }}
                /><span class="cut">{item.name}</span>
              </span>
              <span class="small">{delta(item.delta)}</span><span>{bytes(item.size)}</span>
            </button>
            {#if item.dir}<button class="go" title="Открыть папку" onclick={() => enter(item.id)}>
                <ChevronRight />
              </button>{:else}<span class="go"></span>{/if}
          </div>
        {:else}<p class="muted">{searching ? 'Совпадений нет' : 'Нет доступных объектов'}</p>{/each}
        <div style:height={(page.items.length - end) * 41 + 'px'}></div>
      </div>
      {#if page.total > 100}<div class="row small">
          <button
            disabled={offset === 0}
            onclick={() => {
              offset -= 100;
              read();
            }}
          >
            <ChevronLeft />
          </button>{offset + 1}–{Math.min(page.total, offset + 100)} из {page.total}<button
            disabled={offset + 100 >= page.total}
            onclick={() => {
              offset += 100;
              read();
            }}
          >
            <ChevronRight />
          </button>
        </div>{/if}
      <div class="detail">
        {#if selected}
          {@const s = selected}
          <h3 class="row">
            {#if s.dir}<Folder class="icon" />{:else}<File class="icon" />{/if}<span
              class="grow cut"
              title={s.name}
            >
              {s.name}
            </span>{bytes(s.size)}
          </h3>
          <p class="small" title={s.path}>{s.path}</p>
          <div class="row wrap">
            {#if s.dir}<button class="active" onclick={() => enter(s.id)}>Открыть</button>{/if}<button
              onclick={() => reveal(s)}
            >
              <FolderOpen />Показать в папке
            </button>
            {#if s.locked && !page.readonly}<small class="warn">Защищено</small>{/if}
            {#if !s.locked}<button onclick={() => toggle(s)}>
                {chosen.some((x) => x.id === s.id) ? 'Снять выбор' : 'Выбрать'}
              </button>{/if}
            {#if s.stamp}<small>{date(s.stamp / 1000)}</small>{/if}
          </div>
        {:else if other}<h3>Прочее · {bytes(other)}</h3>
          <small>Небольшие объекты объединены только на карте. Все доступны в списке.</small>{/if}
      </div>
      {#if !page.readonly}
        <div
          class="row drop"
          role="region"
          aria-label="Корзина"
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            if (drag && !chosen.includes(drag)) toggle(drag);
            drag = undefined;
          }}
        >
          {#if chosen.length}<button onclick={() => (chosen = [])} title="Сбросить выбор">
              <X />
            </button><button class="danger grow" disabled={busy} onclick={() => modal.showModal()}>
              <Trash2 />В корзину · {chosen.length}
            </button>
          {:else}<small>Отметьте объекты или перетащите их сюда</small>{/if}
        </div>
      {/if}
    </section>
  </div>
  {#if page.skipped || page.errors.length}<details>
      <summary>Пропущено объектов · {page.skipped} — подробности</summary>{#each page.errors as e}<p>
          {e}
        </p>{/each}
    </details>{/if}
{/if}
<dialog bind:this={modal}>
  <div class="stack">
    <h2>Переместить в корзину?</h2>
    <p>
      Папки будут перемещены целиком. Orbita пропустит их при обнаружении защищённых или недоступных
      объектов.
    </p>
    <ul>
      {#each chosen as c}<li>{c.path} · {bytes(c.size)}</li>{/each}
    </ul>
    <div class="row">
      <button onclick={() => modal.close()}>Отмена</button><button class="danger" onclick={remove}>
        В корзину
      </button>
    </div>
  </div>
</dialog>

<style>
  .workspace {
    display: grid;
    grid-template-columns: minmax(0, 1.22fr) minmax(410px, 1fr);
    flex: 1;
    min-height: 420px;
    grid-template-rows: minmax(0, 1fr);
  }
  .map {
    padding: 18px 20px 10px;
    background: radial-gradient(ellipse at center, #6079ff13, transparent 70%);
    gap: 4px;
    min-height: 0;
  }
  .foot {
    gap: 2px;
  }
  .crumbs {
    display: flex;
    overflow: auto;
    direction: rtl;
    justify-content: safe flex-end;
    flex-direction: row-reverse;
  }
  .crumbs button {
    white-space: nowrap;
    max-width: 230px;
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: ltr;
  }
  .inspect {
    background: var(--panel);
    border-left: 1px solid var(--line);
    padding: 16px 14px;
    min-height: 0;
    gap: 8px;
    overflow: auto;
  }
  .list {
    overflow: auto;
    min-height: 95px;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 83px 86px;
    gap: 5px;
    text-align: right;
    font-size: 12px;
  }
  .columns > *:first-child {
    text-align: left;
  }
  .columns.small {
    padding: 0 31px 0 29px;
  }
  .entry {
    border-radius: 8px;
    padding: 0 3px 0 9px;
    gap: 1px;
    height: 41px;
  }
  .entry:hover {
    background: #ffffff07;
  }
  .entry.current {
    background: color-mix(in srgb, var(--tone) 15%, transparent);
    box-shadow: inset 3px 0 var(--tone);
  }
  .entry .columns {
    padding: 6px;
    min-height: 41px;
  }
  .go {
    width: 24px;
    padding: 2px;
  }
  .entry i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    flex-shrink: 0;
    background: var(--tone);
  }
  .entry img {
    flex: none;
  }
  .detail {
    border-top: 1px solid var(--line);
    padding: 10px 4px 0;
  }
  .detail p,
  ul,
  .notice span {
    overflow: auto;
    max-height: 80px;
    overflow-wrap: anywhere;
    margin: 5px 0;
  }
  ul {
    max-height: 40vh;
  }
  .notice {
    padding: 5px 15px;
    color: var(--accent);
    white-space: pre-wrap;
  }
  .drop {
    border: 1px dashed #3d4968;
    padding: 6px;
    border-radius: 9px;
    justify-content: center;
  }
  details {
    max-height: 140px;
    overflow: auto;
    flex: none;
  }
  @media (max-width: 810px) {
    .workspace {
      display: flex;
      flex-direction: column;
      flex: none;
    }
    .map {
      height: clamp(360px, 65vh, 560px);
    }
    .inspect {
      height: 540px;
      padding: 12px 8px;
      border-left: none;
      border-top: 1px solid var(--line);
    }
  }
</style>
