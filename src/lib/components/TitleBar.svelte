<script lang="ts">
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
    title="Диски и папки"
  >
    <HardDrive /><span>Диски</span>
  </button>
  <button
    class:active={$page.url.pathname === '/history'}
    onclick={() => goto('/history')}
    title="История"
  >
    <History /><span>История</span>
  </button>
  <div class="grow" data-tauri-drag-region></div>
  <button onclick={() => win.minimize()} title="Свернуть"><Minus /></button>
  <button onclick={() => win.toggleMaximize()} title="Развернуть или восстановить">
    <Square size={13} />
  </button>
  <button class="close" onclick={() => win.close()} title="Закрыть"><X /></button>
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
    margin-right: 18px;
    pointer-events: none;
  }
  .grow {
    align-self: stretch;
  }
  .close:hover {
    background: #b2384b;
  }
  @media (max-width: 520px) {
    span {
      display: none;
    }
    strong {
      margin-right: 4px;
    }
    header {
      padding-left: 8px;
    }
  }
</style>
