<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import { api } from "../api";
  import { flattenTree } from "../collections";
  import { store } from "../store.svelte";
  import type { Video } from "../types";
  import Modal from "./Modal.svelte";

  let { video, onclose }: { video: Video; onclose: () => void } = $props();
  let newName = $state("");

  async function toggle(id: number) {
    const present = !video.collectionIds.includes(id);
    video.collectionIds = present ? [...video.collectionIds, id] : video.collectionIds.filter((x) => x !== id);
    try {
      await api.setInCollection(id, video.id, present);
      await store.refreshMeta();
      if (store.filter.collectionId === id) store.libraryVersion++;
    } catch (e) {
      store.error(e);
    }
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const name = newName.trim();
    if (!name) return;
    try {
      const id = await api.createCollection(name);
      newName = "";
      await toggle(id);
    } catch (err) {
      store.error(err);
    }
  }
</script>

<Modal title="Simpan ke koleksi" {onclose}>
  <p class="-mt-2 mb-4 line-clamp-1 text-sm text-muted">{video.title}</p>
  <div class="flex max-h-72 flex-col gap-1 overflow-y-auto">
    {#each flattenTree(store.collections) as row (row.collection.id)}
      {const c = $derived(row.collection)}
      {const on = $derived(video.collectionIds.includes(c.id))}
      <button
        class="flex h-11 items-center gap-3 rounded-xl px-3 text-left text-sm hover:bg-fg/5"
        style="padding-left: {12 + row.depth * 20}px"
        onclick={() => toggle(c.id)}
      >
        <span
          class="grid size-5 place-items-center rounded-md border transition-colors {on
            ? 'border-accent bg-accent text-white'
            : 'border-line'}"
        >
          {#if on}<Check class="size-3.5" strokeWidth={3} />{/if}
        </span>
        <span class="flex-1 truncate">{c.name}</span>
        <span class="text-xs text-muted">{c.videoCount} video</span>
      </button>
    {:else}
      <p class="py-4 text-center text-sm text-muted">Belum ada koleksi. Buat yang pertama di bawah.</p>
    {/each}
  </div>
  <form class="mt-4 flex gap-2" onsubmit={create}>
    <input class="input h-10" placeholder="Nama koleksi baru" bind:value={newName} maxlength="80" />
    <button class="btn-soft h-10 shrink-0" type="submit" disabled={!newName.trim()}><Plus class="size-4" /> Buat</button>
  </form>
  <div class="mt-5 flex justify-end">
    <button class="btn-primary" onclick={onclose}>Selesai</button>
  </div>
</Modal>
