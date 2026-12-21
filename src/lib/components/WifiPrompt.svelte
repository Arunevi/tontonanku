<script lang="ts">
  import { store } from "../store.svelte";
  import Modal from "./Modal.svelte";

  let { ids, ssid, onclose }: { ids: string[]; ssid: string | null; onclose: () => void } = $props();

  async function downloadAnyway() {
    await store.resumeDownloads(ids);
    onclose();
  }

  function later() {
    store.toast({ tone: "info", title: "Unduhan menunggu", message: "Unduhan mulai sendiri saat tersambung ke Wi-Fi pilihan." });
    onclose();
  }
</script>

<Modal title="Wi-Fi ini bukan pilihan" onclose={later}>
  <p class="text-sm text-muted">
    Kamu sedang memakai Wi-Fi <span class="font-semibold text-fg">{ssid ? `"${ssid}"` : "lain"}</span>, yang tidak ada di daftar Wi-Fi untuk mengunduh.
    {ids.length > 1 ? `${ids.length} unduhan` : "Unduhan ini"} dijeda dan akan mulai sendiri saat tersambung ke Wi-Fi pilihan.
  </p>
  <div class="mt-6 flex justify-end gap-2">
    <button class="btn-ghost" onclick={later}>Nanti saja</button>
    <button class="btn-primary" onclick={downloadAnyway}>Tetap unduh</button>
  </div>
</Modal>
