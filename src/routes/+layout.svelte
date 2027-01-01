<script lang="ts">
 import '../app.css';
 import TitleBar from '$lib/components/TitleBar.svelte';
 import {osPlatform} from '$lib/stores';
 import {platform} from '@tauri-apps/plugin-os';
 import {onMount} from 'svelte';
 let {children}=$props();
 onMount(()=>{try{osPlatform.set(platform())}catch{osPlatform.set('unknown')}})
</script>
<svelte:head><title>Orbita</title></svelte:head>
<div class="shell">
<TitleBar/>
<main>{@render children()}</main>
</div>
