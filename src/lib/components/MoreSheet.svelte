<script lang="ts">
  import { ChevronRight, CircleArrowUp, CircleCheck, HardDrive, Heart, LoaderCircle, Moon, RefreshCw, Settings, Sun } from "@lucide/svelte";
  import { fade, fly } from "svelte/transition";
  import { api, isTauri } from "../api";
  import { store } from "../store.svelte";

  // Lembar "Lainnya" di HP: semua isi menu kiri yang tidak punya tab sendiri di navbar bawah.

  const isDark = $derived((store.settings?.theme ?? "dark") === "dark");
  let upToDate = $state(false);

  const close = () => (store.moreOpen = false);

  function open(action: () => void) {
    close();
    action();
  }

  async function check() {
    upToDate = false;
    try {
      upToDate = !(await store.checkUpdate()).available;
    } catch (e) {
      store.error(e, "Gagal memeriksa pembaruan");
    }
  }

  function update() {
    if (store.update?.installable) store.installUpdate();
    else api.openReleasePage().catch((e) => store.error(e));
  }

  const updateText = $derived.by(() => {
    if (store.updateInstalling) {
      const p = store.updateProgress;
      return p?.total ? `Mengunduh ${Math.round((p.downloaded / p.total) * 100)}%` : "Memperbarui…";
    }
    if (store.update?.available) return `Versi kamu ${__APP_VERSION__}`;
    if (store.updateChecking) return "Memeriksa…";
    return upToDate ? "Sudah versi terbaru" : `Versi ${__APP_VERSION__}`;
  });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

{#snippet row(Icon: typeof Heart, label: string, active: boolean, action: () => void)}
  <button
    class="flex h-14 w-full items-center gap-4 rounded-2xl px-3 text-left text-[15px] font-medium active:bg-fg/5 {active ? 'text-accent' : 'text-fg'}"
    onclick={action}
  >
    <span class="grid size-9 shrink-0 place-items-center rounded-xl {active ? 'bg-accent-soft' : 'bg-fg/5'}"><Icon class="size-[18px]" /></span>
    <span class="flex-1">{label}</span>
    <ChevronRight class="size-4 text-muted/60" />
  </button>
{/snippet}

<div class="fixed inset-0 z-[60] flex flex-col justify-end">
  <button class="absolute inset-0 bg-black/60" transition:fade={{ duration: 180 }} onclick={close} aria-label="Tutup"></button>
  <div
    class="relative mx-auto max-h-[92%] w-full max-w-lg overflow-y-auto rounded-t-3xl border-t border-line bg-elevated px-3 pb-4 pt-3 shadow-2xl"
    transition:fly={{ y: 320, duration: 260, opacity: 1 }}
    role="dialog"
    aria-modal="true"
    aria-label="Lainnya"
  >
    <div class="mx-auto mb-2 h-1 w-10 rounded-full bg-fg/15"></div>
    {@render row(Heart, "Favorit", store.route === "gallery" && store.filter.favoritesOnly, () => open(() => store.showFavorites()))}
    {@render row(HardDrive, "Penyimpanan", store.route === "storage", () => open(() => store.go("storage")))}
    {@render row(Settings, "Pengaturan", store.route === "settings", () => open(() => store.go("settings")))}
    <div class="mx-3 my-2 h-px bg-line"></div>
    <button
      class="flex h-14 w-full items-center gap-4 rounded-2xl px-3 text-left text-[15px] font-medium active:bg-fg/5"
      onclick={() => store.saveSettings({ theme: isDark ? "light" : "dark" })}
      role="switch"
      aria-checked={isDark}
    >
      <span class="grid size-9 shrink-0 place-items-center rounded-xl bg-fg/5">
        {#if isDark}<Moon class="size-[18px]" />{:else}<Sun class="size-[18px]" />{/if}
      </span>
      <span class="flex-1">Mode gelap</span>
      <span class="relative h-6 w-10 rounded-full transition-colors {isDark ? 'bg-accent' : 'bg-fg/20'}">
        <span class="absolute left-0.5 top-0.5 size-5 rounded-full bg-white shadow transition-transform {isDark ? 'translate-x-4' : ''}"></span>
      </span>
    </button>
    <div class="flex h-14 items-center gap-4 px-3">
      <img src="/logo.svg" alt="" class="size-9 shrink-0 rounded-xl" />
      <div class="min-w-0 flex-1">
        <p class="truncate text-[15px] font-medium">{store.update?.available ? `Versi ${store.update.latest} tersedia` : "TontonanKu"}</p>
        <p class="text-xs text-muted" role="status">{updateText}</p>
      </div>
      {#if store.update?.available}
        <button class="btn-primary h-9 shrink-0" onclick={update} disabled={store.updateInstalling}>
          {#if store.updateInstalling}<LoaderCircle class="size-4 animate-spin" />{:else}<CircleArrowUp class="size-4" />{/if} Perbarui
        </button>
      {:else}
        <button class="btn-soft h-9 shrink-0" onclick={check} disabled={store.updateChecking || !isTauri}>
          {#if store.updateChecking}
            <LoaderCircle class="size-4 animate-spin" />
          {:else if upToDate}
            <CircleCheck class="size-4 text-emerald-500" />
          {:else}
            <RefreshCw class="size-4" />
          {/if} Periksa
        </button>
      {/if}
    </div>
  </div>
</div>
