<script lang="ts">
  import { t, i18n } from '#lib/i18n.svelte.ts';
  import '../app.css';
  import TitleBar from '#lib/components/TitleBar.svelte';
  import { osPlatform } from '#lib/stores.ts';
  import { platform } from '@tauri-apps/plugin-os';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { HardDrive, Terminal, Boxes } from '@lucide/svelte';
  import Environments from '#lib/components/Environments.svelte';
  import { invoke } from '@tauri-apps/api/core';
  $effect(() => {
    const lang = i18n.lang;
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    try {
      localStorage.setItem('orbita.language', lang);
    } catch {
      /* Session-only when storage is disabled. */
    }
    invoke('set_language', { lang }).catch((e) => {
      notes = [String(e)];
    });
  });
  let notes = $state<string[]>([]);
  onMount(() => {
    let pending = false;
    async function monitor() {
      if (pending) return;
      pending = true;
      try {
        const updates = await invoke<string[]>('monitor');
        if (updates.length) notes = updates;
      } catch (e) {
        notes = [String(e)];
      } finally {
        pending = false;
      }
    }
    const first = setTimeout(monitor, 5000),
      timer = setInterval(monitor, 3600000);
    return () => {
      clearInterval(timer);
      clearTimeout(first);
    };
  });
  let source = $state('disk');
  $effect(() => {
    const path = page.url.pathname;
    if (path) source = 'disk';
  });
  let { children } = $props();
  onMount(() => {
    try {
      osPlatform.set(platform());
    } catch {
      osPlatform.set('unknown');
    }
  });
</script>

<svelte:head><title>Orbita</title></svelte:head>
<div class="shell">
  <TitleBar local={() => (source = 'disk')} />
  {#if notes.length}<button onclick={() => (notes = [])} class="warn">
      {notes.join(' · ')} ×
    </button>{/if}
  {#if page.url.pathname !== '/history'}
    <nav class="row">
      <button class:active={source === 'disk'} onclick={() => (source = 'disk')}>
        <HardDrive />{t('local')}
      </button>
      {#if $osPlatform === 'windows'}<button
          class:active={source === 'WSL'}
          onclick={() => (source = 'WSL')}
        >
          <Terminal />WSL
        </button>{/if}
      <button class:active={source === 'Docker'} onclick={() => (source = 'Docker')}>
        <Boxes />Docker
      </button>
    </nav>
  {/if}
  <main class:hidden={source !== 'disk'}>{@render children()}</main>
  {#if source !== 'disk'}<main>
      {#key source}<Environments {source} />{/key}
    </main>{/if}
  <style>
    nav {
      padding: 7px 14px;
      border-bottom: 1px solid var(--line);
    }
    .hidden {
      display: none;
    }
  </style>
</div>
