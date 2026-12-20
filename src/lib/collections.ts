// Bantuan untuk koleksi bertingkat (koleksi di dalam koleksi).
import type { Collection } from "./types";

export interface TreeRow {
  collection: Collection;
  depth: number;
  hasChildren: boolean;
}

const byName = (a: Collection, b: Collection) => a.name.localeCompare(b.name, "id", { sensitivity: "base" });

export function childrenOf(all: Collection[], parentId: number | null): Collection[] {
  return all.filter((c) => (c.parentId ?? null) === parentId).sort(byName);
}

/** Urutan pohon (induk lalu anak-anaknya), dengan kedalaman tiap baris. */
export function flattenTree(all: Collection[], expanded?: Set<number>): TreeRow[] {
  const known = new Set(all.map((c) => c.id));
  const rows: TreeRow[] = [];
  const walk = (parentId: number | null, depth: number) => {
    // Koleksi yang induknya tidak dikenal diperlakukan sebagai koleksi teratas.
    const kids =
      parentId === null
        ? all.filter((c) => c.parentId == null || !known.has(c.parentId)).sort(byName)
        : childrenOf(all, parentId);
    for (const c of kids) {
      const hasChildren = all.some((x) => x.parentId === c.id);
      rows.push({ collection: c, depth, hasChildren });
      if (hasChildren && (!expanded || expanded.has(c.id))) walk(c.id, depth + 1);
    }
  };
  walk(null, 0);
  return rows;
}

/** Jalur dari koleksi teratas sampai koleksi ini. */
export function pathOf(all: Collection[], id: number | null): Collection[] {
  const path: Collection[] = [];
  const seen = new Set<number>();
  let cur = all.find((c) => c.id === id);
  while (cur && !seen.has(cur.id)) {
    seen.add(cur.id);
    path.unshift(cur);
    cur = cur.parentId != null ? all.find((c) => c.id === cur!.parentId) : undefined;
  }
  return path;
}

/** ID koleksi beserta semua keturunannya. */
export function descendantIds(all: Collection[], id: number): Set<number> {
  const out = new Set([id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const c of all) {
      if (c.parentId != null && out.has(c.parentId) && !out.has(c.id)) {
        out.add(c.id);
        grew = true;
      }
    }
  }
  return out;
}
