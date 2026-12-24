<script lang="ts">
  import { Clapperboard, EllipsisVertical, FolderInput, Pencil, Plus, Send, Trash2 } from "@lucide/svelte";
  import { api } from "../api";
  import { childrenOf, descendantIds } from "../collections";
  import { store } from "../store.svelte";
  import { collectionAreaMenu, collectionMenu } from "../menus";

  // Halaman ini menampilkan koleksi teratas; subkoleksi dibuka lewat menu kiri, atau di HP dari halaman koleksinya.
  const topLevel = $derived(childrenOf(store.collections, null));
  const subsOf = (id: number) => descendantIds(store.collections, id).size - 1;
</script>

{#snippet about()}
  <p class="mt-1 text-sm text-muted">Kelompokkan video jadi playlist buatanmu sendiri. Koleksi bisa berisi subkoleksi, misalnya Musik → nama band.</p>
{/snippet}

<header class="flex justify-between pt-4 {store.narrow ? 'items-center gap-4' : 'items-end'}">
  <div>
    <h1 class="page-title">Koleksi</h1>
    {#if !store.narrow}{@render about()}{/if}
  </div>
  <button class="btn-primary {store.narrow ? 'shrink-0' : ''}" onclick={() => (store.collectionDialog = { kind: "create", parentId: null })}><Plus class="size-4" /> Koleksi baru</button>
</header>
{#if store.narrow}{@render about()}{/if}

<div
  class="mt-8 grid min-h-[50vh] content-start {store.narrow ? 'grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-3' : 'grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-6'}"
  role="list"
  oncontextmenu={(e) => store.openContextMenu(e, collectionAreaMenu())}
>
  {#each topLevel as c (c.id)}
    {const cover = $derived(api.fileSrc(c.coverPath))}
    <div class="group relative" role="listitem" oncontextmenu={(e) => store.openContextMenu(e, collectionMenu(c))}>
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
          <p class="truncate font-display text-lg font-semibold text-white">{c.name}</p>
          <p class="text-xs text-white/70">{c.videoCount} video{subsOf(c.id) ? ` · ${subsOf(c.id)} subkoleksi` : ""}</p>
        </div>
      </button>
      {#if store.narrow}
        <button
          class="icon-btn absolute right-1.5 top-1.5 size-10 bg-black/50 text-white"
          onclick={(e) => store.openMenuAt(e.currentTarget, `collection:${c.id}`, collectionMenu(c))}
          aria-label="Menu koleksi {c.name}"
          aria-haspopup="menu"
        >
          <EllipsisVertical class="size-5" />
        </button>
      {:else}
      <div class="absolute right-3 top-3 flex gap-1.5 opacity-0 transition-opacity group-hover:opacity-100">
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => (store.collectionDialog = { kind: "rename", collection: c })}
            aria-label="Ubah nama"
            title="Ubah nama"><Pencil class="size-3.5" /></button
          >
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => (store.collectionDialog = { kind: "move", collection: c })}
            aria-label="Pindahkan ke koleksi lain"
            title="Pindahkan"><FolderInput class="size-3.5" /></button
          >
          <button
            class="icon-btn size-8 bg-black/60 text-white hover:bg-black/80 hover:text-white"
            onclick={() => store.shareCollection(c)}
            aria-label="Kirim koleksi ke perangkat lain"
            title="Kirim ke perangkat lain"><Send class="size-3.5" /></button
          >
          <button class="icon-btn size-8 bg-black/60 text-white hover:bg-accent hover:text-white" onclick={() => (store.collectionDialog = { kind: "delete", collection: c })} aria-label="Hapus koleksi" title="Hapus">
            <Trash2 class="size-3.5" />
          </button>
        </div>
      {/if}
    </div>
  {:else}
    <div class="col-span-full flex flex-col items-center rounded-2xl border border-dashed border-line py-16 text-center">
      <Clapperboard class="size-9 text-muted/60" />
      <p class="mt-3 font-semibold">Belum ada koleksi</p>
      <p class="mt-1 text-sm text-muted">Buat koleksi, lalu simpan video dari menu ⋮ atau klik kanan di galeri.</p>
    </div>
  {/each}
</div>
