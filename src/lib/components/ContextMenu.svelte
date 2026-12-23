<script lang="ts">
  import { Check } from "@lucide/svelte";
  import { tick } from "svelte";
  import { store, type OpenMenu } from "../store.svelte";

  // Satu menu untuk seluruh aplikasi: klik kanan dan menu titik tiga.
  // Posisinya selalu dijaga di dalam jendela: bila tidak muat di bawah, menu dibuka ke atas.

  let { menu }: { menu: OpenMenu } = $props();

  let box = $state<HTMLDivElement>();
  let pos = $state<{ left: number; top: number } | null>(null);
  const GAP = 8;

  async function place() {
    pos = null;
    await tick();
    if (!box) return;
    const w = box.offsetWidth;
    const h = box.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left: number;
    let top: number;
    if (menu.anchor) {
      const a = menu.anchor;
      // Rata kanan dengan tombol, di bawahnya; bila tidak muat di bawah, di atasnya.
      left = a.right - w;
      top = a.bottom + 4;
      if (top + h > vh - GAP && a.top - 4 - h >= GAP) top = a.top - 4 - h;
    } else {
      // Klik kanan: di kanan bawah kursor; dibalik ke kiri/atas bila tidak muat.
      left = menu.x;
      top = menu.y;
      if (left + w > vw - GAP) left = menu.x - w;
      if (top + h > vh - GAP) top = menu.y - h;
    }
    left = Math.min(Math.max(GAP, left), Math.max(GAP, vw - w - GAP));
    top = Math.min(Math.max(GAP, top), Math.max(GAP, vh - h - GAP));
    pos = { left, top };
    box.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus({ preventScroll: true });
  }

  $effect(() => {
    void menu;
    place();
  });

  function onpointerdown(e: PointerEvent) {
    if (box && !box.contains(e.target as Node)) store.closeMenu(true);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      store.closeMenu();
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      e.stopPropagation();
      const items = [...(box?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
      if (!items.length) return;
      const i = items.indexOf(document.activeElement as HTMLButtonElement);
      const next = e.key === "ArrowDown" ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
      items[next].focus();
    }
  }

  function run(action: () => void) {
    store.closeMenu();
    action();
  }

  /** Pindahkan ke <body> supaya tidak terpotong oleh induk yang overflow-hidden. */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return () => node.remove();
  }
</script>

<svelte:window
  onpointerdowncapture={onpointerdown}
  onkeydowncapture={onkeydown}
  onblur={() => store.closeMenu()}
  onresize={() => store.closeMenu()}
  onwheelcapture={(e) => box && !box.contains(e.target as Node) && store.closeMenu()}
/>

<div
  bind:this={box}
  {@attach portal}
  class="fixed z-[100] min-w-52 max-w-72 overflow-y-auto rounded-xl border border-line bg-elevated p-1 text-fg shadow-card"
  style="max-height: calc(100vh - {GAP * 2}px); {pos ? `left:${pos.left}px;top:${pos.top}px` : 'left:0;top:0;visibility:hidden'}"
  role="menu"
  tabindex="-1"
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each menu.items as item, i (i)}
    {#if item === "sep"}
      <div class="my-1 h-px bg-line" role="separator"></div>
    {:else}
      <button
        class="flex h-9 w-full items-center gap-2.5 rounded-lg px-3 text-left text-[13px] outline-none disabled:pointer-events-none disabled:opacity-45
          {item.danger ? 'text-accent hover:bg-accent-soft focus-visible:bg-accent-soft' : 'hover:bg-fg/5 focus-visible:bg-fg/5'}"
        role={item.checked != null ? "menuitemcheckbox" : "menuitem"}
        aria-checked={item.checked}
        disabled={item.disabled}
        onclick={() => run(item.action)}
      >
        {#if item.checked != null}
          <span class="grid size-4 shrink-0 place-items-center">{#if item.checked}<Check class="size-4 text-accent" />{/if}</span>
        {:else if item.icon}
          <item.icon class="size-4 shrink-0 {item.danger ? '' : 'text-muted'}" />
        {:else}
          <span class="size-4 shrink-0"></span>
        {/if}
        <span class="min-w-0 flex-1 truncate">{item.label}</span>
      </button>
    {/if}
  {/each}
</div>
