<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "../api";
  import { childrenOf, descendantIds, flattenTree } from "../collections";
  import { store, type CollectionDialog } from "../store.svelte";
  import Modal from "./Modal.svelte";

  // Buat, ubah nama, pindahkan, dan hapus koleksi. Dibuka dari halaman Koleksi,
  // menu kiri, galeri, dan menu klik kanan.

  let { dialog, onclose }: { dialog: CollectionDialog; onclose: () => void } = $props();

  const allRows = $derived(flattenTree(store.collections));
  let name = $state(untrack(() => (dialog.kind === "rename" ? dialog.collection.name : "")));
  let parentId = $state<number | null>(
    untrack(() => (dialog.kind === "create" ? dialog.parentId : dialog.kind === "move" ? dialog.collection.parentId : null)),
  );
  let busy = $state(false);

  const parent = $derived(store.collections.find((c) => c.id === parentId) ?? null);
  const siblings = $derived(dialog.kind === "create" && parentId != null ? childrenOf(store.collections, parentId) : []);
  const subCount = $derived(dialog.kind === "delete" ? descendantIds(store.collections, dialog.collection.id).size - 1 : 0);
  const blocked = $derived(dialog.kind === "move" ? descendantIds(store.collections, dialog.collection.id) : new Set<number>());

  const title = $derived.by(() => {
    switch (dialog.kind) {
      case "create":
        return dialog.parentId != null && parent ? `Subkoleksi baru di ${parent.name}` : "Koleksi baru";
      case "rename":
        return "Ubah nama koleksi";
      case "move":
        return `Pindahkan ${dialog.collection.name}`;
      case "delete":
        return "Hapus koleksi?";
    }
  });

  async function submit(e?: SubmitEvent) {
    e?.preventDefault();
    if (busy) return;
    busy = true;
    try {
      switch (dialog.kind) {
        case "create": {
          const n = name.trim();
          if (!n) return;
          await api.createCollection(n, parentId);
          store.toast({ tone: "success", title: parent ? "Subkoleksi dibuat" : "Koleksi dibuat", message: parent ? `${n} di dalam ${parent.name}` : n });
          break;
        }
        case "rename": {
          const n = name.trim();
          if (!n || n === dialog.collection.name) return onclose();
          await api.renameCollection(dialog.collection.id, n);
          break;
        }
        case "move":
          await api.moveCollection(dialog.collection.id, parentId);
          break;
        case "delete":
          await api.deleteCollection(dialog.collection.id);
          if (store.filter.collectionId === dialog.collection.id) store.filter = { ...store.filter, collectionId: null };
          break;
      }
      await store.refreshMeta();
      store.bumpLibrary();
      onclose();
    } catch (err) {
      store.error(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal {title} {onclose}>
  {#if dialog.kind === "create" || dialog.kind === "rename"}
    <form onsubmit={submit}>
      {#if siblings.length}
        <p class="-mt-2 mb-3 text-xs text-muted">Sudah ada: {siblings.map((c) => c.name).join(", ")}</p>
      {/if}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="input w-full"
        bind:value={name}
        placeholder={dialog.kind === "create" && dialog.parentId != null ? "mis. nama band" : "mis. Tontonan akhir pekan"}
        maxlength="80"
        autofocus
        aria-label="Nama koleksi"
        onfocus={(e) => e.currentTarget.select()}
      />
      {#if dialog.kind === "create" && dialog.parentId == null}
        <select class="input mt-3 h-10 w-full text-[13px]" bind:value={parentId} aria-label="Letakkan di dalam">
          <option value={null}>Koleksi utama (teratas)</option>
          {#each allRows as row (row.collection.id)}
            <option value={row.collection.id}>{"— ".repeat(row.depth)}Di dalam {row.collection.name}</option>
          {/each}
        </select>
      {/if}
      {#if dialog.kind === "create" && parent}
        <p class="mt-3 text-xs text-muted">Video di subkoleksi ikut tampil saat {parent.name} dibuka.</p>
      {/if}
      <div class="mt-6 flex justify-end gap-2">
        <button type="button" class="btn-ghost" onclick={onclose}>Batal</button>
        <button type="submit" class="btn-primary" disabled={!name.trim() || busy}>{dialog.kind === "create" ? "Buat" : "Simpan"}</button>
      </div>
    </form>
  {:else if dialog.kind === "move"}
    <select class="input h-10 w-full text-[13px]" bind:value={parentId} aria-label="Tujuan">
      <option value={null}>Koleksi utama (teratas)</option>
      {#each allRows.filter((r) => !blocked.has(r.collection.id)) as row (row.collection.id)}
        <option value={row.collection.id}>{"— ".repeat(row.depth)}Di dalam {row.collection.name}</option>
      {/each}
    </select>
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={onclose}>Batal</button>
      <button class="btn-primary" onclick={() => submit()} disabled={busy}>Pindahkan</button>
    </div>
  {:else}
    <p class="text-sm text-muted">
      Koleksi <span class="font-medium text-fg">{dialog.collection.name}</span> akan dihapus. Video di dalamnya tetap ada di galeri{subCount
        ? ", dan subkoleksinya naik satu tingkat (tidak ikut terhapus)"
        : ""}.
    </p>
    <div class="mt-6 flex justify-end gap-2">
      <button class="btn-ghost" onclick={onclose}>Batal</button>
      <button class="btn-primary" onclick={() => submit()} disabled={busy}>Hapus koleksi</button>
    </div>
  {/if}
</Modal>
