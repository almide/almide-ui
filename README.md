# Almide UI

**One Almide program, a real app on the web, iOS, Android, macOS, Windows
and Linux.** Almide UI draws every pixel itself on the GPU, so the app looks
and behaves the same everywhere, and `almdui build` turns it into each
store's package.

![The starter app on the web, macOS and iOS](docs/images/platforms.png)

**Try it in the browser:** the [Almide Playground](https://almide.github.io/almide-ui/)
is a Almide UI app, built from `apps/playground` in this repository.

## Why Almide UI

- **One source, six platforms.** The same `src/main.almd` runs as wasm in
  the browser (WebGPU) and as a native binary everywhere else (wgpu). It is
  not a web view.
- **Store packages included.** `almdui build` makes the Play bundle, the
  Xcode archive, the Mac App Store `.pkg`, the MSIX and the Flathub bundle
  ([stores and signing](docs/guide/stores.md)).
- **Screen readers work.** Every control is in an accessibility tree that
  reaches VoiceOver, TalkBack and the browser (ARIA), with focus and
  keyboard navigation ([ADR 0002](docs/adr/0002-accessibility-tree.md)).
- **Text beyond Latin.** Arabic and Indic shaping, right-to-left editing,
  Unicode line breaking and colour emoji, checked against HarfBuzz and the
  Unicode test files.
- **Checked on every platform, on every push.** CI builds all six, runs
  the apps headless or in emulators and simulators, and compares web and
  native pixels.
- **Small on the web.** The starter app is a 160 KB wasm file.

### What it is made of

The UI itself is Almide. Under it, each platform has a thin host written in
its own language, and the hosts implement the same 77-function ABI
([docs/abi.md](docs/abi.md)):

| language | lines | what it does |
|---|---|---|
| Almide | 12,846 (1,404 of them tests) | layout (Flexbox), text shaping, bidi and line breaking, widgets, the editor, building each frame; the CLI |
| Rust | 3,802 | the native host: windows and input ([winit](https://github.com/rust-windowing/winit)), the GPU ([wgpu](https://wgpu.rs)), screen readers ([AccessKit](https://accesskit.dev)), storage, clipboard, files, network; the CLI's helpers |
| JavaScript | 1,236 | the web host: the same ABI on WebGPU and the DOM |
| Java | 67 | Android's file picker |

An app is written in Almide only; Rust comes in when an app adds a
[native extension](docs/guide/native.md). (Counted on the framework,
without the apps and the Playground.)

### Compared with GPUI

[GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the framework Zed is built with, is the
closest relative: it also draws the whole UI on the GPU with its own
renderer. The difference is where the app runs.

| | Almide UI | GPUI |
|---|---|---|
| apps are written in | Almide | Rust |
| the framework is written in | Almide, with a Rust and a JS host | Rust |
| platforms | web, iOS, Android, macOS, Windows, Linux | desktop (macOS, Windows, Linux) |
| renderer | snaidhm (wgpu, WebGPU in the browser) | its own, per platform |
| packaging | store packages from the CLI | up to the app |

## Make an app

```sh
curl -fsSL https://raw.githubusercontent.com/almide/almide-ui/main/install.sh | sh
#   Windows: irm https://raw.githubusercontent.com/almide/almide-ui/main/install.ps1 | iex
almdui new hello && cd hello
almdui dev                # http://localhost:8000, rebuilt and reloaded on save
almdui dev macos          # the desktop app, restarted on save
almdui run ios            # or android, web, linux, windows
almdui build android      # store packages: web macos ios android linux windows
almdui doctor             # what each platform needs on this machine
```

The [guide](docs/guide/README.md) covers the rest: [getting
started](docs/guide/getting-started.md), [building UI](docs/guide/ui.md),
[`almide-ui.toml`](docs/guide/almide-ui-toml.md), [the CLI](docs/guide/cli.md),
[stores and signing](docs/guide/stores.md), [native
extensions](docs/guide/native.md) and [versions and
compatibility](docs/guide/versions.md), plus the generated [API
reference](docs/api/README.md). An app's CI is one line,
`uses: almide/almide-ui/.github/workflows/app.yml@v0.3.0`;
[almide-ui-hello](https://github.com/almide/almide-ui-hello) is an app
in its own repository, built for every platform by it.

Inside this repository, `tools/almdui` runs the CLI from the checkout
(built on first use), and `ALMIDE_UI_SDK=$PWD` makes new apps use the
checkout instead of a release.

## Repositories

- **This repository** is the framework and its reference apps: `almide_ui/`,
  `snaidhm/`, the hosts, the CLI and tools, and the Almide Playground
  (`apps/playground`), which is built and released from here.
  Almide UI and snaidhm stay together here while Almide git dependencies
  cannot name a package in a subdirectory (almide/almide#3381); a release
  is a tag (`v0.2.0`) that apps pin in `almide-ui.toml`, with the CLI's
  binaries attached (`.github/workflows/release.yml`).
- **Apps** live in their own repositories, like
  [almide-ui-hello](https://github.com/almide/almide-ui-hello).

## Build and run

```sh
cd apps/demo
../../tools/almide build src/main.almd -o ../../out/demo        # native, opens a window
../../tools/almide build src/main.almd --target wasm -o ../../out/demo.wasm
```

`tools/almide` downloads the Almide release pinned in `.almide-version`.

Headless (no window, writes a PNG):

```sh
ALMIDE_UI_HEADLESS=out.png ALMIDE_UI_SIZE=800x600 ALMIDE_UI_SCRIPT="click 650 140" ./out/demo
```

## Tests

```sh
node tests/abi_conformance.mjs          # every ABI function exists in every host
(cd almide_ui && ../tools/almide test src/layout_test.almd)
node tests/pixel/run.mjs                # web (headless Chrome, WebGPU) vs native pixels
```

## Status

See [PROGRESS.md](PROGRESS.md).
