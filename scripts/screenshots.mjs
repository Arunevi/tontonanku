// Mengambil screenshot UI memakai backend tiruan (tanpa Tauri).
// Pemakaian: npm run build && npx vite preview --port 4173 & npm run screenshots
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");

const base = process.env.BASE_URL ?? "http://localhost:4173";
const out = new URL("../docs/screenshots/", import.meta.url).pathname;

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });

async function shot(name, route, prep) {
  await page.goto(`${base}/?r=${name}#${route}`);
  await page.waitForTimeout(900);
  if (prep) await prep();
  await page.screenshot({ path: `${out}${name}.png` });
  console.log("✓", name);
}

await shot("galeri", "gallery");
await shot("unduh", "downloads", async () => {
  await page.fill("input[placeholder^='https']", "bukan-url");
  await page.click("button[type=submit]");
  await page.waitForTimeout(1200);
});
await shot("koleksi", "collections");
await shot("pengaturan", "settings");
await shot("galeri-terang", "settings", async () => {
  await page.getByRole("button", { name: "Terang", exact: true }).click();
  await page.getByRole("button", { name: "Galeri", exact: true }).click();
  await page.waitForTimeout(900);
});
await browser.close();
