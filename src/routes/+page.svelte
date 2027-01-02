<script lang="ts">
  import { t, i18n } from '#lib/i18n.svelte.ts';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { open } from '@tauri-apps/plugin-dialog';
  import { getVersion } from '@tauri-apps/api/app';
  import { HardDrive, FolderOpen, RefreshCw, ChevronRight, Usb } from '@lucide/svelte';
  import { scan, bytes, osPlatform } from '#lib/stores.ts';
  import type { DiskMeta } from '#lib/types.ts';
  let disks = $state<DiskMeta[]>([]),
    loading = $state(false),
    error = $state(''),
    version = $state(''),
    mode = $state('auto');
  async function load() {
    if (loading) return;
    loading = true;
    try {
      disks = (await invoke<DiskMeta[]>('get_disks')).filter(
        (d) =>
          !($osPlatform === 'macos' && d.sMountPoint === '/System/Volumes/Data') &&
          !(
            $osPlatform === 'linux' &&
            /^\/(boot\/efi|snap|var\/snap\/firefox\/common\/host-hunspell)(\/|$)/.test(d.sMountPoint)
          ),
      );
      error = '';
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }
  onMount(() => {
    getVersion()
      .then((v) => (version = v))
      .catch(() => {});
    load();
    const t = setInterval(() => {
      if (!document.hidden) load();
    }, 10000);
    return () => clearInterval(t);
  });
  async function choose() {
    try {
      const p = await open({ directory: true, multiple: false });
      if (p) scan(p, mode);
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="content stack">
  <div class="row wrap">
    <h1 class="grow">{t('storage')}</h1>
    <button title={t('refresh')} disabled={loading} onclick={load}><RefreshCw /></button>
    <button class="primary" onclick={choose}><FolderOpen />{t('choose')}</button>
  </div>
  <div class="row wrap">
    <label for="mode" class="muted">{t('scan')}</label>
    <select id="mode" bind:value={mode}>
      <option value="auto">{t('auto')}</option><option value="full">{t('full')}</option><option
        value="serial"
      >
        {t('serial')}
      </option>{#if $osPlatform === 'windows'}<option value="mft">{t('mft')}</option>{/if}<option
        value="pdu"
      >
        {t('fallback')}
      </option>
    </select>
  </div>
  {#if error}<p class="error">{error}</p>{/if}
  {#each disks as disk}
    {@const used = disk.totalSpace - disk.availableSpace}
    {@const pct = (100 * used) / disk.totalSpace}
    <button
      class="drive"
      onclick={() => scan(disk.sMountPoint, mode)}
      oncontextmenu={(e) => {
        e.preventDefault();
        scan(disk.sMountPoint, 'full');
      }}
    >
      {#if disk.isRemovable}<Usb />{:else}<HardDrive />{/if}
      <div class="grow stack">
        <div class="row">
          <h2 class="grow cut">
            {disk.name || t('localDrive')}
            <span class="muted"><bdi dir="ltr">{disk.sMountPoint}</bdi></span>
          </h2>
          <b>
            {(pct / 100).toLocaleString(i18n.lang, {
              style: 'percent',
              minimumFractionDigits: 1,
              maximumFractionDigits: 1,
            })}
          </b>
        </div>
        <div class="track">
          <div
            style:width={pct + '%'}
            style:background={pct > 90 ? '#ec788a' : pct > 75 ? '#f0a553' : '#738aff'}
          ></div>
        </div>
        <div class="row wrap small">
          <span class="grow">{bytes(used)} {t('of')} {bytes(disk.totalSpace)}</span>{t('free')}
          {bytes(disk.availableSpace)}
        </div>
      </div>
      <ChevronRight />
    </button>
  {:else}<p class="muted">{loading ? t('loading') : t('emptyDrives')}</p>{/each}
  <small>Orbita {version}</small>
</div>

<style>
  .drive {
    width: 100%;
    text-align: start;
    background: var(--panel);
    border: 1px solid var(--line);
    padding: 22px 18px;
    gap: 18px;
    border-radius: 13px;
  }
  .drive :global(svg:first-child) {
    width: 28px;
    height: 28px;
    color: var(--accent);
  }
  .track {
    height: 7px;
    background: var(--line);
    border-radius: 5px;
    overflow: hidden;
  }
  .track div {
    height: 100%;
  }
  b {
    color: var(--accent);
    font-size: 16px;
  }
</style>
