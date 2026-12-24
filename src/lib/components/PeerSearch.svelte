<script lang="ts">
  // Ditampilkan selama belum ada perangkat lain yang terlihat: mencari, lalu menjelaskan
  // apa yang menghalangi. Dipakai di dialog kirim, nonton bareng, dan Pengaturan.
  import { CircleAlert, LoaderCircle, RefreshCw, Settings2, Wifi } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { api, isTauri } from "../api";
  import { store } from "../store.svelte";

  /** Pencarian yang lancar biasanya selesai jauh di bawah ini. */
  const SLOW_MS = 8000;

  let slow = $state(false);
  let busy = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const lan = $derived(store.lan);
  const mode = $derived(lan?.state ?? "off");
  const os = $derived(lan?.os ?? "");

  function search() {
    slow = false;
    clearTimeout(timer);
    timer = setTimeout(() => (slow = true), SLOW_MS);
    void api.lanSearch().catch(() => {});
  }

  onMount(() => {
    void store.refreshLan();
    search();
    return () => clearTimeout(timer);
  });

  async function turnOn() {
    busy = true;
    await store.setLan(true);
    busy = false;
    search();
  }

  /** Android menanyakan izinnya langsung; setelah dua kali ditolak hanya bisa lewat Pengaturan. */
  async function allow() {
    try {
      if (os === "android" && (await api.lanPermission(true))) search();
      else await api.lanOpenSettings();
    } catch (e) {
      store.error(e, "Pengaturan tidak bisa dibuka");
    }
  }
</script>

<div class="text-sm">
  {#if mode === "off"}
    <p>Berbagi di jaringan lokal masih mati di perangkat ini.</p>
    <button class="btn-soft mt-3 h-9" onclick={turnOn} disabled={busy || !isTauri}>
      {#if busy}<LoaderCircle class="size-4 animate-spin" />{:else}<Wifi class="size-4" />{/if} Nyalakan
    </button>
  {:else if mode === "failed"}
    <p class="flex items-start gap-2 font-medium"><CircleAlert class="mt-0.5 size-4 shrink-0 text-accent" /> Pencarian perangkat belum bisa dimulai.</p>
    <p class="mt-1 leading-relaxed text-muted">{lan?.error ?? ""} Aplikasi mencoba lagi sendiri. Bila tetap begini, tutup aplikasi TontonanKu lain yang masih terbuka.</p>
  {:else if mode === "offline"}
    <p class="flex items-start gap-2 font-medium"><CircleAlert class="mt-0.5 size-4 shrink-0 text-accent" /> Perangkat ini belum tersambung ke jaringan lokal.</p>
    <p class="mt-1 leading-relaxed text-muted">Sambungkan ke Wi-Fi yang sama dengan perangkat lain. Pencarian lanjut sendiri.</p>
  {:else if mode === "blocked"}
    <p class="flex items-start gap-2 font-medium">
      <CircleAlert class="mt-0.5 size-4 shrink-0 text-accent" />
      {os === "macos" ? "macOS" : os === "android" ? "Android" : "Sistem"} memblokir TontonanKu di jaringan lokal.
    </p>
    <p class="mt-1 leading-relaxed text-muted">
      {#if os === "macos"}
        Bila muncul pertanyaan izin, pilih Izinkan. Bila tidak, buka Privasi & Keamanan → Jaringan Lokal, matikan lalu nyalakan TontonanKu, kemudian buka ulang
        aplikasinya.
      {:else if os === "android"}
        Izinkan TontonanKu mengakses perangkat di sekitar supaya bisa menemukan dan ditemukan perangkat lain.
      {:else}
        Izinkan TontonanKu di firewall untuk jaringan pribadi.
      {/if}
    </p>
    {#if os === "macos" || os === "android"}
      <button class="btn-soft mt-3 h-9" onclick={allow}><Settings2 class="size-4" /> {os === "android" ? "Izinkan" : "Buka pengaturan izin"}</button>
    {/if}
  {:else}
    <p class="flex items-start gap-2 text-muted">
      <LoaderCircle class="mt-0.5 size-4 shrink-0 animate-spin" />
      {slow ? "Belum ada perangkat yang terlihat. Masih mencari…" : "Mencari perangkat…"}
    </p>
    {#if slow}
      <ul class="mt-3 flex list-disc flex-col gap-1.5 pl-5 leading-relaxed text-muted">
        <li>
          <span class="font-medium text-fg">Di perangkat lain:</span> buka TontonanKu, lalu nyalakan "Berbagi di jaringan lokal" di Pengaturan. Sakelar itu mati lagi
          bila aplikasinya baru dipasang ulang.
        </li>
        <li><span class="font-medium text-fg">Bila itu HP Android 17 ke atas:</span> pakai TontonanKu 0.2.14 atau lebih baru dan izinkan perangkat di sekitar.</li>
        <li><span class="font-medium text-fg">Jaringan:</span> keduanya di Wi-Fi yang sama, bukan Wi-Fi tamu, dan VPN mati.</li>
        {#if os === "macos"}
          <li><span class="font-medium text-fg">Di Mac ini:</span> matikan lalu nyalakan izin Jaringan Lokal untuk TontonanKu, lalu buka ulang aplikasinya.</li>
        {:else if os === "windows"}
          <li><span class="font-medium text-fg">Di Windows ini:</span> izinkan TontonanKu di firewall untuk jaringan pribadi.</li>
        {/if}
      </ul>
      <div class="mt-3 flex flex-wrap gap-2">
        <button class="btn-soft h-9" onclick={search}><RefreshCw class="size-4" /> Cari lagi</button>
        {#if os === "macos"}
          <button class="btn-ghost h-9" onclick={allow}><Settings2 class="size-4" /> Izin Jaringan Lokal</button>
        {/if}
      </div>
    {/if}
  {/if}
</div>
