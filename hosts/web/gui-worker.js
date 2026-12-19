// A user GUI program (a Almide UI app the playground compiled) running in its
// own Worker: own GPUDevice, an OffscreenCanvas, and an in-memory storage
// sandbox. DOM work (events, IME, ARIA, cursor…) stays on the page: requests
// go out as { t: "ui", op, args } and input comes back as { t: "ev", … }.
// See gui.js for the page side and docs/abi.md §5.
import { Host, HostFailure, gpuDevice } from "./host.js";

const post = (m, transfer) => self.postMessage(m, transfer || []);
let host = null;

// How the run failed, as docs/abi.md §4.8's { phase, error }: a code and raw
// data, which the playground words. A trap's error is the engine's message.
function failure(err) {
  if (err instanceof HostFailure) {
    const phase = { no_webgpu: "no_gpu", no_adapter: "no_gpu" }[err.code];
    return phase ? { phase, error: err.code } : { phase: err.code, error: err.detail };
  }
  return { phase: "runtime", error: String(err && (err.stack || err.message) || err) };
}
const fail = (err) => {
  const f = failure(err);
  // a non-zero exit is the program's answer, not a failure
  if (f.phase === "exit") post({ t: "exit", code: Number(f.error) });
  else post({ t: "error", failure: f });
};

// The DomUi surface, forwarded to the page.
class RemoteUi {
  constructor(size, apple) { this.size = size; this.apple = apple; }
  measure() { return this.size; }
  attach() {}
  destroy() {}
  imeBegin(...a) { post({ t: "ui", op: "imeBegin", args: a }); }
  imePlace(...a) { post({ t: "ui", op: "imePlace", args: a }); }
  imeEnd() { post({ t: "ui", op: "imeEnd", args: [] }); }
  a11y(nodes, focus) { post({ t: "ui", op: "a11y", args: [nodes, focus] }); }
  announce(level, text) { post({ t: "ui", op: "announce", args: [level, text] }); }
  cursor(k) { post({ t: "ui", op: "cursor", args: [k] }); }
  keyAnswers(rules) { post({ t: "ui", op: "keyAnswers", args: [rules] }); }
  eventAnswers(rules) { post({ t: "ui", op: "eventAnswers", args: [rules] }); }
  title() {}
  location() {}
  openUrl(s) { post({ t: "ui", op: "openUrl", args: [s] }); }
  clipboard(s) { post({ t: "ui", op: "clipboard", args: [s] }); }
  fileSave(id, name, bytes) { post({ t: "ui", op: "fileSave", args: [id, name, bytes] }); }
  fileOpen(id, kind, accept) { post({ t: "ui", op: "fileOpen", args: [id, kind, accept] }); }
}

// Resource limits for untrusted programs.
const MAX_HANDLES = 20000;
const MAX_TEXTURE = 8192;

self.onmessage = async (e) => {
  const m = e.data;
  try {
    if (m.t === "start") {
      const device = await gpuDevice();
      device.lost.then((info) => fail(new HostFailure("gpu_lost", info.message || "")));
      const ui = new RemoteUi({ width: m.width, height: m.height, scale: m.scale }, m.apple);
      host = new Host({
        device, canvas: m.canvas, headless: null, appId: "user", ui,
        onError: fail,
        stdout: (fd, text) => { for (const line of text.split("\n")) post({ t: fd === 2 ? "stderr" : "stdout", line }); },
      });
      const put = host.put.bind(host);
      host.put = (obj) => {
        if (host.handles.length - host.free.length > MAX_HANDLES) throw new HostFailure("limit", `gpu_objects:${MAX_HANDLES}`);
        if (obj && obj.kind === "texture" && (obj.texture?.width > MAX_TEXTURE || obj.texture?.height > MAX_TEXTURE)) throw new HostFailure("limit", `texture_px:${MAX_TEXTURE}`);
        return put(obj);
      };
      for (const [name, bytes] of Object.entries(m.assets || {})) host.assets.set(name, bytes);
      await host.instantiate(m.wasm);
      const exitWatch = setInterval(() => { if (host.dead) { clearInterval(exitWatch); post({ t: "exit", code: 0 }); } }, 100);
      host.boot();
      post({ t: "started" });
    } else if (m.t === "ev") {
      if (!host) return;
      const run = () => host.dispatch(...m.args);
      if (m.data) host.withEvent(m.data, run); else run();
      host.schedule();
    } else if (m.t === "resize") {
      host?.resize(m.width, m.height, m.scale);
    } else if (m.t === "deliver") {
      host?.deliver(m.id, m.status, m.body);
    } else if (m.t === "ping") {
      post({ t: "pong", n: m.n });
    }
  } catch (err) {
    fail(err);
  }
};
