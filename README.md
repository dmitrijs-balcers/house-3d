# House 3D

A small, light house planner for macOS, made with Rust and Bevy.

## Run

    cargo run --release

This opens `houses/askersund.ron`. To open another house, give its file:

    cargo run --release -- houses/my-house.ron

The first build compiles all of Bevy and takes a few minutes. Later builds are much faster.

## Controls

| Input | Action |
| --- | --- |
| Right-drag | Orbit |
| Shift + right-drag, or middle-drag | Pan |
| Scroll | Zoom |
| R | Reload the house file |

## Code

- `src/main.rs`: window and app setup
- `src/camera.rs`: orbit camera
- `src/scene.rs`: floor grid and light
- `src/house.rs`: house files, loading and reload
- `src/wall.rs`: wall block, split around its openings
- `src/opening.rs`: windows, doors and gaps
- `houses/`: one text file per house. Coordinates are meters on the plan: `x` to the right, `y` down the drawing. An opening's `at` is its distance from the start of its wall.

1 unit = 1 meter. Y is up.

## Development

`scripts/check.sh` runs every check: formatting, comments, lints and tests. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
