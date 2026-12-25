# Versions and compatibility

## What an app pins

An app pins one framework release in `almide-ui.toml`:

```toml
[framework]
version = "0.3.0"
```

Each framework release pins one Almide release in `.almide-version`, and
`tools/almide` downloads that release on first use. An app therefore never
chooses an Almide version on its own: moving to a newer Almide means moving
to the framework release that pins it.

| Almide UI | Almide | notes |
|---|---|---|
| unreleased (`main`) | 0.71.3 | capability grants in `almide.toml`; wasm builds carry a memory-safety certificate |
| 0.2.0 | 0.66.0 | |
| 0.1.0 | 0.66.0 | |

Built from a checkout instead (`ALMIDE_UI_SDK=$PWD`), an app uses the Almide
pinned in that checkout.

## What is public

These are the public API. A change to any of them that can break an app
that builds today is a **breaking change**:

- the modules in the [API reference](../api/README.md): `almide_ui`,
  `almide_ui.view`, `almide_ui.widgets`, `almide_ui.editor`, `almide_ui.storage`,
  `almide_ui.http`, `almide_ui.text`, `almide_ui.syntax`, `almide_ui.color`,
  `snaidhm`, `snaidhm.vector`, `fontkit.font`;
- every key of [`almide-ui.toml`](almide-ui-toml.md);
- the commands and options of [the CLI](cli.md), and the environment the
  build scripts read;
- the inputs and artifacts of the reusable workflow `.github/workflows/app.yml`;
- how [native extensions](native.md) are declared and called;
- the [test file format](testing.md).

Not public, free to change in any release: the host ABI ([../abi.md](../abi.md))
between the framework and its hosts, everything under `tools/` and
`hosts/`, and functions not in the API reference.

## How the version number moves

While the major version is 0:

- a release with a **breaking change** raises the minor version
  (0.2.x → 0.3.0);
- a release with only additions and fixes raises the patch version
  (0.3.0 → 0.3.1).

**Moving the pinned Almide to a release that changes what apps must write**
(new required manifest entries, a function that became an `effect fn`) is a
breaking change too, even when the framework's own API is unchanged.

Every release has a section in [CHANGELOG.md](../../CHANGELOG.md). Breaking
entries are marked **(breaking)** and say what an app has to change.

## Newer Almide releases

The `almide-canary` workflow builds and tests the framework every day with
the latest Almide release and opens an issue when that release breaks
something. To try a release yourself:

```sh
tools/almide_canary.sh 0.72.0    # or latest
ALMIDE_VERSION=0.72.0 tools/almdui build web --app path/to/app
```
