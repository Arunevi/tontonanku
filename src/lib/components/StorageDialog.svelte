<script lang="ts">
  import { FolderCheck, LoaderCircle } from "@lucide/svelte";
  import { store } from "../store.svelte";
  import Modal from "./Modal.svelte";

  const n = $derived(store.storage?.atRisk ?? 0);
</script>

<!-- Android: folder bawaan aplikasi terhapus saat dicopot, jadi tawarkan Movies/TontonanKu. -->
<Modal title="Simpan video di folder HP" onclose={() => store.postponeStorage()}>
  <div class="flex items-start gap-3">
    <div class="grid size-10 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent"><FolderCheck class="size-5" /></div>
    <div class="text-sm text-muted">
      <p>
        {n ? `${n} video sekarang` : "Video"} ada di folder aplikasi, yang ikut terhapus saat TontonanKu dicopot. Di
        <span class="font-medium text-fg">Movies/TontonanKu</span> video tetap aman dan ditemukan lagi setelah aplikasi dipasang ulang.
      </p>
      <p class="mt-3">Android akan membuka halaman izin. Nyalakan <span class="font-medium text-fg">akses semua berkas</span> untuk TontonanKu, lalu kembali ke sini.</p>
      <p class="mt-3 text-xs">TontonanKu hanya memakai folder Movies/TontonanKu.</p>
    </div>
  </div>
  {#if store.storageMove}
    <p class="mt-4 truncate rounded-xl bg-sunken p-3 text-xs text-muted">Memindah {store.storageMove.index}/{store.storageMove.count} · {store.storageMove.title}</p>
  {/if}
  <div class="mt-6 flex justify-end gap-2">
    <button class="btn-ghost" onclick={() => store.postponeStorage()} disabled={store.storageBusy}>Nanti</button>
    <button class="btn-primary" onclick={() => store.makeStorageSafe()} disabled={store.storageBusy}>
      {#if store.storageBusy}<LoaderCircle class="size-4 animate-spin" /> Menunggu…{:else}Beri izin{/if}
    </button>
  </div>
</Modal>
