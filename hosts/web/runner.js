// The `runner` namespace for the web host: the playground's compiler
// service (apps/playground/docs/runner.md) backed by runner-worker.js.
//
//   start({ ..., extensions: [runnerExtension({ compiler: "compiler/almide_compiler_service.js" })] })
//
// Results reach the guest as event 10 (RESULT) with the statuses of
// docs/abi.md §4.8. The limits come with each run (runner_run's timeout_ms,
// hang_ms) and every report is a code: the playground words them.

import { GuiSession } from "./gui.js";

const enc = new TextEncoder();

export function runnerExtension({ compiler = "./compiler/almide_compiler_service.js", workerUrl } = {}) {
  return (host) => {
    const url = workerUrl || new URL("./runner-worker.js", import.meta.url);
    const workerSrc = new URL(url);
    workerSrc.searchParams.set("compiler", new URL(compiler, import.meta.url).href);
    let worker = null;
    let version = "";
    const pending = new Map(); // id -> {timer}
    const guis = new Map();    // id -> GuiSession
    let guiRect = [0, 0, 0, 0];
    const deliver = (id, status, body) => host.deliver(id, status, typeof body === "string" ? enc.encode(body) : body);

    // Whether the worker has loaded the compiler. Its answer to the version
    // request (id 0) comes once loading is over (or failed). Until then no
    // request's clock runs: on a slow connection the download alone can
    // outlast the run timeout, and a timeout restarts the worker, which starts
    // the download again.
    let loaded = false;

    function spawn() {
      loaded = false;
      worker = new Worker(workerSrc, { type: "module" });
      worker.onmessage = (e) => {
        const m = e.data;
        if (m.id === 0) {
          version = m.version || "";
          loaded = true;
          for (const id of pending.keys()) arm(id);
          return;
        }
        if (!pending.has(m.id)) return;
        if (m.event === "stdout") return deliver(m.id, 100, m.line);
        if (m.event === "stderr") return deliver(m.id, 101, m.line);
        if (m.event === "compiled") { arm(m.id); return deliver(m.id, 102, String(Math.round(m.ms))); }
        if (m.event === "gui") return startGui(m.id, m.wasm, m.compileMs);
        if (!m.done) return;
        clearTimeout(pending.get(m.id).timer);
        pending.delete(m.id);
        if (!m.ok) return deliver(m.id, 500, JSON.stringify({ phase: m.phase, error: m.error }));
        if (m.diagnostics != null) return deliver(m.id, 200, m.diagnostics);
        if (m.code != null) return deliver(m.id, 200, m.code);
        if (m.ast != null) return deliver(m.id, 200, m.ast);
        deliver(m.id, 200, JSON.stringify({ exitCode: m.exitCode, compileMs: m.compileMs, runMs: m.runMs }));
      };
      worker.onerror = (e) => {
        for (const [id, p] of pending) { clearTimeout(p.timer); deliver(id, 500, JSON.stringify({ phase: "worker", error: e.message || "" })); }
        pending.clear();
      };
      worker.postMessage({ id: 0, op: "version" });
    }
    spawn();

    function startGui(id, wasm, compileMs) {
      const { hangMs } = pending.get(id);
      clearTimeout(pending.get(id).timer);
      pending.delete(id);
      const fonts = {};
      for (const [name, bytes] of host.assets) if (name.startsWith("fonts/")) fonts[name] = bytes;
      const t0 = performance.now();
      const done = (status, body) => { if (guis.delete(id)) deliver(id, status, body); };
      const g = new GuiSession({
        wasm, assets: fonts, hangMs,
        onStdout: (line, err) => deliver(id, err ? 101 : 100, line),
        onExit: (code) => done(200, JSON.stringify({ exitCode: code, compileMs, runMs: performance.now() - t0 })),
        onError: (failure) => done(500, JSON.stringify(failure)),
        onHang: (s) => deliver(id, 104, String(s)),
      });
      guis.set(id, g);
      deliver(id, 103, "");
      place();
    }

    function place() {
      const r = host.ui.canvas?.getBoundingClientRect?.() || { left: 0, top: 0 };
      const [x, y, w, h] = guiRect;
      for (const g of guis.values()) g.place(r.left + x, r.top + y, w, h);
    }

    // Kill the worker (and every in-flight request with it) and start a fresh one.
    function restart(phase) {
      worker.terminate();
      for (const [id, p] of pending) { clearTimeout(p.timer); deliver(id, 500, JSON.stringify({ phase, error: "" })); }
      pending.clear();
      spawn();
    }

    // (Re)start request `id`'s clock: no answer within its timeout ends it.
    // The clock starts once the compiler has loaded (see `loaded`).
    function arm(id) {
      const p = pending.get(id);
      if (!p?.timeoutMs || !loaded) return;
      clearTimeout(p.timer);
      p.timer = setTimeout(() => { if (pending.has(id)) restart("timeout"); }, p.timeoutMs);
    }

    function request(msg, timeoutMs = 0, hangMs = 0) {
      const id = host.nextRequest++;
      pending.set(id, { timer: null, timeoutMs, hangMs });
      arm(id);
      worker.postMessage({ ...msg, id });
      return BigInt(id);
    }

    const files = (p, n) => JSON.parse(host.str(p, n));
    host.guiSessions = guis;   // tests read the running program's a11y tree
    return {
      runner: {
        runner_version_len: () => BigInt(enc.encode(version).length),
        runner_version_read: (p, n) => host.fill(enc.encode(version), p, n),
        runner_check: (fp, fn, ep, en) => request({ op: "check", files: files(fp, fn), entry: host.str(ep, en) }),
        runner_run: (fp, fn, ep, en, dp, dn, sp, sn, timeout, hang) => request({ op: "run", files: files(fp, fn), entry: host.str(ep, en), data: files(dp, dn), stdin: host.bytes(sp, sn) }, Number(timeout), Number(hang)),
        runner_rust: (fp, fn, ep, en) => request({ op: "rust", files: files(fp, fn), entry: host.str(ep, en) }),
        runner_ast: (sp, sn) => request({ op: "ast", source: host.str(sp, sn) }),
        runner_stop: (id) => {
          const g = guis.get(Number(id));
          if (g) { g.stop(); guis.delete(Number(id)); deliver(Number(id), 500, JSON.stringify({ phase: "stopped", error: "" })); }
          else if (pending.has(Number(id))) restart("stopped");
        },
        // The program draws into its own overlay canvas and gets DOM input
        // directly, so there is no texture to return and nothing to forward.
        runner_gui_place: (x, y, w, h) => { guiRect = [x, y, w, h]; place(); return 0n; },
        runner_gui_event: () => 0n,
        runner_gui_text: () => 0n,
        runner_gui_ime: () => -1,
      },
    };
  };
}
