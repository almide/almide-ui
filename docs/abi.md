# almdui host ABI (v1)

One contract between an Almide program built on almide_ui/snaidhm (the **guest**)
and whatever runs it (the **host**). Three hosts implement it:

| Host | Guest form | Where |
|---|---|---|
| JS | wasm module, imports wired by `hosts/web/host.js` | browsers (playground itself, and user GUI programs in a Worker) |
| Rust, direct | native code; `@extern(rust, "crate::<ns>", …)` resolve to `almide_ui/native/*.rs`, `snaidhm/native/*.rs` | desktop / mobile builds of an app |
| Rust, wasm shim | wasm module run by the embedded runtime; imports forward to the same Rust implementation | user GUI programs inside the native playground |

Every binding is declared once in Almide with both spellings:

```almide
@extern(wasm, "gpu", "create_buffer")
@extern(rust, "crate::gpu", "create_buffer")
fn create_buffer(size: Int, usage: Int) -> Int = _
```

## 1. Value conventions

* **Only `Int` (i64) and `Float` (f64) cross the boundary.** No String, Bytes,
  List or record ever appears in an extern signature. This keeps the three
  hosts identical and independent of the compiler's heap layout.
* **Handles** are `Int`. `0` is the null handle and is never a live object.
  A handle is valid only inside the context that created it (§3).
* **Byte ranges** are `(ptr: Int, len: Int)` on the wire. The Almide binding
  takes one `ffi.Region` per pair (`ffi.region(b)`, ADR-0031), which crosses
  a wasm import as exactly that pair, the length the runtime holds; natively
  the package's generated `<pkg>_abi.rs` adapter hands the same pair to the
  host module. On wasm `ptr` is an offset into the guest's linear memory;
  natively it is a real address. The host reads exactly `len` bytes and never retains `ptr`
  past the call.
* **Strings** are UTF-8 byte ranges (`bytes.from_string(s)`).
* **Host → guest data uses pull, never host allocation.** The host exposes
  `<x>_len() -> Int`; the guest allocates `bytes.new(n)` and calls
  `<x>_read(ptr, n)`, which fills the buffer and returns the byte count.
  (The guest is the only allocator of its own heap.)
* **Booleans** are `Int` 0/1. **Enums** are small `Int`s listed below.
* **Coordinates** given to the guest are logical pixels (CSS px / points) as
  `Float`; `scale` converts to physical pixels. GPU calls take physical pixels.

## 2. Guest entry point

The guest's root module exports exactly one dispatcher; the boilerplate is a
single line every app carries (wasm exports only root-module functions):

```almide
@export(wasm, "almide_ui_event")
effect fn almide_ui_event(kind: Int, a: Int, b: Int, x: Float, y: Float, z: Float, w: Float) -> Int =
  almide_ui.dispatch(kind, a, b, x, y, z, w)!
```

Natively the host calls `almide_ui.dispatch` directly (the generated Rust name,
aliased once in `almide_ui/native/host.rs`), so the line is wasm-only in effect.

Startup: the host runs the program's `main` (wasm `_start`). `main` calls
`almide_ui.run(app)`, which stores the app record and calls `sys.run()`. A host
that owns the event loop (native) never returns from `sys.run()`; the JS host
returns immediately and drives the loop from `requestAnimationFrame` and DOM
events, calling `almide_ui_event`.

| kind | event | a | b | x | y | z | w | result |
|---|---|---|---|---|---|---|---|---|
| 1 | init | – | – | width | height | scale | – | 0 |
| 2 | resize | – | – | width | height | scale | – | 0 |
| 3 | frame | – | – | time ms | – | – | – | 1 = wants another frame |
| 4 | pointer | phase (§2.1) | pointer id | x | y | buttons | mods | 1 = handled |
| 5 | wheel | mods | 0 line / 1 pixel | x | y | dx | dy | 1 = handled |
| 6 | key | 0 down / 1 up / 2 repeat | key code (§2.2) | mods | – | – | – | 1 = handled: the key types nothing (§2.2) |
| 7 | text | 0 commit / 1 preedit / 2 preedit end / 3 paste | preedit cursor (bytes) | – | – | – | – | 1 = handled |
| 8 | focus | 0 lost / 1 gained | – | – | – | – | – | 0 |
| 9 | lifecycle | 0 paused / 1 resumed / 2 low memory / 3 will terminate | – | – | – | – | – | 0 |
| 10 | async result | request id (§4.6, §4.7) | status | – | – | – | – | 0 |
| 11 | appearance | 0 light / 1 dark, + 2 × the on-screen keyboard's height (logical px, included in safe bottom) | preferences: 1 reduce motion, 2 more contrast, + 256 × text scale in % (0: 100) or, from iOS, 256 × (1000 + the Dynamic Type category: 0 XS … 6 XXXL, 7 AccessibilityM … 11 AccessibilityXXXL) | safe top | safe right | safe bottom | safe left | 0 |
| 12 | a11y action | node id | action (§4.4) | – | – | – | – | 1 = handled |
| 13 | script (test hosts, §2.3) | 0 load a test / 1 load a script / 2 step | – | – | – | – | – | 2: the next action |

Text-bearing events (7, 10, and file results) carry their payload in the
**event data buffer**: `sys.event_len()` / `sys.event_read(ptr, len)`, valid
until the dispatcher returns.

### 2.1 Pointer phases
`0 down, 1 move, 2 up, 3 cancel, 4 enter, 5 leave`. `buttons` is a bit set
(`1 primary, 2 secondary, 4 middle`). Touch uses the same events with
`pointer id >= 1` per finger; mouse is id `0`.

### 2.2 Keys and modifiers
`mods` bits: `1 shift, 2 ctrl, 4 alt, 8 meta(cmd/win)`.

Hosts report every key as it is and decide nothing about what it means.
Shortcuts (`ctrl` on Linux/Windows, `meta` on Apple), the back button as
Escape and whether a held modifier stops a key from typing are Almide UI's
(`almide_ui/src/keys.almd`). Codes on the wire:

```
1 Enter  2 Tab  3 Backspace  4 Delete  5 Escape
10 Left  11 Right  12 Up  13 Down  14 Home  15 End  16 PageUp  17 PageDown
40..51 F1..F12   60 Space   61 Menu (the context-menu key)   62 Back (the system back button or gesture)
1000 + c   a key that types the one character c (Unicode scalar), as the
           keyboard layout gives it with the modifiers held (Shift+a is 1065)
```

A key's text follows it as event 7 (commit), unless the key event answered
1: then the host drops it — the web host calls `preventDefault()` on the
`keydown`, a native host does not send the text. Control characters are
never sent as text.

A host that cannot wait for the answer (the web page forwarding to a user
GUI program's Worker, §5) answers by rules the guest gives with
`sys.key_answers(ptr, len)` (§4.1): little-endian i32s, five per rule —
`first code, last code, mods mask, mods value, answer`. A key takes the
answer of the first rule with `first <= code <= last` and
`mods & mask == value`; with no such rule, or before any rules came, 0.
Almide UI gives them before `sys.run()` and again whenever they change (the
last ones hold); today they are `60 60 10 0 0`, `1000 2147483647 10 0 0`,
`0 2147483647 0 0 1` (`keys.async_rules()`): Space and characters without
ctrl or meta answer 0, every other key 1. A host that waits for the answer
ignores them.

Other events are answered the same way, by where they happen: rules the
guest gives with `sys.event_answers(ptr, len)` (§4.1), little-endian i32s,
six per rule — `kind, x, y, w, h, answer` (logical px). An event takes the
answer of the first rule of its kind with `x <= event x < x + w` and
`y <= event y < y + h`; with no such rule, or before any rules came, 0.
Almide UI sends them after a frame's layout whenever they change
(`events.wheel_rules`): today one `5 x y w h 1` per view that scrolls, its
visible rect rounded out, so a wheel over it loses the page's default and
any other wheel scrolls the page.

Paste is not a key: Almide UI calls `clipboard_paste()` (§4.5) for the
paste shortcut, and a browser delivers its own paste event as event 7 with
`a = 3`.

Codes views and apps see (`on_key`) are the same, with these from Almide
UI: `62` becomes `5` (Escape), and a letter typed with the shortcut modifier
becomes `20 A (select all), 21 C, 22 V, 23 X, 24 Z, 25 Y, 26 S, 27 F, 28 O,
29 N, 30 W`. Hosts never send 20–30.

### 2.3 Tests and scripts
App tests (`tests/*.test`, `almdui test`) and headless scripts
(`ALMIDE_UI_SCRIPT`, the pixel and E2E tests) run inside the app:
`almide_ui/src/script.almd` is the only interpreter of both languages, and
it finds views by the labels it gives the accessibility tree. A test host
loads the text (event 13, `a = 0` a test, one step per line; `a = 1` a
script, commands separated by `;`; the text in the event data buffer),
then asks for steps (`a = 2`). Each answer is an action plus 16 × its
parameter; the text that goes with it comes first through
`sys.script_note(ptr, len)`:

```
0 done (parameter: the steps run)      1 failed (note: "<line>: <step>\n     <why>…")
2 settle: render until idle            3 let <parameter> ms pass, a frame every 16 ms
4 wait at most <parameter> s for the requests in flight
5 render frames for <parameter> ms of the real clock (a long press)
6 a screenshot named by the note        7 time frames (note: "count dy")
```

The host then asks for the next step. It decides nothing about a step's
meaning; it only keeps time, waits for its own requests and writes images.

## 3. Contexts

A **context** is one guest instance plus every handle it owns. The playground
and each user GUI program run in separate contexts; destroying a context
releases all of its GPU objects, timers and pending requests at once (this is
how Stop works). On wasm the context is the instance. Natively the host sets
the current context (thread-local) before calling `almide_ui.dispatch`, and the
`@extern(rust)` functions act on it.

## 4. Imports

### 4.1 `sys`
| fn | signature | notes |
|---|---|---|
| `run` | `() -> Unit` | enter the host loop (§2) |
| `request_frame` | `() -> Unit` | schedule a frame event |
| `now_ms` | `() -> Float` | monotonic |
| `log` | `(ptr, len) -> Unit` | debug output |
| `event_len` / `event_read` | `() -> Int` / `(ptr, len) -> Int` | event data buffer |
| `platform` | `() -> Int` | `1 web, 2 macos, 3 windows, 4 linux, 5 ios, 6 android`; `17` = web on an Apple OS (Cmd is the shortcut key) |
| `set_cursor` | `(kind) -> Unit` | `0 default, 1 text, 2 pointer, 3 grab, 4 resize-ew, 5 resize-ns` |
| `set_title` | `(ptr, len) -> Unit` | |
| `open_url` | `(ptr, len) -> Unit` | external browser |
| `asset_len` | `(name_ptr, name_len) -> Int` | bundled read-only files; `-1` if absent |
| `asset_read` | `(name_ptr, name_len, dst_ptr, dst_len) -> Int` | |
| `exit` | `(code) -> Unit` | |
| `key_answers` | `(ptr, len) -> Unit` | rules for answering keys without waiting (§2.2) |
| `event_answers` | `(ptr, len) -> Unit` | rules for answering other events without waiting (§2.2) |
| `host_texts` | `(ptr, len) -> Unit` | the words a page shows when the app cannot (below) |

`host_texts` gives the words a host shows where the app cannot draw them:
before it runs, or after it stopped. For each text, its code and its length
in bytes (little-endian u32s), then its UTF-8. Codes: `1` the browser has no
WebGPU, `2` it has no graphics adapter WebGPU can use, `3` the app stopped
unexpectedly, `4` the label of the reload action offered with `3`. Almide UI
gives them before `sys.run()` (`page_texts.defaults()`, which an app changes
with `almide_ui.page_texts`). The web host keeps them (`host.texts`); when
the browser cannot run the app it runs only the app's `main()`, without a
GPU, to get them, and the page shows one by its code. When no text came (the
app failed before giving them), the page shows the failure's code (for
example `no_webgpu`), never words of its own. A native host keeps nothing:
its window is the app.

### 4.2 `gpu` — WebGPU subset
One implicit command encoder per frame. All sizes are physical pixels/bytes.

| fn | signature |
|---|---|
| `surface_format` | `() -> Int` (format enum) |
| `create_shader` | `(src_ptr, src_len) -> Int` (WGSL) |
| `create_render_pipeline` | `(shader, vs_ptr, vs_len, fs_ptr, fs_len, format, blend) -> Int` |
| `create_buffer` | `(size, usage) -> Int` |
| `write_buffer` | `(buffer, offset, ptr, len) -> Unit` |
| `create_texture` | `(width, height, format, usage) -> Int` |
| `write_texture` | `(texture, x, y, width, height, ptr, len, bytes_per_row) -> Unit` |
| `create_sampler` | `(filter) -> Int` (`0 nearest, 1 linear`) |
| `bind_begin` | `() -> Unit` |
| `bind_buffer` / `bind_texture` / `bind_sampler` | `(binding, handle) -> Unit` |
| `bind_create` | `(pipeline, group) -> Int` |
| `frame_begin` | `() -> Int` (render target for this frame, `0` = skip frame) |
| `target_width` / `target_height` | `(target) -> Int` |
| `pass_begin` | `(target, load, r, g, b, a) -> Int` (`load`: 0 clear, 1 keep) |
| `pass_pipeline` | `(pass, pipeline) -> Unit` |
| `pass_bind` | `(pass, index, group) -> Unit` |
| `pass_scissor` | `(pass, x, y, width, height) -> Unit` |
| `pass_draw` | `(pass, vertices, instances, first_vertex, first_instance) -> Unit` |
| `pass_end` | `(pass) -> Unit` |
| `frame_submit` | `() -> Unit` (submit + present) |
| `release` | `(handle) -> Unit` |
| `external_texture` | `(context_id) -> Int` (texture of another context's offscreen target; §5) |

Enums: format `1 bgra8unorm, 2 rgba8unorm, 3 r8unorm`; usage bits as WebGPU
(`buffer: COPY_DST 8, UNIFORM 64, STORAGE 128`; `texture: COPY_SRC 1,
COPY_DST 2, TEXTURE_BINDING 4, RENDER_ATTACHMENT 16`); blend `0 none,
1 premultiplied alpha`. Pipelines use `layout: auto`, triangle-list, no vertex
buffers (vertex shaders pull from storage buffers by `instance_index`).

### 4.3 `text_input` — IME and soft keyboard
| fn | signature | notes |
|---|---|---|
| `ime_begin` | `(x, y, w, h) -> Unit` | caret rect, logical px; shows the soft keyboard on mobile |
| `ime_update` | `(x, y, w, h) -> Unit` | caret moved |
| `ime_end` | `() -> Unit` | hide |
Committed and composing text arrives as event 7.

### 4.4 `a11y`
Retained tree, rebuilt by Almide UI after layout:
`a11y_begin()`, `a11y_node(id, parent, role, x, y, w, h, flags, label_ptr, label_len)`,
`a11y_value(id, ptr, len)`, `a11y_announce(level, ptr, len)`,
`a11y_commit(focus_id)`.
`a11y_active() -> Int` is 1 while something consumes the tree (the web ARIA
overlay always; native once an assistive technology connects); Almide UI skips
building the tree while it is 0.
Roles `1 window, 2 group, 3 button, 4 text, 5 text field, 6 list, 7 list item, 8 tab, 9 tab list, 10 heading, 11 link, 12 checkbox, 13 image, 14 code editor, 15 switch, 16 slider, 17 dialog, 18 radio button, 19 radio group, 20 progress bar, 21 combo box, 22 list box, 23 option, 24 menu, 25 menu item, 26 status (a polite live region), 27 alert (an assertive one), 28 tooltip`.
Flags `1 focusable, 2 focused, 4 selected, 8 checked, 16 disabled, 32 opens a popup, 64 popup open`,
and what the node means, decided by Almide UI (`almide_ui/src/a11y_meaning.almd`):
`128 offers the click action, 256 offers increment / decrement, 512 has a
checked state (8 tells which; without 512 an unset 8 says nothing),
1024 a polite live region, 2048 an assertive one, 4096 its popup (32) is a
list box (else a menu), 8192 text: the label is the node's content, not a
name for it` (AccessKit reads it as the value), `16384 its text takes more
than one line` (ARIA `aria-multiline`; AccessKit has no attribute for it and
says it with the role). Hosts map each bit to the
platform's attribute and decide nothing from the role; the role only picks
the platform's role, from a table by role: AccessKit's role
(`almide_ui/native/a11y.rs`, `role_of`), ARIA's role and, where ARIA wants a
native element, the element (`hosts/web/dom.js`, `ROLES` and `ELEMENTS`: a
button is a `<button>`, everything else a `<div>`). A role a host's table
does not have is a group (ARIA `group`, AccessKit `GenericContainer`).
`a11y_announce(level, ptr, len)` (before each commit; level `1` polite,
`2` assertive) is the whole text a live region of that level reads out
now. A host that keeps page-level live regions (the web) shows it there; a
native host's AccessKit reads the live nodes instead and ignores it.
Actions (event 12) `1 click, 2 focus, 3 increment, 4 decrement, 5 scroll into view`.

### 4.5 `clipboard`
`clipboard_write(ptr, len)`. `clipboard_paste() -> Int`: after the current
event returns, the host reads the clipboard and delivers its text as event 7
with `a = 3` (nothing when it holds no text); it returns 1. A host that
cannot read the clipboard on demand (a web page) returns 0 and delivers the
browser's own paste event the same way.

### 4.6 `storage` — per-app key/value
`storage_len(key_ptr, key_len) -> Int` (`-1` absent), `storage_read(key_ptr,
key_len, dst_ptr, dst_len) -> Int`, `storage_write(key_ptr, key_len, ptr,
len)`, `storage_remove(key_ptr, key_len)`. Values are bytes. Secrets (API
keys) use `secret_*` with the same shape; hosts back them with
Keychain / Keystore / Credential Manager / libsecret / `localStorage`.

### 4.7 `net` and `file` — async requests
Each returns a request id; completion arrives as event 10 with the body in the
event data buffer.
* `http_begin(method_ptr, method_len, url_ptr, url_len) -> Int`,
  `http_header(id, name_ptr, name_len, value_ptr, value_len)`,
  `http_send(id, body_ptr, body_len)`. Streaming bodies arrive as several
  event-10s with `status = 1000 + http status` per chunk and the final one
  with the plain status (`0` and the error text if the request failed).
  `http_cancel(id)` aborts a request; nothing more is delivered for it.
* `file_open(kind, accept_ptr, accept_len) -> Int`: the system picker.
  `kind` is `0` (a file, read whole). `accept` is the app's list of file
  types in the form of HTML's `accept` attribute (`.csv,.json,text/*`; empty:
  any file). The web passes it to the picker as it is; desktop dialogs show
  its extensions (all files when it lists none); iOS offers text documents
  when it names a `text/` type, else any document; Android's picker offers
  any file. The result body (status 200) is the same bytes on every host:
  the file name's length in bytes as a little-endian u32, the name (UTF-8,
  no directory), then the file's contents. `499`: cancelled; `0`: failed,
  the body is why: the system's own message, or a host's code
  (`picker_unavailable`, `no_window`), never words of the host's.
* `file_save(name_ptr, name_len, ptr, len) -> Int`; the body of a 200 is the
  path it was saved to (empty on the web).

### 4.8 `runner` — the playground's compiler service (app-specific)
The web host implements it with the compiler wasm in a Worker
(`hosts/web/runner.js`), the native host with the compiler crate
(`apps/playground/native/runner.rs`). Requests answer as event 10; hosts
send codes, and the playground words them and picks the limits:

* `runner_run(files, entry, data, stdin, timeout_ms, hang_ms)`: `files` are
  the sources (`{name: text}`), `data` the files the program can open,
  `stdin` its input; the playground decides which tab is which. Compiling, and again
  running, is stopped after `timeout_ms` (0: no limit; a native host cannot
  stop a compile). A GUI program that has not answered for `hang_ms` is
  reported once (status 104; a native host's GUI programs run each event on
  a fuel budget and cannot stop answering). The playground stops a run
  before it starts another, so hosts hold one at a time.
* Statuses: `100` a stdout line, `101` a stderr line, `102` compiled (ms),
  `103` the GUI program's window started, `104` the GUI program has not
  answered for the body's number of seconds, `200` done
  (`{exitCode, compileMs, runMs}`; check: the diagnostics; rust / ast: the
  text), `500` failed: `{phase, error}`, `phase` one of `compile`, `parse`,
  `runtime` (error: the trap), `fuel` (one event ran past its budget),
  `timeout`, `stopped`, `worker` (the compiler worker crashed; error: the
  browser's message, maybe empty), `wasi` (the program called a WASI
  function the host does not offer; error: its name), `no_gpu` (a GUI
  program, but the browser cannot run one; error: `no_webgpu` or
  `no_adapter`), `gpu_lost` (the program's GPU device was lost; error: the
  browser's message, maybe empty), `limit` (a GUI program went past what the
  host allows; error: `gpu_objects:<most>` or `texture_px:<most>`), `wgsl`
  (a shader did not compile; error: `<line>:<the browser's message>`),
  `abi` (the program does not export what the ABI needs; error: its name),
  `boot` (the compiler service did not load; error: the browser's message).
  Every failure is a code and raw data; the playground words it.

## 5. User GUI programs inside the playground

A user GUI program is a Almide UI app the playground compiled: it imports the
bundled `almide_ui` / `snaidhm` packages (embedded in the compiler service at the
playground's own commit) and exports `almide_ui_event`, which is how the runner
tells it from a console program. It is a second context running this same ABI.

* The playground reserves a rectangle (its Visual pane) and reports it every
  frame with `runner_gui_place(x, y, w, h)` (logical px; a zero size hides the
  window). `run` reports status `103` when the program window starts.
* Web: the program runs in a Worker (`hosts/web/gui-worker.js`) with its own
  `GPUDevice` and an `OffscreenCanvas` whose `<canvas>` sits over the
  rectangle (`hosts/web/gui.js`). The page keeps the DOM side — input, IME
  textarea, ARIA overlay — and forwards events into the Worker; the program's
  storage is an in-memory sandbox (it never sees the playground's keys).
* Native (M4): the same `wgpu::Device`, an offscreen texture of the rectangle's
  size, composited by the playground with `gpu.external_texture(context_id)`.
  The playground forwards input with `runner_gui_event` / `runner_gui_text`;
  keys go as the host sent them (§2.2, `almide_ui.raw_key()`), and the
  program's own Almide UI gives them their meaning. The program's
  `a11y_announce` texts become live nodes of the window's tree; its other
  nodes are not part of that tree yet.
* Limits: GPU objects per context and texture size; a watchdog reports a
  program that stops answering (an endless loop) and Stop always works —
  it ends the Worker / context, and with it every GPU resource.

## 6. Versioning

`sys.abi_version()` returns `2`. Additive changes keep the number; any change
to an existing signature or enum value bumps it, and Almide UI refuses to start
on a mismatch with a visible message.

Changes from version 1:
- Keys (§2.2): hosts send every key as it is, characters as `1000 + c` and
  the back button as `62`; they no longer send 20–30, turn Back into Escape
  or read the clipboard for the paste shortcut. A handled key types
  nothing. `clipboard_paste()` (§4.5) is new.
- Accessibility (§4.4, additive): flags 128–8192 carry what a node means,
  and `a11y_announce` gives the live regions' text.
- `file_open` takes the app's `accept` list, and its result body carries the
  file name before the contents on every host (§4.7).
- `runner_run` takes the limits; hang reports and failures are codes (§4.8).
- Event 13 and `sys.script_note` run tests and scripts in the app (§2.3).
- Event 11: iOS sends its Dynamic Type category, not a size (§2).
- `runner_run` gets the program's data files and standard input apart from
  its sources (§4.8).
- `sys.key_answers` (additive): the rules a host that cannot wait answers
  keys by (§2.2).
- `sys.event_answers` (additive): the same for other events, by where they
  happen (§2.2); a host no longer answers 1 for them by itself.
- `sys.host_texts` (additive): the words a page shows when the app cannot
  (§4.1); hosts report failures by code, never in words (§4.1, §4.8).
- Accessibility flag 16384 (additive): more than one line (§4.4); hosts no
  longer read it from role 14.
