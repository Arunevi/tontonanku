<script lang="ts">
  import { onMount } from "svelte";
  import { initApi } from "./lib/api";
  import { store } from "./lib/store.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import GalleryPage from "./lib/pages/GalleryPage.svelte";
  import DownloadPage from "./lib/pages/DownloadPage.svelte";
  import CollectionsPage from "./lib/pages/CollectionsPage.svelte";
  import SettingsPage from "./lib/pages/SettingsPage.svelte";
  import Player from "./lib/pages/Player.svelte";
  import InspectDialog from "./lib/components/InspectDialog.svelte";
  import Modal from "./lib/components/Modal.svelte";
  import ToolsSetup from "./lib/components/ToolsSetup.svelte";

  let ready = $state(false);
  let failed = $state<string | null>(null);

  const routes = ["gallery", "downloads", "collections", "settings"] as const;

  function syncFromHash() {
    const hash = location.hash.slice(1) as (typeof routes)[number];
    if (routes.includes(hash) && store.route !== hash) store.route = hash;
  }

  // Simpan halaman aktif di hash URL agar bisa di-deep-link (dipakai juga oleh script screenshot).
  $effect(() => {
    if (ready && location.hash.slice(1) !== store.route) history.replaceState(null, "", `#${store.route}`);
  });

  onMount(async () => {
    try {
      await initApi();
      await store.init();
      syncFromHash();
      window.addEventListener("hashchange", syncFromHash);
      ready = true;
    } catch (e) {
      failed = e && typeof e === "object" && "message" in e ? String(e.message) : String(e);
    }
  });
</script>

{#if failed}
  <div class="grid h-full place-items-center p-10 text-center">
    <div>
      <p class="font-display text-xl font-semibold">TontonanKu gagal dimulai</p>
      <p class="mt-2 text-sm text-muted">{failed}</p>
    </div>
  </div>
{:else if ready}
  <div class="flex h-full">
    <Sidebar />
    <main class="relative min-w-0 flex-1 overflow-y-auto">
      <div data-tauri-drag-region class="sticky top-0 z-20 h-7 w-full"></div>
      {#key store.route}
        <!-- Ruang ekstra di bawah supaya pemutar mini tidak menutupi isi halaman. -->
        <div class="animate-fade-up px-10 {store.player?.mode === 'mini' ? 'pb-56' : 'pb-16'}">
          {#if store.route === "gallery"}
            <GalleryPage />
          {:else if store.route === "downloads"}
            <DownloadPage />
          {:else if store.route === "collections"}
            <CollectionsPage />
          {:else}
            <SettingsPage />
          {/if}
        </div>
      {/key}
    </main>
  </div>
  {#if store.player}
    {#key store.player.video.id}
      <Player />
    {/key}
  {/if}
  {#if store.tools && !store.tools.ready && !store.toolsDialogHidden}
    <Modal title="Selamat datang di TontonanKu" onclose={() => (store.toolsDialogHidden = true)} width="max-w-lg">
      <ToolsSetup />
      <div class="mt-4 flex justify-start">
        <button class="btn-ghost h-9 text-muted" onclick={() => (store.toolsDialogHidden = true)}>
          {store.tools.installing ? "Lanjut di latar belakang" : "Nanti saja"}
        </button>
      </div>
    </Modal>
  {/if}
  {#if store.inspecting}
    <InspectDialog video={store.inspecting} onclose={() => (store.inspecting = null)} />
  {/if}
  <Toasts />
{:else}
  <div class="grid h-full place-items-center">
    <img src="/logo.svg" alt="" class="size-14 animate-pulse rounded-2xl" />
  </div>
{/if}
