# House 3D

A small, light house planner for macOS, made with Rust and Bevy.

## Run

    cargo run --release

The first build compiles all of Bevy and takes a few minutes. Later builds are much faster.

## Controls

| Input | Action |
| --- | --- |
| Right-drag | Orbit |
| Shift + right-drag, or middle-drag | Pan |
| Scroll | Zoom |

## Code

- `src/main.rs`: window and app setup
- `src/camera.rs`: orbit camera
- `src/scene.rs`: floor grid, light, sample wall

1 unit = 1 meter. Y is up.

## Development

`scripts/check.sh` runs every check: formatting, comments, lints and tests. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
