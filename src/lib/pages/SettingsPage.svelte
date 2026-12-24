<script lang="ts">
  import { Check, Download, History, Save, ShieldCheck, CircleArrowUp, CircleAlert, CircleCheck, ExternalLink, FolderOpen, Laptop, LoaderCircle, Monitor, Moon, RefreshCw, Sun, Wifi, WifiOff } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { api, isAndroid, isTauri } from "../api";
  import { formatBytes, qualityChoices, qualityLabel, toAppError } from "../format";
  import { store } from "../store.svelte";
  import { segmentLabels } from "../marks";
  import type { MissingInfo, Quality, SegmentCategory, ToolInfo, WifiInfo } from "../types";
  import Segmented from "../components/Segmented.svelte";
  import ToolsSetup from "../components/ToolsSetup.svelte";

  let tools = $state<ToolInfo | null>(null);
  let wifi = $state<WifiInfo | null>(null);
  let wifiLoading = $state(false);
  /** Wi-Fi pilihan, ditambah yang tersimpan; yang pernah dipilih tetap tampil walau tidak tersimpan lagi. */
  const wifiNames = $derived.by(() => {
    const names = [...(wifi?.saved ?? [])];
    for (const n of s.wifiAllowed ?? []) if (!names.includes(n)) names.push(n);
    return names;
  });
  let updating = $state(false);
  let updateMessage = $state<{ ok: boolean; text: string } | null>(null);

  const s = $derived(store.settings!);
  const qualityOptions = qualityChoices.map((q) => ({ value: q as Quality, label: qualityLabel(q) }));

  onMount(async () => {
    tools = await api.toolInfo().catch(() => null);
    if (!isAndroid) await loadWifi();
  });

  async function loadWifi() {
    wifiLoading = true;
    wifi = await api.wifiInfo().catch(() => null);
    wifiLoading = false;
  }

  // Status Wi-Fi berubah (pindah jaringan, izin lokasi diberikan): muat ulang daftar.
  let lastNet = "";
  $effect(() => {
    const n = store.network;
    const key = n ? `${n.state}|${n.ssid}` : "";
    if (key && lastNet && key !== lastNet) loadWifi();
    lastNet = key;
  });

  async function toggleWifi(name: string, on: boolean) {
    const list = (s.wifiAllowed ?? []).filter((n) => n !== name);
    if (on) list.push(name);
    await store.saveSettings({ wifiAllowed: list });
    setTimeout(loadWifi, 600);
  }

  function toggleSkip(id: SegmentCategory) {
    const list = s.skipSegments ?? [];
    store.saveSettings({ skipSegments: list.includes(id) ? list.filter((x) => x !== id) : [...list, id] });
  }

  async function askPermission() {
    await api.wifiRequestPermission().catch(() => {});
    setTimeout(loadWifi, 3000);
  }

  // Muat ulang versi yt-dlp setelah alat selesai diunduh.
  $effect(() => {
    if (store.tools?.ready && !store.tools.installing) api.toolInfo().then((t) => (tools = t)).catch(() => {});
  });

  async function setLan(on: boolean) {
    await store.saveSettings({ lanEnabled: on });
    await store.refreshLan();
    if (on && !store.lanRunning) {
      store.toast({ tone: "error", title: "Jaringan lokal gagal dinyalakan", message: "Port 47390/47391 mungkin dipakai aplikasi lain. Tutup aplikasi itu lalu coba lagi." }, 9000);
    }
  }

  function saveName(name: string) {
    const n = name.trim();
    if (n && n !== s.deviceName) store.saveSettings({ deviceName: n });
  }

  async function pickFolder() {
    try {
      const dir = await api.pickFolder(s.downloadDir);
      if (dir) await store.saveSettings({ downloadDir: dir });
    } catch (e) {
      store.error(e);
    }
  }

  let backupBusy = $state(false);
  let missing = $state<MissingInfo | null>(null);

  $effect(() => {
    void store.libraryVersion;
    api.backupMissing().then((m) => (missing = m)).catch(() => {});
  });

  async function withBackup(title: string, fn: () => Promise<void>) {
    backupBusy = true;
    try {
      await fn();
    } catch (e) {
      store.error(e, title);
    } finally {
      backupBusy = false;
      missing = await api.backupMissing().catch(() => missing);
    }
  }

  const exportBackup = () =>
    withBackup("Cadangan gagal disimpan", async () => {
      if (await api.backupExport()) store.toast({ tone: "success", title: "Cadangan disimpan" });
    });
  const importBackup = () =>
    withBackup("Cadangan gagal dipulihkan", async () => {
      const r = await api.backupImport();
      if (r) await store.afterRestore(r);
    });
  const downloadMissing = () =>
    withBackup("Gagal menambahkan ke antrean", async () => {
      const n = await api.backupDownloadMissing();
      store.toast(n ? { tone: "success", title: `${n} unduhan masuk antrean` } : { tone: "info", title: "Semuanya sudah ada di antrean" });
    });
  const forgetMissing = () => withBackup("Gagal", () => api.backupForgetMissing());

  async function updateYtdlp() {
    updating = true;
    updateMessage = null;
    try {
      updateMessage = { ok: true, text: await api.updateYtdlp() };
      tools = await api.toolInfo().catch(() => tools);
    } catch (e) {
      const msg = e && typeof e === "object" && "message" in e ? String(e.message) : String(e);
      updateMessage = { ok: false, text: msg };
    } finally {
      updating = false;
    }
  }
</script>

{#snippet row(title: string, desc: string)}
  <div class="min-w-0 flex-1">
    <p class="text-sm font-semibold">{title}</p>
    <p class="mt-0.5 text-[13px] text-muted">{desc}</p>
  </div>
{/snippet}

<header class="pt-4">
  <h1 class="page-title">Pengaturan</h1>
  <p class="mt-1 text-sm text-muted">Semua data tersimpan di perangkat ini.</p>
</header>

<div class="mt-8 flex max-w-3xl flex-col gap-6">
  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Unduhan</h2>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Folder penyimpanan", "Tempat video, thumbnail, dan subtitle disimpan.")}
      <div class="flex w-full gap-2 md:w-[340px]">
        <input class="input h-10 truncate font-mono text-xs" value={s.downloadDir} readonly title={s.downloadDir} />
        {#if !isAndroid}
          <button class="btn-soft h-10 shrink-0" onclick={pickFolder} disabled={!isTauri}><FolderOpen class="size-4" /> Pilih</button>
        {/if}
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Kualitas default", "Dipakai saat menambahkan unduhan baru.")}
      <Segmented options={qualityOptions} value={s.defaultQuality} onchange={(q) => store.saveSettings({ defaultQuality: q })} size="sm" />
    </div>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Unduhan paralel", "Jumlah video yang diunduh bersamaan.")}
      <div class="flex w-56 items-center gap-4">
        <input
          type="range"
          min="1"
          max="6"
          step="1"
          value={s.maxParallel}
          onchange={(e) => store.saveSettings({ maxParallel: Number(e.currentTarget.value) })}
          class="flex-1 accent-[var(--accent)]"
          aria-label="Unduhan paralel"
        />
        <span class="grid size-9 place-items-center rounded-lg bg-sunken font-display text-sm font-bold tabular-nums">{s.maxParallel}</span>
      </div>
    </div>
  </section>


  {#if !isAndroid}
  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Wi-Fi untuk mengunduh</h2>
    <div class="px-6 py-5">
      <div class="flex items-start gap-6">
        {@render row(
          "Unduh hanya di Wi-Fi pilihan",
          "Centang Wi-Fi yang boleh dipakai mengunduh. Bila tidak ada yang dicentang, semua jaringan boleh. Di Wi-Fi lain, semua unduhan termasuk langganan dijeda sampai kamu lanjutkan manual, dan langsung lanjut saat kembali ke Wi-Fi pilihan.",
        )}
        <button class="btn-ghost h-9 shrink-0 px-3 text-xs text-muted" onclick={loadWifi} disabled={wifiLoading}>
          <RefreshCw class="size-3.5 {wifiLoading ? 'animate-spin' : ''}" /> Muat ulang
        </button>
      </div>

      {#if wifi}
        {const st = $derived(wifi.status)}
        <p class="mt-4 flex items-center gap-2 text-[13px]">
          {#if st.state === "wifi"}
            <Wifi class="size-4 {st.allowed ? 'text-emerald-500' : 'text-sky-500'}" />
            Sekarang memakai <span class="font-semibold">"{st.ssid}"</span>
            <span class="text-muted">· {!st.restricted ? "semua jaringan boleh" : st.allowed ? "unduhan berjalan" : "unduhan dijeda"}</span>
          {:else if st.state === "none"}
            <WifiOff class="size-4 text-muted" /> Tidak memakai Wi-Fi <span class="text-muted">· unduhan tidak dijeda</span>
          {:else if st.state === "permission"}
            <CircleAlert class="size-4 text-amber-500" /> Nama Wi-Fi belum bisa dibaca
          {:else}
            <CircleAlert class="size-4 text-muted" /> Nama Wi-Fi tidak terbaca <span class="text-muted">· unduhan tidak dijeda</span>
          {/if}
        </p>
        {#if st.state === "permission"}
          <div class="mt-3 rounded-xl bg-amber-500/10 p-3 text-[13px]">
            {#if wifi.platform === "mac"}
              macOS hanya memberi tahu nama Wi-Fi ke aplikasi yang diizinkan memakai Lokasi. Lokasimu tidak disimpan atau dikirim. Sampai izin diberikan, unduhan tidak dijeda.
            {:else}
              Windows hanya memberi tahu nama Wi-Fi bila akses lokasi untuk aplikasi desktop dinyalakan (Pengaturan → Privasi & keamanan → Lokasi). Sampai itu dinyalakan, unduhan tidak dijeda.
            {/if}
            <button class="btn-soft mt-3 h-8 px-3 text-xs" onclick={askPermission}>
              {wifi.platform === "mac" ? "Izinkan akses lokasi" : "Buka pengaturan lokasi"}
            </button>
          </div>
        {/if}

        {#if wifiNames.length}
          <ul class="mt-4 grid grid-cols-1 gap-2 md:grid-cols-2">
            {#each wifiNames as name (name)}
              {const on = $derived((s.wifiAllowed ?? []).includes(name))}
              <li>
                <label class="flex cursor-pointer items-center gap-3 rounded-xl border px-3 py-2.5 text-sm {on ? 'border-accent/50 bg-accent-soft' : 'border-line'}">
                  <input type="checkbox" checked={on} onchange={(e) => toggleWifi(name, e.currentTarget.checked)} class="accent-[var(--accent)]" />
                  <span class="min-w-0 flex-1 truncate" title={name}>{name}</span>
                  {#if wifi.status.ssid === name}<span class="shrink-0 rounded-md bg-fg/5 px-1.5 py-0.5 text-[10px] font-semibold text-muted">Sekarang</span>{/if}
                </label>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="mt-4 text-[13px] text-muted">Belum ada Wi-Fi tersimpan yang terbaca di komputer ini.</p>
        {/if}
      {:else if wifiLoading}
        <p class="mt-4 flex items-center gap-2 text-[13px] text-muted"><LoaderCircle class="size-4 animate-spin" /> Membaca Wi-Fi…</p>
      {/if}
    </div>
  </section>
  {/if}

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Tampilan</h2>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Tema", "Mode gelap cocok untuk menonton malam hari.")}
      <div class="flex gap-2">
        <button class={s.theme === "dark" ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => store.saveSettings({ theme: "dark" })}>
          <Moon class="size-4" /> Gelap
        </button>
        <button class={s.theme === "light" ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => store.saveSettings({ theme: "light" })}>
          <Sun class="size-4" /> Terang
        </button>
      </div>
    </div>
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Pemutar</h2>
    <div class="flex flex-col gap-4 px-4 py-5 md:px-6">
      {@render row(
        "Lompati otomatis di video YouTube",
        "Pilih bagian yang dilewati saat menonton. Matikan semuanya untuk menonton utuh.",
      )}
      <div class="flex flex-wrap gap-2">
        {#each Object.entries(segmentLabels) as [id, label] (id)}
          {const on = $derived((s.skipSegments ?? []).includes(id as SegmentCategory))}
          <button class={on ? "chip-active h-9 px-4" : "chip h-9 px-4"} aria-pressed={on} onclick={() => toggleSkip(id as SegmentCategory)}>
            {#if on}<Check class="size-3.5" />{/if}{label}
          </button>
        {/each}
      </div>
      <p class="text-xs leading-relaxed text-muted">
        Penandanya dari SponsorBlock (sponsor.ajay.app), kiriman sukarelawan, jadi tidak semua video punya. Hanya potongan sidik jari ID video yang dikirim ke
        sana, dan hasilnya disimpan supaya berlaku juga saat offline.
      </p>
    </div>
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Jaringan lokal</h2>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Berbagi di jaringan lokal", "Nonton bareng dan kirim video ke perangkat lain yang memakai TontonanKu di Wi-Fi atau jaringan yang sama.")}
      <div class="flex gap-2">
        <button class={s.lanEnabled ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => setLan(true)} disabled={!isTauri}>
          <Wifi class="size-4" /> Nyala
        </button>
        <button class={!s.lanEnabled ? "chip-active h-9 px-4" : "chip h-9 px-4"} onclick={() => setLan(false)}>
          <WifiOff class="size-4" /> Mati
        </button>
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("Nama perangkat", "Nama yang terlihat di perangkat lain.")}
      <input class="input h-10 w-full md:w-64" value={s.deviceName} maxlength="40" onchange={(e) => saveName(e.currentTarget.value)} aria-label="Nama perangkat" />
    </div>
    {#if s.lanEnabled}
      <div class="px-6 py-5">
        <p class="text-sm font-semibold">Perangkat terlihat</p>
        {#if store.peers.length}
          <div class="mt-3 flex flex-col gap-2">
            {#each store.peers as p (p.id)}
              <div class="flex items-center gap-3 rounded-xl bg-sunken px-3 py-2.5 text-sm">
                {#if p.os === "macos"}<Laptop class="size-4 text-muted" />{:else}<Monitor class="size-4 text-muted" />{/if}
                <span class="min-w-0 flex-1 truncate">{p.name}</span>
                <span class="font-mono text-xs text-muted">{p.ip}</span>
              </div>
            {/each}
          </div>
        {:else}
          <p class="mt-2 flex items-center gap-2 text-[13px] text-muted"><LoaderCircle class="size-4 animate-spin" /> Mencari perangkat lain…</p>
        {/if}
        <p class="mt-4 text-xs leading-relaxed text-muted">
          Saat pertama dinyalakan, Windows bisa menanyakan izin firewall: pilih Izinkan untuk jaringan pribadi. Di Mac, izinkan TontonanKu
          mencari perangkat di jaringan lokal bila diminta, dan bila firewall Mac menyala, izinkan koneksi masuk. Video hanya bisa diambil
          perangkat lain lewat kiriman yang kamu buat atau nonton bareng yang kamu mulai.
        </p>
      </div>
    {/if}
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Cadangan</h2>
    {#if isAndroid || store.storage?.safe === false}
      <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
        {@render row(
          "Penyimpanan aman",
          store.storage?.safe
            ? "Video ada di folder Movies/TontonanKu, jadi tidak ikut terhapus saat aplikasi dicopot."
            : `${store.storage?.atRisk ? `${store.storage.atRisk} video` : "Video"} masih di folder aplikasi dan ikut terhapus saat aplikasi dicopot.`,
        )}
        {#if store.storage?.safe}
          <span class="flex items-center gap-2 text-[13px] text-emerald-500"><CircleCheck class="size-4" /> Aman</span>
        {:else}
          <button class="btn-primary" onclick={() => store.makeStorageSafe()} disabled={store.storageBusy}>
            {#if store.storageBusy}<LoaderCircle class="size-4 animate-spin" /> Memindah…{:else}<ShieldCheck class="size-4" /> Pindahkan{/if}
          </button>
        {/if}
      </div>
    {/if}
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row(
        "Cadangkan dan pulihkan",
        "Koleksi, favorit, posisi tonton, dan langganan. Cadangan otomatis selalu ada di folder video; simpan salinannya sendiri untuk pindah perangkat. Berkas videonya tidak ikut.",
      )}
      <div class="flex w-full flex-wrap gap-2 sm:w-auto">
        <button class="btn-soft" onclick={exportBackup} disabled={backupBusy}><Save class="size-4" /> Cadangkan</button>
        <button class="btn-soft" onclick={importBackup} disabled={backupBusy}><History class="size-4" /> Pulihkan</button>
      </div>
    </div>
    {#if missing?.total}
      <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
        {@render row(
          `${missing.total} video dari cadangan belum ada di sini`,
          missing.downloadable
            ? "Begitu diunduh atau diterima lagi, favorit, posisi, dan koleksinya kembali sendiri."
            : "Video ini tidak punya alamat sumber. Kirim lagi dari perangkat lain, dan keterangannya kembali sendiri.",
        )}
        <div class="flex w-full flex-wrap gap-2 sm:w-auto">
          {#if missing.downloadable}
            <button class="btn-soft" onclick={downloadMissing} disabled={backupBusy}><Download class="size-4" /> Unduh lagi {missing.downloadable}</button>
          {/if}
          <button class="btn-ghost text-muted" onclick={forgetMissing} disabled={backupBusy}>Abaikan</button>
        </div>
      </div>
    {/if}
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Mesin pengunduh</h2>
    {#if store.tools && !store.tools.ready}
      <div class="px-6 py-5"><ToolsSetup /></div>
    {/if}
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row("yt-dlp", tools?.ytdlpVersion ? `Versi ${tools.ytdlpVersion}. Diperiksa otomatis setiap hari.` : "Belum terpasang. Unduh alat pengunduh di atas.")}
      <button class="btn-soft" onclick={updateYtdlp} disabled={updating || !tools?.ytdlpVersion}>
        {#if updating}<LoaderCircle class="size-4 animate-spin" /> Memperbarui…{:else}<RefreshCw class="size-4" /> Perbarui yt-dlp{/if}
      </button>
    </div>
    {#if updateMessage}
      <div class="flex items-start gap-2 px-6 py-4 text-[13px] {updateMessage.ok ? 'text-emerald-500' : 'text-accent'}">
        {#if updateMessage.ok}<CircleCheck class="mt-0.5 size-4 shrink-0" />{:else}<CircleAlert class="mt-0.5 size-4 shrink-0" />{/if}
        <p>{updateMessage.text}</p>
      </div>
    {/if}
    <div class="flex gap-8 px-6 py-5 text-[13px]">
      {#each [["ffmpeg", tools?.ffmpegFound], [isAndroid ? "QuickJS (runtime JS untuk YouTube)" : "Deno (runtime JS untuk YouTube)", tools?.denoFound]] as [name, ok] (name)}
        <span class="flex items-center gap-2 {ok ? 'text-fg' : 'text-muted'}">
          {#if ok}<CircleCheck class="size-4 text-emerald-500" />{:else}<CircleAlert class="size-4 text-amber-400" />{/if}
          {name} {ok ? "siap" : "tidak ditemukan"}
        </span>
      {/each}
    </div>
    {#if store.tools?.ready}
      <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
        {@render row("Unduh ulang alat", "Pakai bila yt-dlp, ffmpeg, atau Deno rusak atau terhapus.")}
        <button class="btn-soft shrink-0" onclick={() => store.installTools(true)} disabled={store.tools.installing || !isTauri}>
          {#if store.tools.installing}<LoaderCircle class="size-4 animate-spin" /> Mengunduh…{:else}<RefreshCw class="size-4" /> Unduh ulang{/if}
        </button>
      </div>
    {/if}
  </section>

  <section class="card divide-y divide-line">
    <h2 class="px-6 pb-3 pt-5 text-xs font-semibold uppercase tracking-wider text-muted">Pembaruan aplikasi</h2>
    <div class="flex flex-wrap items-center gap-x-6 gap-y-3 px-4 py-5 md:px-6">
      {@render row(
        store.update?.available ? `Versi ${store.update.latest} tersedia` : `TontonanKu ${__APP_VERSION__}`,
        store.update
          ? store.update.available
            ? `Versi kamu ${store.update.current}.${store.update.assetSize ? ` Ukuran unduhan ${formatBytes(store.update.assetSize)}.` : ""}`
            : "Kamu sudah memakai versi terbaru."
          : "Diperiksa dari halaman rilis GitHub setiap aplikasi dibuka.",
      )}
      <div class="flex shrink-0 gap-2">
        {#if store.update?.available && store.update.installable}
          <button class="btn-primary" onclick={() => store.installUpdate()} disabled={store.updateInstalling}>
            {#if store.updateInstalling}<LoaderCircle class="size-4 animate-spin" /> Memperbarui…{:else}<CircleArrowUp class="size-4" /> Perbarui sekarang{/if}
          </button>
        {:else if store.update?.available}
          <button class="btn-primary" onclick={() => api.openReleasePage().catch((e) => store.error(e))}>
            <ExternalLink class="size-4" /> Buka halaman rilis
          </button>
        {/if}
        <button class="btn-soft" onclick={() => store.checkUpdate().catch(() => {})} disabled={store.updateChecking || store.updateInstalling || !isTauri}>
          {#if store.updateChecking}<LoaderCircle class="size-4 animate-spin" /> Memeriksa…{:else}<RefreshCw class="size-4" /> Periksa{/if}
        </button>
      </div>
    </div>
    {#if store.updateInstalling && store.updateProgress}
      {const progress = $derived(store.updateProgress)}
      <div class="px-6 py-4">
        <div class="flex justify-between text-xs text-muted">
          <span>{progress.stage}</span>
          {#if progress.total}<span class="tabular-nums">{formatBytes(progress.downloaded)} / {formatBytes(progress.total)}</span>{/if}
        </div>
        <div class="mt-2 h-1.5 overflow-hidden rounded-full bg-fg/8">
          <div class="h-full rounded-full bg-accent transition-[width] duration-300" style="width: {progress.total ? Math.min(100, (progress.downloaded / progress.total) * 100) : 100}%"></div>
        </div>
        <p class="mt-2 text-xs text-muted">
          {isAndroid
            ? "Setelah terunduh, Android membuka jendela pemasang. Tekan Update di sana, lalu buka lagi TontonanKu."
            : "Aplikasi akan tertutup sebentar lalu terbuka lagi dengan versi baru. Unduhan yang sedang berjalan akan dihentikan."}
        </p>
      </div>
    {/if}
    {#if store.update?.available && store.update.notes}
      <details class="px-6 py-4 text-[13px]">
        <summary class="cursor-pointer text-muted">Catatan rilis</summary>
        <p class="mt-2 whitespace-pre-wrap select-text text-muted">{store.update.notes}</p>
      </details>
    {/if}
    {#if store.updateError}
      <div class="flex items-start gap-2 px-6 py-4 text-[13px] text-accent">
        <CircleAlert class="mt-0.5 size-4 shrink-0" />
        <p>{store.updateError}</p>
      </div>
    {/if}
  </section>

  <p class="text-center text-xs text-muted/70">TontonanKu {__APP_VERSION__} · Hanya untuk pemakaian pribadi. Hormati hak cipta pembuat konten.</p>
</div>
