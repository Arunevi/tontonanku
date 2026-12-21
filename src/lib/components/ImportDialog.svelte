<script lang="ts">
  import { CONVERT_EXTENSIONS } from "../api";
  import { store } from "../store.svelte";
  import Modal from "./Modal.svelte";

  let { paths, onclose }: { paths: string[]; onclose: () => void } = $props();
  let copy = $state(localStorage.getItem("ttk.importCopy") !== "0");
  const names = $derived(paths.map((p) => p.split(/[\\/]/).pop() ?? p));
  const toConvert = $derived(names.filter((n) => CONVERT_EXTENSIONS.includes(n.split(".").pop()?.toLowerCase() ?? "")).length);

  function start() {
    localStorage.setItem("ttk.importCopy", copy ? "1" : "0");
    store.runImport(paths, copy);
  }
</script>

<Modal title={paths.length === 1 ? "Impor 1 berkas" : `Impor ${paths.length} berkas`} {onclose}>
  <ul class="max-h-40 overflow-y-auto rounded-xl bg-sunken p-3 text-[13px]">
    {#each names as n, i (i)}
      <li class="truncate py-0.5" title={paths[i]}>{n}</li>
    {/each}
  </ul>
  <div class="mt-4 flex flex-col gap-2">
    <label class="flex cursor-pointer items-start gap-3 rounded-xl border p-3 text-sm {copy ? 'border-accent/50 bg-accent-soft' : 'border-line'}">
      <input type="radio" name="import-mode" checked={copy} onchange={() => (copy = true)} class="mt-0.5 accent-[var(--accent)]" />
      <span>
        Salin ke folder TontonanKu
        <span class="mt-0.5 block text-xs text-muted">Video tetap bisa diputar walau berkas aslinya dihapus atau disk luarnya dicabut. Butuh ruang tambahan.</span>
      </span>
    </label>
    <label class="flex cursor-pointer items-start gap-3 rounded-xl border p-3 text-sm {!copy ? 'border-accent/50 bg-accent-soft' : 'border-line'}">
      <input type="radio" name="import-mode" checked={!copy} onchange={() => (copy = false)} class="mt-0.5 accent-[var(--accent)]" />
      <span>
        Biarkan di tempatnya
        <span class="mt-0.5 block text-xs text-muted">Tidak memakan ruang tambahan. Video tidak bisa diputar bila berkas aslinya dipindah atau dihapus.</span>
      </span>
    </label>
  </div>
  {#if toConvert}
    <p class="mt-3 rounded-xl bg-sunken p-3 text-xs text-muted">
      {paths.length === 1 ? "Berkas ini" : `${toConvert} berkas`} (MKV, AVI, dan sejenisnya) akan diubah ke MP4 di folder TontonanKu agar bisa diputar. Berkas aslinya tidak diubah. Bila isinya sudah cocok, prosesnya cepat; bila harus diubah ulang, bisa beberapa menit.
    </p>
  {/if}
  <div class="mt-6 flex justify-end gap-2">
    <button class="btn-ghost" onclick={onclose}>Batal</button>
    <button class="btn-primary" onclick={start}>Impor</button>
  </div>
</Modal>
