<script lang="ts">
  import { History, LoaderCircle } from "@lucide/svelte";
  import { api } from "../api";
  import { formatRelative } from "../format";
  import { store } from "../store.svelte";
  import type { FoundBackup } from "../types";
  import Modal from "./Modal.svelte";

  let { found }: { found: FoundBackup } = $props();
  let busy = $state(false);

  /** Ditutup tanpa memilih: ditanya lagi saat aplikasi dibuka berikutnya. */
  const later = () => (store.foundBackup = null);

  async function run(fn: () => Promise<void>, title: string) {
    busy = true;
    try {
      await fn();
      store.foundBackup = null;
    } catch (e) {
      store.error(e, title);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Pustaka lama ditemukan" onclose={later}>
  <div class="flex items-start gap-3">
    <div class="grid size-10 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent"><History class="size-5" /></div>
    <div class="text-sm text-muted">
      <p>
        Folder video menyimpan cadangan {formatRelative(found.createdAt)}{found.device ? ` dari ${found.device}` : ""}, berisi
        <span class="font-medium text-fg">{found.videos} video dan {found.collections} koleksi</span>.
      </p>
      <p class="mt-3">
        {found.present === found.videos ? "Semua berkas videonya masih ada." : `${found.present} berkas videonya masih ada di sini.`}
        Favorit, posisi tonton, dan langganan ikut kembali.
      </p>
    </div>
  </div>
  <div class="mt-6 flex justify-end gap-2">
    <button class="btn-ghost" onclick={() => run(() => api.backupDismissFound(), "Gagal")} disabled={busy}>Mulai kosong</button>
    <button
      class="btn-primary"
      onclick={() => run(async () => store.afterRestore(await api.backupRestoreFound()), "Pustaka gagal dipulihkan")}
      disabled={busy}
    >
      {#if busy}<LoaderCircle class="size-4 animate-spin" /> Memulihkan…{:else}Pulihkan{/if}
    </button>
  </div>
</Modal>
