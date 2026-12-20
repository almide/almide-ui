# ADR 0024 — The app-facing API: one import, named options, and layers a design system can build on

## Context
The todo app and the gallery show what writing an Almide UI app costs
today:

- **A ritual in every app.** Three lines export `almide_ui_event(kind, a, b,
  x, y, z, w)` and forward it to `dispatch`. They mean nothing to the
  person writing the app.
- **The theme threads through every call.** `w.button(th, …)`,
  `w.card(th, …)` and `w.body(th, …)` all take it first.
- **Positional arguments that cannot be read.** In
  `w.slider(th, "Volume", volume, 0.0, 100.0, 5.0, f)` nothing says which
  number is the step. A disabled button is a separate function,
  `button_enabled`.
- **Numbers that stand for names.** `v.role(3)` is a button and `v.role(12)`
  a list item. In an `on_key`, `code == 1` is Enter.
- **Two closures for one text field.** `editor.field("new", () => field,
  (e) => set_field(e), editor.dark_theme())` needs a getter, a setter
  function and the theme. The app also holds the editor's cursor and
  selection, which it never looks at.
- **Raw pixels.** Rows end in `|> v.gap(12.0) |> v.px(14.0) |> v.h(48.0)
  |> v.rounded(10.0) |> v.bg(CARD)`, with no shared scale for spacing,
  type or radius.
- **Accessibility written twice.** A custom tappable text repeats its text
  in `v.label(…)` and needs a role number.
- **Five imports.** `almide_ui`, `.view as v`, `.widgets as w`, `.editor`,
  and `snaidhm` only to make a colour.

These cost a little in a 90-line app. In an app with its own design system
(atoms, molecules, organisms and templates in Atomic Design's terms) they
multiply. There is no place for the app's own tokens. A control's look
cannot be replaced without copying its behaviour. Hover and press
feedback has to be redone by each component (and today it is an instant
colour change, with no motion).

### What declarative UI frameworks learned
Almide UI rebuilds the view as a value every frame, so it is in the
immediate-mode family. The API problems above are ones other frameworks
met and solved. Their solutions are the basis of the decision:

| When | Framework / practice | What it found | Taken here as |
|---|---|---|---|
| 2006 | WPF / XAML | "Lookless" controls: behaviour in the control, look in a replaceable template. Templates were heavy to write. | behaviour and look are separate layers |
| 2012 | Elm | One model, a pure view. Nesting components made message plumbing verbose, so Elm advised plain view functions over components. | the unit of reuse is a function returning a View |
| 2013 | React | Components as functions of props. Inputs are controlled by `value` plus `onChange`. Lists need keys. Props drilling led to Context. Hooks (2018) depend on call order, a frequent source of bugs. | value plus `on_change`; ambient values; keys; nothing that depends on call order |
| 2013 | Atomic Design (Brad Frost) | Atoms, molecules, organisms, templates, pages. In practice the hierarchy matters less than who owns each level. | each level has a home and an owner |
| 2014– | Design tokens (Salesforce; W3C Community Group since 2019) | Named values in two layers: primitive (`blue-500`) and semantic (`action.primary`). Components that use primitives break on re-theming. | primitive and semantic tokens; components read semantic ones |
| 2014 | Dear ImGui | Immediate mode is easy to write. Stateful widgets need an explicit identity (an ID stack). | identity is an explicit key |
| 2016 | Storybook | A catalogue of every component in every state, later the base of visual regression tests. | every component carries its examples; catalogue and tests come from them |
| 2018 | Flutter | Layers: foundation, rendering, widgets, then Material on top as one design system among others. Theme reaches widgets through the tree (InheritedWidget); ThemeExtension adds an app's own tokens. Deep nesting is a common complaint. | the design system is a layer above the core; themes are extensible |
| 2019 | SwiftUI | Modifier chains. `ButtonStyle` and other styles replace a control's look without touching its behaviour. Environment values. `@State` / `@Binding`. | styles are values that replace a look |
| 2020– | Headless UI (React Aria, Radix, Headless UI) | Accessibility, keyboard and state machines in components that render nothing themselves. Teams stop re-implementing them per design system. | accessibility and keyboard live in the behaviour layer |
| 2021 | Jetpack Compose | Slot APIs (content passed as lambdas). State hoisting: a stateless composable plus a stateful wrapper. CompositionLocal. Material 3 sits on `foundation`. | slots; hoisted state; two-level components |
| ~2020 | Solid, Svelte (signals) | Fine-grained reactivity avoids re-running views. It pays when rebuilding is the cost. | keep per-frame rebuilding (layout is measured once per node, ADR 0022); add keyed reuse only when a profile asks for it |

The designs that lasted share four traits:

- behaviour is separate from look;
- tokens and themes are ambient and replaceable;
- components compose through slots;
- state is hoisted and passed as a value and a change.

## Decision

### Layers
From the bottom up. Everything below the line is shared by every design
system; everything above it can be replaced:

```
pages, templates          the app            functions that take slots and lay out a screen
organisms, molecules      the app's design system (may be its own package)
atoms (button, field…)    almide_ui's standard controls = behaviour + the default look
───────────────────────────────────────────────────────────────────────────────
behaviours (headless)     pressable, toggleable, focusable, selectable, popup, text input:
                          accessibility, keyboard, hover / press / focus / disabled state,
                          and the motion between those states
primitives                row, column, text, box, image, canvas, and modifiers
tokens                    primitive scales (colour, space, type, radius, shadow, duration)
                          → semantic roles (surface, text, accent, danger, focus…)
```

### Tokens and themes
- `Theme` is a record with defaults. It has the semantic roles, plus scales
  for spacing (`Xs` … `Xl`), type (`Caption`, `Body`, `Heading`, `Title`),
  radius and duration. `light()`, `dark()`, `system()` and `more_contrast()`
  stay as constructors.
- An app adds its own tokens through a `Theme.extra` map of named values
  (the role of Flutter's ThemeExtension). Components read semantic roles,
  never primitives.
- **The theme is ambient.** `ui.run(view, theme: …)` sets it, and
  `ui.with_theme(t, () => subtree())` overrides it for a subtree. A
  component reads it with `ui.theme()`. The override is a scope the caller
  writes, not a hook whose meaning depends on call order. Text scale,
  direction and reduced motion (ADR 0021) are ambient the same way.
- The app background follows the theme. `view()` no longer sets it.

### Behaviours
- A behaviour renders nothing itself. It takes a render function that
  receives the interaction state:
  `ui.pressable(label, on_press, render: (s: ui.Interaction) => …)`, where
  `Interaction = { hovered, pressed, focused, disabled }`.
- Roles, labels, keyboard activation and focus are set by the behaviour,
  from the label it is given (the key is still derived from it, ADR 0008).
- **Motion between states belongs here.** A value can move toward a
  target over a duration from the theme, keyed by the control. It snaps
  when reduced motion is on. Every control and every design system then
  gets hover, press, focus and toggle transitions without code of its own.
  The animation primitive gets its own ADR.

### Standard controls (atoms)
- Each control is a behaviour plus a default style. Its look can be
  replaced with a style function, `style: (Interaction) -> Appearance`
  (the role of SwiftUI's `ButtonStyle`). Variants are a type:
  `variant: ui.Primary | ui.Secondary | ui.Danger | ui.Plain`.
- **Positional arguments say what; named arguments say how.**
  - The label and the value are positional. Everything else is a named
    argument with a default: `disabled`, `min`, `max`, `step`,
    `placeholder`, `on_submit`, `autofocus`, `variant`, `style`.
  - `button_enabled` goes; `ui.button(…, disabled: true)` replaces it.
- **Every control is controlled.** It takes the value and an `on_change`.
  A text field takes and returns a `String`. Its cursor, selection and
  scroll are kept by the runtime under the field's key, and an app that
  needs them reads them by key.
- Molecules and larger take **slots**: `leading:`, `trailing:`, `content:`,
  `actions:`, all `View`s, so they never hard-code the components inside
  them.

### Names instead of numbers
- `Role`, `Key` and `Phase` become variant types: `ui.Button`,
  `ui.ListItem`, `ui.Enter`, `ui.Down`. The ABI keeps its numbers; only
  the Almide side changes.
- Spacing, padding, gap, radius and type size accept the scale names.
  Raw pixels remain possible for the cases a scale does not cover.
- `ui.color("#E6E8F0")` and `ui.Clear` replace `snaidhm.hex` and
  `snaidhm.rgba(0, 0, 0, 0)` in apps.

### One import, no ritual
- `import almide_ui as ui` gives everything an app uses. Almide has no
  re-export, so `mod.almd` becomes the facade:
  - it holds thin functions over `view`, `widgets` and `editor`;
  - the runtime it holds today moves to `almide_ui.runtime`.
- The CLI adds the `almide_ui_event` export to the build's sources (the
  build already copies them, `tools/app_env.sh`), so apps no longer write
  it. A program built without the CLI still can.
- Names follow the vocabulary of SwiftUI, Compose, Flutter and HTML
  (`column`, `text_field`, `on_change`, `placeholder`, `disabled`). A
  person, or a model, who knows one of them should guess right.

### Examples as the catalogue and the tests
- Each component file has an `examples()` list: a label, a view, and the
  state to show it in.
- Three things are generated from those examples:
  - the gallery's pages;
  - the web against native pixel cases;
  - accessibility checks of role and label for every example.
- A design system package does the same, and gets a gallery and pixel
  tests for its own components.

### Before and after
The todo app's item, today:

```almide
v.row([
  v.empty() |> v.size(18.0, 18.0) |> v.rounded(9.0) |> v.border(2.0, if t.done then ACCENT else DIM) |> …,
  v.text(t.title) |> v.font(15.0) |> v.color(if t.done then DIM else INK) |> v.grow(1.0) |> v.shrink(1.0),
  v.text("×") |> v.font(18.0) |> v.color(DIM) |> v.px(6.0)
    |> v.on_click(() => remove(id)) |> v.role(3) |> v.label("Remove " + t.title),
]) |> v.gap(12.0) |> v.align(v.Middle) |> v.px(14.0) |> v.h(48.0) |> v.rounded(10.0) |> v.bg(CARD)
  |> v.on_click(() => toggle(id)) |> v.role(12) |> v.label(t.title)
```

After:

```almide
ui.row([
  ui.checkbox(t.title, t.done, on_change: (_) => toggle(t.id)),
  ui.spacer(),
  ui.button("×", label: "Remove ${t.title}", variant: ui.Plain, on_click: () => remove(t.id)),
], gap: ui.Md) |> ui.card()
```

The new field, today:
`editor.field("new", () => field, (e) => set_field(e), editor.dark_theme())`
plus `var field`, `fn set_field` and the export ritual. After:
`ui.text_field(draft, on_change: (s) => { draft = s }, on_submit: add,
placeholder: "What needs doing?")`. Assigning a top-level `var` inside a
closure, as here, works today.

## Consequences
- **Every app's source changes.** This ships in 0.3.0 together with the
  rename, so apps change once. The CHANGELOG lists each old call and its
  replacement.
- The facade adds one call per public function; wasm-opt inlines most of
  them. The size budgets are measured again after the change.
- The runtime has to keep per-key state: editors, and animated values.
  It already keeps per-key state for focus, hover, scroll and popups.
- The theme becomes ambient, so a subtree rendered outside `run` (a test,
  a headless render) needs a theme set explicitly. `ui.with_theme` covers
  that.
- Out of scope, each with an ADR of its own: the animation primitive,
  routing between screens, and the missing components (tabs, app bars,
  navigation, sheets, chips, badges, avatars, images, icons, date
  pickers, tables).

## Rollout
1. Write the facade, the `Theme` scales and `Role` / `Key` types, and the
   CLI-added export. Port `todo` and `gallery`.
2. Add a small design system in `tests/apps/brand` (its own tokens, a
   replaced button style, one molecule with slots) to check that the
   layers hold.
3. Then port `playground` and the template, update the guide and the API
   reference, and release 0.3.0.
