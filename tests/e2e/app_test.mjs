// `almdui test web`: an app's tests (tests/*.test) against its web build
// in headless Chrome. The test runs in the app (almide_ui/src/script.almd,
// the same interpreter `almdui test native` uses); this does what it asks
// for: let time pass, take screenshots.
//   node tests/e2e/app_test.mjs <web dir> <file.test>… [--shots DIR] [--size WxH]
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { launch } from "../lib/cdp.mjs";
import { serve } from "../lib/serve.mjs";

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const shots = resolve(opt("--shots", "build/test"));
const [width, height] = opt("--size", "420x860").split("x").map(Number);
const positional = args.filter((a, i) => !a.startsWith("--") && !["--shots", "--size"].includes(args[i - 1]));
const [dir, ...files] = positional;
if (!dir || files.length === 0) { console.error("usage: app_test.mjs <web dir> <file.test>… [--shots DIR] [--size WxH]"); process.exit(2); }
mkdirSync(shots, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const server = await serve(resolve(dir));
let failed = 0;

for (const file of files) {
  const page = await launch({ width, height });
  const ev = (e) => page.eval(e);
  const nodes = () => ev(`[...document.querySelectorAll("[data-almide-ui-a11y] [aria-label]")].length`).catch(() => 0);
  const until = async (fn, ms = 5000) => { const t0 = Date.now(); for (;;) { if (await fn()) return true; if (Date.now() - t0 > ms) return false; await sleep(50); } };
  const shot = async (name) => writeFileSync(join(shots, name), await page.screenshot());
  let steps = 0, ok = true;
  try {
    await page.goto(`${server.url}/index.html`);
    if (!(await until(async () => (await nodes()) > 0, 30000))) throw new Error("the app did not start");
    await ev(`almide_ui.loadScript(${JSON.stringify(readFileSync(file, "utf8"))})`);
    for (;;) {
      const { action, param, note } = await ev("almide_ui.step()");
      if (action === 0) { steps = param; break; }                        // done
      if (action === 1) { console.log(`FAIL ${file}:${note}`); ok = false; break; }
      if (action === 3 || action === 5) await sleep(param);              // frames, real time
      else if (action === 4) await sleep(100);                           // requests in flight
      else if (action === 6) { await sleep(100); await shot(note); }     // a screenshot
      else await sleep(30);                                              // settle
    }
    if (ok && await ev(`getComputedStyle(document.getElementById("crashed")).display !== "none"`)) { console.log(`FAIL ${file}: the app crashed`); ok = false; }
  } catch (e) {
    console.log(`FAIL ${file}: ${e.message}`);
    ok = false;
  } finally {
    await shot(basename(file, ".test") + (ok ? ".png" : "-fail.png")).catch(() => {});
    await page.close();
  }
  if (ok) console.log(`ok   ${file}: ${steps} steps`); else failed++;
}
server.server.close();
process.exit(failed ? 1 : 0);
