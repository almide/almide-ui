// The DOM side of the web host: input events, the invisible textarea for
// keys and IME, the ARIA overlay, cursor / title / clipboard / file pickers.
//
// A DomUi drives a *target* — anything with
//   dispatch(kind, a, b, x, y, z, w) -> number, withEvent(bytes, fn),
//   schedule(), deliver(id, status, bytes), resize(width, height, scale)
// which is the in-page Host, or (for user GUI programs) a proxy that forwards
// to a Host running in a Worker (gui.js).

export const EV = { INIT: 1, RESIZE: 2, FRAME: 3, POINTER: 4, WHEEL: 5, KEY: 6, TEXT: 7, FOCUS: 8, LIFECYCLE: 9, RESULT: 10, APPEARANCE: 11, A11Y: 12, SCRIPT: 13 };
// event 13's answers (docs/abi.md §2.3)
export const SCRIPT = { DONE: 0, FAILED: 1, NEXT: 2, FRAMES: 3, IDLE: 4, REALTIME: 5, SHOT: 6, BENCH: 7 };

export const KEYS = {
  Enter: 1, Tab: 2, Backspace: 3, Delete: 4, Escape: 5,
  ArrowLeft: 10, ArrowRight: 11, ArrowUp: 12, ArrowDown: 13, Home: 14, End: 15, PageUp: 16, PageDown: 17,
  F1: 40, F2: 41, F3: 42, F4: 43, F5: 44, F6: 45, F7: 46, F8: 47, F9: 48, F10: 49, F11: 50, F12: 51, " ": 60, ContextMenu: 61,
  BrowserBack: 62, GoBack: 62,
};

// docs/abi.md §2.2: a named key's code, or 1000 + the character a key types.
export function keyCode(key) {
  const named = KEYS[key];
  if (named != null) return named;
  const cp = key.codePointAt(0);
  return cp != null && key.length === String.fromCodePoint(cp).length ? 1000 + cp : null;
}

// A key's answer when the host cannot wait for the app's (docs/abi.md §2.2):
// the first of the app's rules (first code, last code, mods mask, mods
// value, answer) that matches it; 0 when none does or none came yet.
export function keyAnswer(rules, code, mods) {
  for (let i = 0; rules && i + 4 < rules.length; i += 5) {
    if (code >= rules[i] && code <= rules[i + 1] && (mods & rules[i + 2]) === rules[i + 3]) return rules[i + 4];
  }
  return 0;
}

// An event's answer when the host cannot wait for the app's (docs/abi.md
// §2.2): the first of the app's rules (kind, x, y, w, h, answer) for its
// kind whose rect holds its point; 0 when none does or none came yet.
export function eventAnswer(rules, kind, x, y) {
  for (let i = 0; rules && i + 5 < rules.length; i += 6) {
    if (rules[i] === kind && x >= rules[i + 1] && y >= rules[i + 2] && x < rules[i + 1] + rules[i + 3] && y < rules[i + 2] + rules[i + 4]) return rules[i + 5];
  }
  return 0;
}

// sys.key_answers' and sys.event_answers' bytes as rules: little-endian i32s.
export function answerRules(bytes) {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return Array.from({ length: bytes.byteLength >> 2 }, (_, i) => v.getInt32(4 * i, true));
}
// a11y_node flag bits the host maps (docs/abi.md §4.4)
export const A11Y = { CLICKABLE: 128, ADJUSTABLE: 256, CHECKABLE: 512, LIVE_POLITE: 1024, LIVE_ASSERTIVE: 2048, POPUP_LISTBOX: 4096, TEXT: 8192, MULTILINE: 16384 };
export const CURSORS = ["default", "text", "pointer", "grab", "ew-resize", "ns-resize"];
// The platform's name for each ABI role (docs/abi.md §4.4), as a11y.rs's
// role_of names AccessKit's: the ARIA role, and the element that carries it
// where ARIA wants a native one (a button activates on Enter / Space by
// itself). A role not in the table is a group, the ABI's fallback.
export const ROLES = { 1: "application", 2: "group", 3: "button", 4: "note", 5: "textbox", 6: "list", 7: "listitem", 8: "tab", 9: "tablist", 10: "heading", 11: "link", 12: "checkbox", 13: "img", 14: "textbox", 15: "switch", 16: "slider", 17: "dialog", 18: "radio", 19: "radiogroup", 20: "progressbar", 21: "combobox", 22: "listbox", 23: "option", 24: "menu", 25: "menuitem", 26: "status", 27: "alert", 28: "tooltip" };
export const ELEMENTS = { 3: "button" };

const enc = new TextEncoder();

export function modsOf(e) {
  return (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
}

export const appleOS = () => typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

export class DomUi {
  constructor(canvas, target) {
    this.canvas = canvas;
    this.t = target;
    this.imeActive = false;
    this.sink = null;
    this.a11yRoot = null;
    this.cleanups = [];
  }

  measure() {
    const r = this.canvas.getBoundingClientRect();
    return { width: Math.max(1, r.width), height: Math.max(1, r.height), scale: window.devicePixelRatio || 1 };
  }

  on(target, type, fn, opts) {
    target.addEventListener(type, fn, opts);
    this.cleanups.push(() => target.removeEventListener(type, fn, opts));
  }

  attach() {
    const c = this.canvas, t = this.t;
    c.style.touchAction = "none";
    const pos = (e) => { const r = c.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
    const pid = (e) => (e.pointerType === "mouse" ? 0 : e.pointerId + 1);
    this.on(c, "pointerdown", (e) => {
      c.setPointerCapture(e.pointerId);
      const [x, y] = pos(e);
      t.dispatch(EV.POINTER, 0, pid(e), x, y, e.buttons, modsOf(e));
      // always: the browser's own handling of a press would move focus to the
      // page, away from the key sink, and keys would stop reaching the app
      e.preventDefault();
      if (!this.imeActive) this.keySink().focus({ preventScroll: true });
      t.schedule();
    });
    this.on(c, "pointermove", (e) => { const [x, y] = pos(e); t.dispatch(EV.POINTER, 1, pid(e), x, y, e.buttons, modsOf(e)); t.schedule(); });
    this.on(c, "pointerup", (e) => { const [x, y] = pos(e); t.dispatch(EV.POINTER, 2, pid(e), x, y, e.buttons, modsOf(e)); t.schedule(); });
    this.on(c, "pointercancel", (e) => { const [x, y] = pos(e); t.dispatch(EV.POINTER, 3, pid(e), x, y, 0, 0); t.schedule(); });
    this.on(c, "pointerleave", (e) => { const [x, y] = pos(e); t.dispatch(EV.POINTER, 5, pid(e), x, y, 0, 0); t.schedule(); });
    this.on(c, "wheel", (e) => {
      const [x, y] = pos(e);
      const unit = e.deltaMode === 0 ? 1 : 0;
      const k = e.deltaMode === 2 ? this.measure().height : 1;
      if (t.dispatch(EV.WHEEL, modsOf(e), unit, x, y, e.deltaX * k, e.deltaY * k)) e.preventDefault();
      t.schedule();
    }, { passive: false });
    this.on(c, "contextmenu", (e) => e.preventDefault());
    const resized = () => { const m = this.measure(); t.resize(m.width, m.height, m.scale); };
    const ro = new ResizeObserver(resized);
    ro.observe(c);
    this.cleanups.push(() => ro.disconnect());
    const mq = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    this.on(mq, "change", resized);
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const calm = matchMedia("(prefers-reduced-motion: reduce)");
    const contrast = matchMedia("(prefers-contrast: more)");
    // The user's text size: the root font size against the default 16 px.
    const prefs = () => {
      const scale = Math.round((parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) / 16 * 100);
      return (calm.matches ? 1 : 0) | (contrast.matches ? 2 : 0) | (scale << 8);
    };
    // Safe-area insets (notch, home indicator) come from CSS env(): a probe
    // element padded by them reports the current values.
    const probe = document.createElement("div");
    probe.style.cssText = "position:fixed;visibility:hidden;pointer-events:none;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)";
    document.body.appendChild(probe);
    this.cleanups.push(() => probe.remove());
    const appearance = () => {
      const cs = getComputedStyle(probe);
      const px = (v) => parseFloat(v) || 0;
      t.dispatch(EV.APPEARANCE, dark.matches ? 1 : 0, prefs(), px(cs.paddingTop), px(cs.paddingRight), px(cs.paddingBottom), px(cs.paddingLeft));
      t.schedule();
    };
    this.on(window, "resize", appearance);
    this.on(dark, "change", appearance);
    this.on(calm, "change", appearance);
    this.on(contrast, "change", appearance);
    appearance();
    this.on(document, "visibilitychange", () => { t.dispatch(EV.LIFECYCLE, document.hidden ? 0 : 1); t.schedule(); });
    this.on(window, "focus", () => { t.dispatch(EV.FOCUS, 1); t.schedule(); });
    this.on(window, "blur", () => { t.dispatch(EV.FOCUS, 0); t.schedule(); });
    this.keySink();
  }

  destroy() {
    for (const f of this.cleanups.splice(0)) f();
    this.sink?.remove();
    this.a11yRoot?.remove();
    this.sink = this.a11yRoot = null;
  }

  // The invisible textarea every keystroke and IME composition goes through.
  keySink() {
    if (this.sink) return this.sink;
    const t = this.t;
    const s = document.createElement("textarea");
    s.setAttribute("autocapitalize", "off");
    s.setAttribute("autocomplete", "off");
    s.setAttribute("autocorrect", "off");
    s.setAttribute("spellcheck", "false");
    s.setAttribute("aria-hidden", "true");
    Object.assign(s.style, {
      position: "fixed", left: "0px", top: "0px", width: "1px", height: "1px", opacity: "0",
      padding: "0", border: "0", outline: "none", resize: "none", overflow: "hidden",
      fontSize: "16px", /* no zoom-on-focus on iOS */ caretColor: "transparent", whiteSpace: "pre",
    });
    document.body.appendChild(s);
    let composing = false;
    // Every key goes to the app; one it handles loses the browser's default
    // (the text it types, a browser shortcut).
    s.addEventListener("keydown", (e) => {
      if (composing || e.isComposing) return;
      const code = keyCode(e.key);
      if (code == null) return;
      if (t.dispatch(EV.KEY, e.repeat ? 2 : 0, code, modsOf(e))) e.preventDefault();
      t.schedule();
    });
    // the menu key and Shift+F10 open the app's context menu, not the browser's
    s.addEventListener("contextmenu", (e) => e.preventDefault());
    s.addEventListener("keyup", (e) => {
      const code = keyCode(e.key);
      if (code != null) { t.dispatch(EV.KEY, 1, code, modsOf(e)); t.schedule(); }
    });
    s.addEventListener("compositionstart", () => { composing = true; });
    s.addEventListener("compositionupdate", (e) => {
      const d = enc.encode(e.data || "");
      t.withEvent(d, () => t.dispatch(EV.TEXT, 1, d.length));
      t.schedule();
    });
    s.addEventListener("compositionend", (e) => {
      composing = false;
      t.withEvent(new Uint8Array(0), () => t.dispatch(EV.TEXT, 2, 0));
      if (e.data) t.withEvent(enc.encode(e.data), () => t.dispatch(EV.TEXT, 0, 0));
      s.value = "";
      t.schedule();
    });
    s.addEventListener("input", (e) => {
      if (composing || e.isComposing) return;
      if (e.inputType === "insertText" || e.inputType === "insertReplacementText") {
        const v = e.data ?? s.value;
        if (v) t.withEvent(enc.encode(v), () => t.dispatch(EV.TEXT, 0, 0));
      } else if (e.inputType === "insertLineBreak") {
        t.dispatch(EV.KEY, 0, 1, 0);
      }
      s.value = "";
      t.schedule();
    });
    s.addEventListener("paste", (e) => {
      e.preventDefault();
      const v = e.clipboardData?.getData("text/plain") || "";
      t.withEvent(enc.encode(v), () => t.dispatch(EV.TEXT, 3, 0));
      t.schedule();
    });
    s.addEventListener("copy", (e) => e.preventDefault());
    s.addEventListener("cut", (e) => e.preventDefault());
    this.sink = s;
    return s;
  }

  imeBegin(x, y, w, h) {
    this.imeActive = true;
    this.imePlace(x, y, w, h);
    this.keySink().focus({ preventScroll: true });
  }
  imePlace(x, y, w, h) {
    const r = this.canvas.getBoundingClientRect();
    Object.assign(this.keySink().style, { left: `${r.left + x}px`, top: `${r.top + y}px`, height: `${Math.max(1, h)}px` });
  }
  imeEnd() { this.imeActive = false; }

  a11y(nodes, focus) {
    this.lastNodes = nodes;
    if (!this.a11yRoot) {
      const root = document.createElement("div");
      root.setAttribute("role", "application");
      Object.assign(root.style, { position: "fixed", inset: "0", pointerEvents: "none", overflow: "hidden" });
      Object.assign(root.dataset, { almideUiA11y: "" });
      document.body.appendChild(root);
      this.a11yRoot = root;
    }
    const r = this.canvas.getBoundingClientRect();
    const frag = document.createDocumentFragment();
    for (const n of nodes || []) {
      const el = document.createElement(ELEMENTS[n.role] || "div");
      el.setAttribute("role", ROLES[n.role] || "group");
      if (n.flags & A11Y.MULTILINE) el.setAttribute("aria-multiline", "true");
      if (n.label) el.setAttribute("aria-label", n.label);
      if (n.value != null) el.setAttribute("aria-valuetext", n.value);
      if (n.flags & 4) el.setAttribute("aria-selected", "true");
      if (n.flags & A11Y.CHECKABLE) el.setAttribute("aria-checked", n.flags & 8 ? "true" : "false");
      else if (n.flags & 8) el.setAttribute("aria-checked", "true");
      if (n.flags & 16) el.setAttribute("aria-disabled", "true");
      if (n.flags & 32) {
        el.setAttribute("aria-expanded", n.flags & 64 ? "true" : "false");
        el.setAttribute("aria-haspopup", n.flags & A11Y.POPUP_LISTBOX ? "listbox" : "menu");
      }
      el.tabIndex = n.flags & 1 ? 0 : -1;
      Object.assign(el.style, { position: "absolute", left: `${r.left + n.x}px`, top: `${r.top + n.y}px`, width: `${n.w}px`, height: `${n.h}px`, opacity: "0", pointerEvents: "none" });
      el.addEventListener("click", () => { this.t.dispatch(EV.A11Y, n.id, 1); this.t.schedule(); });
      el.addEventListener("focus", () => { this.t.dispatch(EV.A11Y, n.id, 2); this.t.schedule(); });
      frag.appendChild(el);
    }
    this.a11yRoot.replaceChildren(frag);
    void focus;
  }

  // What the app's live regions read out (a11y_announce; level 1 polite,
  // 2 assertive), through regions that stay in the page: the tree's own
  // nodes are rebuilt each commit, and screen readers announce changes to a
  // region, not new regions.
  announce(level, text) {
    if (!this.live) {
      this.live = {};
      for (const [k, politeness] of [[1, "polite"], [2, "assertive"]]) {
        const el = document.createElement("div");
        el.setAttribute("aria-live", politeness);
        el.setAttribute("aria-atomic", "true");
        Object.assign(el.dataset, { almideUiLive: politeness });
        Object.assign(el.style, { position: "fixed", width: "1px", height: "1px", overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" });
        document.body.appendChild(el);
        this.live[k] = el;
      }
    }
    const el = this.live[level];
    if (el && el.textContent !== text) el.textContent = text;
  }

  cursor(k) { this.canvas.style.cursor = CURSORS[k] || "default"; }
  // The app's rules for answering keys without waiting (gui.js reads them).
  keyAnswers(rules) { this.keyRules = rules; }
  eventAnswers(rules) { this.eventRules = rules; }
  title(s) { document.title = s; }
  openUrl(s) { window.open(s, "_blank", "noopener"); }
  location(loc) { try { history.replaceState(null, "", loc.startsWith("#") || loc.startsWith("?") ? loc : "#" + loc); } catch {} }
  clipboard(s) { navigator.clipboard?.writeText(s).catch(() => {}); }

  fileSave(id, name, bytes) {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([bytes]));
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    queueMicrotask(() => this.t.deliver(id, 200, new Uint8Array(0)));
  }

  // The picked file as docs/abi.md §4.7's body; `accept` comes from the app.
  fileOpen(id, kind, accept) {
    const input = document.createElement("input");
    input.type = "file";
    if (accept) input.accept = accept;
    input.addEventListener("change", async () => {
      const f = input.files?.[0];
      if (!f) return this.t.deliver(id, 499, new Uint8Array(0));
      const data = new Uint8Array(await f.arrayBuffer());
      const name = enc.encode(f.name);
      const out = new Uint8Array(4 + name.length + data.length);
      new DataView(out.buffer).setUint32(0, name.length, true);
      out.set(name, 4);
      out.set(data, 4 + name.length);
      this.t.deliver(id, 200, out);
    });
    input.click();
  }
}

// Headless runs: nothing to show, nothing to listen to.
export class NullUi {
  measure() { return null; }
  attach() {}
  destroy() {}
  imeBegin() {}
  imePlace() {}
  imeEnd() {}
  a11y() {}
  announce() {}
  cursor() {}
  keyAnswers() {}
  eventAnswers() {}
  title() {}
  openUrl() {}
  location() {}
  clipboard() {}
  // Headless pages still download (tests capture it); workers cannot.
  fileSave(id, name, bytes) {
    if (typeof document !== "undefined") return DomUi.prototype.fileSave.call(this, id, name, bytes);
    this.t?.deliver(id, 200, new Uint8Array(0));
  }
  fileOpen(id) { this.t?.deliver(id, 499, new Uint8Array(0)); }
}
