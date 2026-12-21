<script lang="ts">
  import { Check, Clapperboard, FolderInput, Pencil, Plus, Send, Trash2, X } from "@lucide/svelte";
  import { api } from "../api";
  import { childrenOf, descendantIds, flattenTree } from "../collections";
  import { store } from "../store.svelte";
  import type { Collection } from "../types";
  import Modal from "../components/Modal.svelte";

  let creating = $state(false);
  let newName = $state("");
  let editingId = $state<number | null>(null);
  let editName = $state("");
  let deleting = $state<Collection | null>(null);
  let newParent = $state<number | null>(null);
  let moving = $state<Collection | null>(null);
  let moveTarget = $state<number | null>(null);

  /** Kirim koleksi utuh (beserta subkoleksi) ke perangkat lain. */
  async function share(c: Collection) {
    try {
      const videos = await api.listVideos({ ...store.filter, search: "", channel: null, favoritesOnly: false, collectionId: c.id, sort: "manual" });
      if (!videos.length) {
        store.toast({ tone: "info", title: "Koleksi ini masih kosong" });
        return;
      }
      store.sharing = { videos, collection: c };
    } catch (e) {
      store.error(e);
    }
  }

  // Halaman ini menampilkan koleksi teratas; subkoleksi dibuka lewat menu kiri.
  const topLevel = $derived(childrenOf(store.collections, null));
  const allRows = $derived(flattenTree(store.collections));
  const subsOf = (id: number) => descendantIds(store.collections, id).size - 1;

  async function move() {
    if (!moving) return;
    try {
      await api.moveCollection(moving.id, moveTarget);
      moving = null;
      await store.refreshMeta();
    } catch (err) {
      store.error(err);
    }
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    try {
      await api.createCollection(newName, newParent);
      newName = "";
      newParent = null;
      creating = false;
      await store.refreshMeta();
    } catch (err) {
      store.error(err);
    }
  }

  async function rename(e: SubmitEvent, id: number) {
    e.preventDefault();
    try {
      await api.renameCollection(id, editName);
      editingId = null;
      await store.refreshMeta();
    } catch (err) {
      store.error(err);
    }
  }

  async function remove() {
    if (!deleting) return;
    try {
      await api.deleteCollection(deleting.id);
      if (store.filter.collectionId === deleting.id) store.filter.collectionId = null;
      deleting = null;
      await store.refreshMeta();
    } catch (err) {
      store.error(err);
    }
  }
</script>

<header class="flex items-end justify-between pt-4">
  <div>
    <h1 class="page-title">Koleksi</h1>
    <p class="mt-1 text-sm text-muted">Kelompokkan video jadi playlist buatanmu sendiri. Koleksi bisa berisi subkoleksi, misalnya Musik → nama band.</p>
  </div>
  <button class="btn-primary" onclick={() => (creating = true)}><Plus class="size-4" /> Koleksi baru</button>
</header>

<div class="mt-8 grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-6">
  {#if creating}
    <form class="card flex aspect-[4/3] flex-col justify-center gap-3 p-5 animate-fade-up" onsubmit={create}>
      <p class="text-sm font-semibold">Nama koleksi</p>
      <!-- svelte-ignore a11y_autofocus -->
      <input class="input" bind:value={newName} placeholder="mis. Tontonan akhir pekan" maxlength="80" autofocus />
      <select class="input h-10 text-[13px]" bind:value={newParent} aria-label="Letakkan di dalam">
        <option value={null}>Koleksi utama (teratas)</option>
        {#each allRows as row (row.collection.id)}
          <option value={row.collection.id}>{"— ".repeat(row.depth)}Di dalam {row.collection.name}</option>
        {/each}
      </select>
      <div class="flex gap-2">
        <button class="btn-primary flex-1" type="submit" disabled={!newName.trim()}>Buat</button>
        <button class="btn-ghost" type="button" onclick={() => (creating = false)}>Batal</button>
      </div>
    </form>
  {/if}

  {#each topLevel as c (c.id)}
    {const cover = $derived(api.fileSrc(c.coverPath))}
    <div class="group relative">
      <button
        class="relative block aspect-[4/3] w-full overflow-hidden rounded-2xl bg-sunken ring-1 ring-line transition-all duration-500 ease-out-soft group-hover:-translate-y-1 group-hover:shadow-card group-hover:ring-accent/40"
        onclick={() => store.openCollection(c.id)}
      >
        {#if cover}
          <img src={cover} alt="" class="absolute inset-0 size-full object-cover transition-transform duration-700 group-hover:scale-105" />
        {:else}
          <div class="absolute inset-0 grid place-items-center bg-gradient-to-br from-accent/25 via-sunken to-sunken">
            <Clapperboard class="size-10 text-fg/30" />
          </div>
        {/if}
        <!-- efek tumpukan -->
        <div class="absolute inset-x-6 -top-px h-2 rounded-b-lg bg-white/10"></div>
        <div class="absolute inset-0 bg-gradient-to-t from-black/85 via-black/20 to-transparent"></div>
        <div class="absolute inset-x-0 bottom-0 p-4 text-left">
          {#if editingId !== c.id}
            <p class="truncate font-display text-lg font-semibold text-white">{c.name}</p>
            <p class="text-xs text-white/70">{c.videoCount} video{subsOf(c.id) ? ` · ${subsOf(c.id)} subkoleksi` : ""}</p>
          {/if}
        </div>
      </button>
      {#if editingId === c.id}
        <form class="absolute inset-x-3 bottom-3 flex gap-1.5" onsubmit={(e) => rename(e, c.id)}>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="input h-9 bg-black/60 text-white" bind:value={editName} maxlength="80" autofocus />
          <button class="icon-btn size-9 bg-accent text-white hover:bg-accent hover:text-white" type="submit" aria-label="Simpan"><Check class="size-4" /></button>
          <button class="icon-btn size-9 bg-black/60 text-white" type="button" onclick={() => (editingId = null)} aria-label="Batal"><X class="size-4" /></button>
        </form>
      {:else}
        <div class="absolute right-3 top-3 flex gap-1.5 opacity-0 transition-opacity group-hover:opacity-100">
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => {
              editingId = c.id;
              editName = c.name;
            }}
            aria-label="Ganti nama"><Pencil class="size-3.5" /></button
          >
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => {
              moving = c;
              moveTarget = c.parentId;
            }}
            aria-label="Pindahkan ke koleksi lain"><FolderInput class="size-3.5" /></button
          >
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => share(c)}
            aria-label="Kirim koleksi ke perangkat lain"
            title="Kirim ke perangkat lain"><Send class="size-3.5" /></button
          >
          <button class="icon-btn size-8 bg-black/60 text-white hover:bg-accent hover:text-white" onclick={() => (deleting = c)} aria-label="Hapus koleksi">
            <Trash2 class="size-3.5" />
          </button>
        </div>
      {/if}
    </div>
  {:else}
    {#if !creating}
      <div class="col-span-full flex flex-col items-center rounded-2xl border border-dashed border-line py-16 text-center">
        <Clapperboard class="size-9 text-muted/60" />
        <p class="mt-3 font-semibold">Belum ada koleksi</p>
        <p class="mt-1 text-sm text-muted">Buat koleksi, lalu simpan video dari menu ⋮ di galeri.</p>
      </div>
    {/if}
  {/each}
</div>

{#if deleting}
  <Modal title="Hapus koleksi?" onclose={() => (deleting = null)}>
    <p class="text-sm text-muted">
      Koleksi <span class="font-medium text-fg">{deleting.name}</span> akan dihapus. Video di dalamnya tetap ada di galeri{subsOf(deleting.id)
        ? ", dan subkoleksinya naik satu tingkat (tidak ikut terhapus)"
        : ""}.
    </p>
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={() => (deleting = null)}>Batal</button>
      <button class="btn-primary" onclick={remove}>Hapus koleksi</button>
    </div>
  </Modal>
{/if}

{#if moving}
  {const blocked = $derived(descendantIds(store.collections, moving.id))}
  <Modal title="Pindahkan {moving.name}" onclose={() => (moving = null)}>
    <select class="input h-10 text-[13px]" bind:value={moveTarget} aria-label="Tujuan">
      <option value={null}>Koleksi utama (teratas)</option>
      {#each allRows.filter((r) => !blocked.has(r.collection.id)) as row (row.collection.id)}
        <option value={row.collection.id}>{"— ".repeat(row.depth)}Di dalam {row.collection.name}</option>
      {/each}
    </select>
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={() => (moving = null)}>Batal</button>
      <button class="btn-primary" onclick={move}>Pindahkan</button>
    </div>
  </Modal>
{/if}
