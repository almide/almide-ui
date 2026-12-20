# Changelog

Framework releases: a tag `v<version>` that apps pin in `almide-ui.toml`
(`[framework] version`), with the `almdui` CLI's binaries on the GitHub
release. The release workflow takes the release notes from this file.

## Unreleased

- **The framework is Almide UI** (breaking), in the repository
  `almide/almide-ui`. In an app:
  - modules are `almide_ui…` (`import almide_ui`, `almide_ui.run`,
    `almide_ui.view`, …), and the event export is `almide_ui_event`;
  - the manifest is `almide-ui.toml`;
  - the CLI is `almdui`, installed in `~/.almdui/bin`;
  - environment variables are `ALMIDE_UI_*`;
  - CI: `uses: almide/almide-ui/.github/workflows/app.yml@v0.3.0`.
  Saved data stays where it was: it is kept under the app's id.
- **Almide 0.71.3.** The build writes the capability grants Almide now
  asks for (`[permissions] native`, and `"."` for an app's own
  `[native]` code), so apps built with the CLI change nothing. Web builds
  pass `--allow-incomplete-verification`: four framework functions are
  not yet covered by Almide's memory-safety certificate
  (almide/almide#5535, almide/almide#5536). The wasm is SIMD, and wasm
  budgets are todo 184 KB and gallery 210 KB. The Playground compiles with
  0.71.3 as well (its compiler crates and Flatpak source had stayed on
  0.69.1-rc1), and the native Playground runs SIMD programs (wasmi `simd`).
- New apps and the guide no longer pin closure-only functions with
  `let keep_x = x`: almide/almide#3296 is fixed.
- [Versions and compatibility](docs/guide/versions.md): which Almide each
  release pins, what is public API, and how the version number moves.
- `almide-canary`: CI builds and tests with the latest Almide release
  every day and opens an issue when it breaks something.
  `tools/almide_canary.sh <version>` runs the same steps locally, and
  `ALMIDE_VERSION` makes `tools/almide` use another release.
- **Almide 0.69.1** (breaking): host fills are effects. The host writes
  straight into an `ffi.alloc` Region, so `storage.get`,
  `storage.secret_get`, `almide_ui.asset` and `almide_ui.asset_text` are
  `effect fn`s (call them with `!`), and so is `almide_ui.dispatch` — an
  app's `almide_ui_event` is now `effect fn … = almide_ui.dispatch(…)!`.
  Event handlers are `effect` slots (`on_click`, `on_pointer`, `on_key`,
  `on_text`; the app's `on_key`, `on_text`,
  `on_frame`, `on_result`; the widgets' callbacks) so they can read host
  data; `view()` stays pure. Fonts load in the dispatcher before an event,
  not while text is measured.
- **Colours**: `almide_ui.color` parses CSS-style colour strings and
  lightens, darkens, saturates, turns the hue, mixes, and measures WCAG
  contrast. It behaves as tinycolor2 does, checked on 4808 recorded cases.
  It is the first library absorbed by the method of ADR 0023.
- **Alerts**: `w.alert(th, text)`, an error or warning banner that screen
  readers announce at once. (ADR 0018)
- **Bidi**: brackets, currency signs and number separators are placed
  correctly in right-to-left text, as Unicode's rules W2–W6 and N0
  describe. Extended Arabic-Indic digits count as numbers. (ADR 0016)
- **Virtual lists from the keyboard**: rows take focus, and the arrows,
  Home / End and Page Up / Down move through every row, scrolling as
  needed. New `almide_ui.scroll_to(key, off)`. (ADR 0020)
- **Web host**: after a press on something not clickable, keys reach the
  app again. The browser used to move focus away from the key sink.
- **Context menus from the keyboard**: the menu key or Shift+F10 opens the
  focused control's context menu (key code 61). (ADR 0019)
- **Faster layout**: each node is measured once per layout, and the
  runtime's flattened view list no longer copies subtrees. The gallery's
  frame went from 10.0 ms to 3.1 ms. (ADR 0022)
- **Smaller wasm**: the emoji, Arabic and Indic tables use the compact
  encoding of the line-break table, saving 2.6 KB per app. Size budgets
  are 2 KB lower. (ADR 0022)
- **Screen reader E2E**: CI checks the gallery as TalkBack
  (`tests/e2e/android_gallery.mjs`) and VoiceOver (`GalleryE2E`) see it.
  This covers roles, a toast and a long-press tooltip.
- **Store screenshots from the iOS simulator**: `tools/package_ios.sh <app>
  shots` (iPhone 6.9", iPad 13").
- **Playground**: rendered HTML no longer puts a gap between pieces that
  have no space between them, such as `</strong>.`.
- **Touch tooltips**: a long press on a control shows its `w.tooltip`
  without pressing it; `almdui test` gets a `hold "Label"` step. (ADR 0018)
- **Keyboard detection**: hosts report the on-screen keyboard's height
  (event 11's `a`), so `almide_ui.soft_keyboard()` no longer guesses from the
  bottom inset.
- **Display preferences**: text views, fields and editors follow the
  system's text size (Dynamic Type, Android's font scale, the browser's font
  size, Windows' text size, GNOME's text scaling); `almide_ui.font_scale()`, `reduce_motion()` (momentum stops),
  `high_contrast()` (`w.system()` strengthens text and borders); `almdui
  test` gets a `prefer` step. (ADR 0021)
- **Virtual lists**: `w.virtual_list(th, key, count, row_h, row)` builds
  only the rows on screen; `almide_ui.scroll_offset(key)`. (ADR 0020)
- **Autocomplete**: `w.autocomplete(th, key, label, get, set, options)`, a
  combo box whose list follows the text. (ADR 0013)
- **Context menus**: `w.context_menu(th, key, items, view)` opens on a
  right-click or a long press; `v.on_context` for your own; `almdui
  test` gets a `context "Label"` step. (ADR 0019)
- **Toasts and tooltips**: `almide_ui.toast(text)` (announced by screen
  readers through a live region) and `w.tooltip(th, text, control)` (after
  the pointer rests, or on keyboard focus). New accessibility roles:
  status, alert, tooltip. (ADR 0018)
- **Text that wraps**: `v.wrapped()` (and every `w.body`) wraps onto as
  many lines as its width needs, with the same line breaking rules. (ADR 0017)
- **Line breaking by UAX #14** (`almide_ui.linebreak`): the editor's soft
  wrap breaks between CJK characters, after hyphens and spaces, never
  before closing punctuation or inside an emoji or conjunct; 8014 lines
  of Unicode's LineBreakTest.txt pass. Wrapped rows are measured again
  when a fallback font arrives. (ADR 0017)
- **Bidi embeddings, overrides and isolates** (LRE…PDF, LRI/RLI/FSI…PDI,
  LRM/RLM/ALM): followed as UAX #9 does, with isolating run sequences;
  1000 random lines match unicode-bidi's order. The caret on a
  right-to-left character's left edge no longer covers it. (ADR 0016)
- **Smaller web builds**: the app's wasm goes through a pinned `wasm-opt
  -Oz` (about 28% smaller; the gallery 230 → 167 KB). `almdui dev` skips
  it. Size budgets now measure the optimized module. (ADR 0015)
- Emoji ZWJ sequences, flags and pointed Hebrew inside right-to-left text
  stay whole (clusters are laid out from the right).
- **`ed.with_align_end`**: a text field or editor whose line reads right
  to left starts it at the right edge; clicks and the caret follow.
- **Arabic shaped with the font's OpenType tables**, as HarfBuzz does:
  joining forms, lam-alef and other ligatures, marks placed over letters
  and ligatures, kerning. 38 test words and phrases match HarfBuzz
  exactly. `text.shape_line` lays out a mixed-direction line;
  `text.display` is removed. (ADR 0014)
- **Gurmukhi, Gujarati, Telugu, Kannada and Malayalam**, shaped like the
  other Indic scripts (reph by script, pre-base-reordering Ra, Malayalam's
  dot reph): 363 words in eight scripts match HarfBuzz. (ADR 0010)
- **Dropdown and menu** (`w.dropdown`, `w.menu_button`): lists that float
  over the window, by pointer, keyboard and screen reader (combo box,
  list box, menu roles; expanded state). Underneath: `v.overlay()` and
  `almide_ui.open_popup` / `close_popup` / `popup_open` for popups of your
  own. (ADR 0013)
- **Android file picker**: `almide_ui.open_text_file()` opens the system
  picker (a small framework activity takes its result for the
  NativeActivity).
- **Right-to-left text in text fields and the editor**: shown in visual
  order and joined, edited in logical order; selection, syntax colours
  and clicks follow the screen; Left / Right move on screen. (ADR 0012)
- **Colour emoji** (Twemoji, COLRv0): skin tones, ZWJ sequences, flags and
  keycaps, the same on every target; the caret and Backspace treat an
  emoji as one character. (ADR 0011)
- **Devanagari, Bengali and Tamil**, shaped with the fonts' OpenType
  tables (GSUB / GPOS) by a new layout engine (`snaidhm.otl`) and an Indic
  shaper (`almide_ui.indic`). Conjuncts, half forms, reph, pre-base vowel
  signs and stacked marks match HarfBuzz on 203 test words, in labels and
  text fields. (ADR 0010)
- **Standard controls** (`almide_ui.widgets`): buttons, checkbox, switch,
  radio group, segmented control, slider, progress bar, text field, text
  styles, card, list row, dialog; light / dark / system themes. Keyboard,
  focus ring, hover / press, and screen-reader roles and states built in.
  `almdui new` starts from them. (ADR 0008)
- **`almdui test`**: `tests/*.test`, steps that tap, type, press keys and
  check what is on screen by accessible label, on the web build (headless
  Chrome) and the native build (headless). `almdui new` writes one;
  `app.yml` runs them.
- **`almide-ui.toml` is checked** on every command: unknown keys warn with
  the nearest known one; wrong types, malformed IDs / versions / colours
  and missing paths are errors.
- Runtime: `almide_ui.is_hovered` / `is_pressed`, `v.checked` / `selected` /
  `disabled`, accessibility roles for switch, slider, dialog, radio
  button / group and progress bar, screen-reader increment / decrement.
- Layout: wrapping rows inside columns get the height of all their lines;
  percentage sizes work for in-flow children; absolute views with left
  and right (top and bottom) span between them.
- Phones: `copy_text` uses the system clipboard on iOS and Android;
  `save_file` opens the share sheet on iOS and saves into the shared
  Downloads folder on Android 10+; `open_text_file` opens the document
  picker on iOS.
- Text: Greek and Cyrillic in the UI font; Arabic (joined), Hebrew, Thai
  and emoji fallback fonts; right-to-left lines in visual order (bidi).
  On the web, fallback fonts (CJK included) load on first use instead of
  before the app starts.
- Screen readers: TalkBack on Android and VoiceOver on iOS see Almide UI
  apps; plain text is read on every platform (it was empty to AccessKit
  readers before).
- Releases carry `SHA256SUMS`, which `install.sh` / `install.ps1` verify.
- Docs: a testing guide; the guide's examples are type-checked in CI;
  every public function is documented.
- CLI: output before a child process is no longer delayed; the framework
  download is quiet; `almdui new` writes a Windows framework path TOML
  can read; `almdui dev` watches only what the build reads (a log in the
  app directory no longer rebuilds forever) and survives a crashing app.
- **Keys mean the same on every host** (host ABI 2). Hosts send each key
  as it is — characters as `1000 + c`, the back button as `62` — and
  `almide_ui/src/keys.almd` decides the shortcuts, Back as Escape and that
  a key held with ctrl or meta types nothing. Paste asks the host for the
  clipboard (`clipboard_paste`). Apps' `on_key` codes do not change. On the
  web, Space now activates a focused button as it does natively.
- **Accessibility meaning is decided once.** Almide UI sets flag bits on
  each accessibility node (offers click, adjustable, has a checked state,
  live and its politeness, a list box popup, plain text) and gives the live
  regions' text with `a11y_announce`; the web's ARIA overlay and AccessKit
  only map the bits (docs/abi.md §4.4).
- **`almide_ui.open_file(accept)`**: the app says which file types the
  picker offers (the web no longer offers the playground's list to every
  app). Every host answers with the file's name and contents
  (`opened_file_name`, `opened_file_contents`); natively the body used to
  be the contents alone. `open_text_file()` is `open_file` for text.
- The Playground picks its own limits (20 s to compile and to run, a GUI
  program reported after 5 s without an answer) and words every report;
  the runner hosts only enforce the limits and send codes (docs/abi.md
  §4.8). A native console run now stops after the same 20 s.
- **One test runner.** `.test` files and headless scripts run inside the
  app (`almide_ui/src/script.almd`); the native headless host, the web
  test page and the pixel page only keep time and take screenshots
  (docs/abi.md §2.3). Web and native tests now mean the same: a view not
  there yet is waited for (5 s), one off the screen is scrolled to, and
  `see` / `not` wait for requests and then up to 5 s. On the web, `key`
  and `prefer` steps go to the app directly instead of through the
  browser. The runner is in every app's wasm: about 10 KB, and the
  budgets are todo 196 KB and gallery 222 KB.
- The Playground decides which tab is the program's input and which are
  its data files, and orders the generated Rust for the Rust view itself
  (`apps/playground/src/rust_view.almd`); the compiler crate returns the
  code as generated. iOS reports the Dynamic Type category and Almide UI
  decides the text size it means.
- The web page forwarding keys to a user GUI program's Worker answers them
  by rules the program gives at start (`sys.key_answers`, docs/abi.md
  §2.2), not by a rule of its own. Native hosts wait for the answer and
  ignore the rules.
- Hosts no longer answer other events or word anything themselves. The
  page answers a wheel over a user GUI program by the program's rules
  (`sys.event_answers`): over a view that scrolls it is used up, elsewhere
  the page scrolls. The words a page shows when the browser cannot run the
  app or the app stopped come from the app (`sys.host_texts`, docs/abi.md
  §4.1; change them with `almide_ui.page_texts`), and the hosts report
  failures as codes, which the Playground words (§4.8). A code editor's
  "more than one line" is an accessibility flag (16384), and the web host's
  role tables only name the platform's role. The native Playground passes
  keys to a GUI program as the host sent them (`almide_ui.raw_key()`) and
  reads out the program's live regions.

## 0.2.0 — 2026-10-05

- **`almdui dev`**: rebuilds on save; the web page reloads by itself and
  shows a failed build's error; desktop apps restart. (ADR 0007)
- **The CLI as binaries**: macOS (universal), Linux x86_64 / aarch64
  (static), Windows, installed by `install.sh` / `install.ps1`.
- `almdui --version`, `almdui doctor` (what each platform needs, and
  how to get what is missing).
- `almide_ui.storage` (values and secrets), `almide_ui.http`, `almide_ui.asset`,
  `open_url`, `set_title`, `save_file`, `open_text_file`.
- The guide (`docs/guide`) and the generated API reference (`docs/api`).
- `app.yml` imports the Mac signing certificates.

## 0.1.0 — 2026-10-05

- `almide-ui.toml` and the `almdui` CLI (`new`, `build`, `run`, `icons`,
  `env`, `info`); every platform's build and store packaging driven by the
  app's settings; the reusable `app.yml` workflow. (ADR 0006)
