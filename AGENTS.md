# House 3D

House planner for macOS, in Rust and Bevy 0.20. The same app also runs in the browser with WebGPU, where edits last until the page is reloaded. It is a pet project: keep it small, and keep the code easy to maintain.
1 unit = 1 meter. Y is up. The floor is the XZ plane.

## Check your work

    scripts/check.sh

It runs formatting, the comment rule, Clippy with warnings as errors for macOS and the web, and tests. Work is done only when it passes. Fix the cause of a lint error. Do not loosen the lints in `Cargo.toml`. `unsafe` is forbidden. If a lint is truly wrong, use `#[expect(lint, reason = "...")]` on the smallest item.

`cargo` lives in `~/.cargo/bin`, which may not be on `PATH`.

### Changes you can see

    scripts/visual.sh check

It draws named scenes off-screen, compares them with the approved pictures in `visual/references`, clicks every control with a simulated mouse and looks for flicker. It needs a Mac with a GPU, but no window and no unlocked screen.

- While working, name only the checks your change can affect: `scripts/visual.sh check NAME...`. Run all of them once, before the commit.
- Never commit a change to what the app draws, or to how it reacts to the mouse, until the full run passes. The skill `verify-visuals` describes the steps. Edits to `houses/`, `lands/` and `assets/` count too.
- Never run `scripts/visual.sh approve` until the user has seen the new pictures and agreed to them.
- A new view, panel or button needs a scene in `src/visual_check/scenes.rs` or a test in `src/visual_check/interactions.rs`. `click-every-control` fails for a button that no test clicks.

## Comments

The only permitted comment starts with `// why:` and gives a reason the code cannot show, on one line. No `///`, `//!`, `/* */`, `TODO` or section headers. In TOML and shell files, use `# why:`.

When code seems to need explaining, rename things, name a constant with its unit, or extract a function.

## Code structure

- One feature per file, with one `plugin(app: &mut App)` function that registers everything the feature owns. `main.rs` only combines plugins.
- Keep items private. Use `pub(crate)` only when another module needs the item.
- Put calculations in plain functions or methods. Systems read input, call them, and write results.
- Use types for meaning: enums over booleans and strings, small components over one large one.
- Check input once, where it is read. Turn a file entry into a valid type with `TryFrom` or `resolve`, and return an error with the place of the mistake. Code that gets a `House`, `Parcel` or `ElevationGrid` must not check it again.
- Match every variant of an enum by name. `_` is denied, so that a new variant fails the build wherever it is not handled. Use `if` when only one variant matters.
- Keep facts about a variant in one place. Do not keep a second list of variants by hand, as `surfaces!` shows.
- Never hide a failure behind a default. Log it or return it. A default is right only when the missing value is normal.
- Write files only with `files::replace_file`, so that a crash cannot leave half a file.
- Do not add an abstraction, option or dependency before something needs it. Delete unused code.

## Bevy

- Bevy's API changes every release, so do not trust memory. Check the 0.20.1 source and examples in `~/.cargo/registry/src/*/bevy-0.20.1/examples` and the sibling `bevy_*-0.20.1` folders. When old code does not compile, read the [0.19 to 0.20 migration guide](https://bevy.org/learn/migration-guides/0-19-to-0-20/).
- Default features are off. If a Bevy type is missing, look for its feature in Bevy's `docs/cargo_features.md` and add only that one.
- Systems that can fail return `Result` and use `?`. Never `unwrap`, `expect`, index with `[]` or `panic!` outside tests: Clippy denies them. Use `get`, `let else` or `?`. Use `Single` when exactly one entity must match. Errors from systems are logged and the app goes on, so stop with `?` before changing anything halfway.
- Do not call `clamp` with computed limits, because it panics when they cross. Use `.max(low).min(high)`.
- Use observers for reactions to one entity, messages for streams that systems read in batches, and plain systems for continuous work.
- Order systems explicitly with `.chain()`, `.before()` or `.after()` when one needs another's result.
- The app redraws only on input (`WinitSettings::desktop_app`). Anything that animates, or finishes later such as a loaded file, must request redraws.
- Do not create meshes or materials every frame. Reuse their handles.

## Tests

Test only logic that can break quietly, such as geometry and camera math. Use plain unit tests beside the code. Do not test rendering or Bevy itself. If a system needs a test, use `App::new()`, `app.update()`, then assert on the world, as in Bevy's `tests/how_to_test_systems.rs`.
