<script lang="ts">
  import { t, i18n, languages } from '$lib/i18n.svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { Minus, Square, X, HardDrive, History } from '@lucide/svelte';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  let { local }: { local: () => void } = $props();
  const win = getCurrentWindow();
</script>

<header data-tauri-drag-region>
  <strong><img src="/fileicons/icon.svg" width="27" alt="" />Orbita</strong>
  <button
    class:active={$page.url.pathname === '/'}
    onclick={() => {
      local();
      goto('/');
    }}
    title={t('drivesTitle')}
  >
    <HardDrive /><span>{t('drives')}</span>
  </button>
  <button
    class:active={$page.url.pathname === '/history'}
    onclick={() => goto('/history')}
    title={t('history')}
  >
    <History /><span>{t('history')}</span>
  </button>
  <div class="grow" data-tauri-drag-region></div>
  <select title={t('language')} aria-label={t('language')} bind:value={i18n.lang}>
    {#each Object.entries(languages) as [code, label]}
      <option value={code} lang={code} dir="auto">{label}</option>
    {/each}
  </select>
  <button onclick={() => win.minimize()} title={t('minimize')}><Minus /></button>
  <button onclick={() => win.toggleMaximize()} title={t('maximize')}>
    <Square size={13} />
  </button>
  <button class="close" onclick={() => win.close()} title={t('close')}><X /></button>
</header>

<style>
  header {
    display: flex;
    align-items: center;
    padding: 6px 9px 6px 16px;
    gap: 3px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    user-select: none;
    flex: none;
  }
  strong {
    display: flex;
    align-items: center;
    gap: 8px;
    letter-spacing: -0.4px;
    font-size: 17px;
    font-weight: 650;
    margin-inline-end: 18px;
    pointer-events: none;
  }
  .grow {
    align-self: stretch;
  }
  .close:hover {
    background: #b2384b;
  }
  select {
    font-size: 12px;
    padding: 4px 5px;
    max-width: 110px;
    margin-inline-end: 6px;
  }
  @media (max-width: 440px) {
    strong img {
      display: none;
    }
    button {
      padding-inline: 6px;
    }
  }
  @media (max-width: 600px) {
    span {
      display: none;
    }
    strong {
      margin-inline-end: 4px;
    }
    header {
      padding-left: 8px;
    }
  }
</style>
