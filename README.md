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
| Right-drag | Orbit, or pan in plan view |
| Shift + right-drag, or middle-drag | Pan |
| Scroll | Zoom |
| Click | Select a wall, floor, slab, roof, door or window frame, and choose its texture in the card at the top right |
| Escape, or a click elsewhere | Close the texture card |
| P | Switch between the orbit view and the plan view, a drawing with room names, areas and dimensions in millimeters |
| T | Switch the plan view between the drawing and the textured model from above |
| H | Show or hide the roofs. The plan view always hides them |
| O | Open or close all doors, the front door included |

The house reloads by itself when its file is saved. If the file has a mistake, the reason and line are logged and the last good house stays.

A chosen texture is saved in the house file at once, and the rest of the file stays as it was. The card shows only textures that the maker of Askersund offers for the part, plus the one in use, as a list or as icons. The − and + buttons change the size of the icons, and a drag of the card's bottom left corner resizes the card. Textures that do not fit scroll inside it. Gable roofs, flat roofs, trim, posts, window frames and doors share one texture each across the house.

The card at the bottom right shows the area of the selected part. Walls leave out their openings and include the gable above them, roofs are measured along the slope with their overhangs, and windows and doors are counted and added up. Trim, which is the edges of gable roofs, and posts have no area.

The same card estimates the price of materials: of the whole house when nothing is selected, and of the selected part otherwise. It follows the geometry and the chosen textures by itself, so standing seam metal replaces the price of the boards or tiles it covers. A wall counts whole, with its layers and both surfaces but without its windows and doors, whichever side is selected. Roofs, windows, doors, trim and posts are added up across the house, like their textures. It also counts the foundation down to its geotextile, a glued beam under each ridge, pipes to each fixture that uses water, and assembly materials by floor area. It leaves out work, machines, documents, transport, waste, wiring, heating and ventilation units, and furniture and bathroom fixtures. Parts without a known price are left out and the card says so.

The card at the bottom left shows the layers of the selected wall or roof from outside to inside, as a section to scale and as a list with their thickness. Hovering a layer in either highlights it in both, and the arrow beside a layer opens its product page in the browser. For gable roofs and for walls with a lining, which face outdoors, it also estimates the U-value with the lower limit method of ISO 6946. Selecting the tiles or the edge of a gable roof shows the same layers. Selecting a flat roof or a slab shows its layers without a U-value, and selecting window frames or the front door shows the parts they are made of. The card appears only for parts that the house file describes.

The card at the top left shows the house name and total room area. Its controls do the same as P, T, H and O, and it lists only the controls and mouse gestures that work in the current view.

## Code

- `src/main.rs`: window and app setup
- `src/camera.rs`: orbit and plan cameras
- `src/scene.rs`: lawn, sun and sky
- `src/surface.rs`: textured materials that all parts share
- `src/mipmap.rs`: smaller texture copies, so distant patterns do not shimmer
- `src/loading.rs`: redraws until textures and models are loaded
- `src/code_reload.rs`: rebuilds the house and the card after a code change, only with the `hotpatching` feature
- `src/house.rs`: house files, shared values, loading and reload
- `src/wall.rs`: wall block, split around its openings
- `src/opening.rs`: windows with frames, doors and gaps
- `src/door.rs`: opens and closes all doors, with the animation
- `src/outline.rs`: simple polygons, their area and meshes
- `src/slab.rs`: floor slabs, terraces and steps
- `src/room.rs`: rooms, their floors and areas
- `src/plan.rs`: the plan view, a flat black and white drawing made from the same house
- `src/roof.rs`: gable and flat roofs, and the walls raised under them
- `src/post.rs`: posts
- `src/fence.rs`: terrace fences
- `src/fixture.rs`: furniture, kitchen, bathroom and technical fixtures, built from boxes or glTF models
- `src/hud.rs`: the card over the view, with the house name, controls and mouse hints
- `src/selection.rs`: the part selected by a click, and its blue edges
- `src/picker.rs`: the card that changes the texture of the selected part
- `src/measure.rs`: the card with the area of the selected part and the price
- `src/price.rs`: estimates the price of materials for a part and for the whole house
- `src/build_up.rs`: materials and wall layers, their U-value, and the card that shows them
- `src/paintable.rs`: parts whose texture can change, the textures that suit them, and the edit of the house file
- `src/widget.rs`: colors, font, switches and tabs in the style of [shadcn/ui](https://ui.shadcn.com/)
- `assets/`: textures and models, all CC0, and the Geist font under the OFL. Sources are in `assets/CREDITS.md`
- `houses/`: one text file per house, including its finishes and the height of the ground. Coordinates are meters on the plan: `x` to the right, `y` down the drawing. An opening's `at` is its distance from the start of its wall.

1 unit = 1 meter. Y is up.

### Layers and parts

A house file can describe what its walls, roofs and windows are made of. All of this is optional:

    materials: {
        "gypsum": Material(name: "Gypsum board", fill: Board(0.25)),
        "wool": Material(name: "Mineral wool", fill: Insulation(0.035), link: "https://example.com"),
    },
    wall_types: {
        "inner": WallType(thickness: 0.12, layers: [
            Layer(material: "gypsum", thickness: 0.0125),
            Layer(material: "wool", studs: Studs(width: 0.045, spacing: 0.6)),
            Layer(material: "gypsum", thickness: 0.0125),
        ]),
    },

- `fill` is `Wood`, `Board` or `Insulation` with a conductivity in W/(m K), or `Ventilated` or `Membrane`.
- Layers run from outside to inside. Membranes have the thickness 0.0.
- One layer may leave out its thickness and takes what the others leave of the wall. Otherwise the layers must add up to the wall's thickness within 2 mm.
- `link` must start with `https://`.
- `price` of a material is `Area(...)`, `Volume(...)` or `Length(...)`, in euros per m², m³ or m. A layer whose material is priced by length needs a `spacing`, the distance between its battens in meters.
- `prices: Prices(...)` holds the other prices in euros: `stud_cubic_meter`, `window_square_meter`, `entrance_door`, `inside_door`, `trim_meter`, `ridge_beam_meter`, `ridge_cap_meter`, `mouse_barrier_meter`, `post_meter`, `fence_meter`, `water_point`, `assembly_square_meter`, and `surface_square_meter: { Plaster: 2.0 }` with one entry per texture. Each one is optional.
- `roof_layers: RoofLayers(gable: [...], flat: [...])` lists the layers of the roofs in the same way. `metal: [...]` replaces `gable` when the roof has the `StandingSeam` texture. Each one needs a thickness, and they may add up to more than the drawn roof.
- `slab_types: { "foundation": SlabType(edge_meter: 60, layers: [...]) }` lists the layers of slabs from top to bottom, and the price of their edge in euros per meter. A slab uses one with `type: "foundation"`.
- `window_parts: [Part(name: "...", link: "...")]` lists the parts of windows and front doors.

## Development

To see code changes without restarting the app, install the Dioxus CLI once. Its version must match `dioxus-devtools` in `Cargo.lock`:

    cargo install dioxus-cli --version 0.7.10 --locked --features disable-telemetry

Then start the app with it:

    touch src/main.rs && dx serve --hot-patch --features hotpatching

Without the `touch`, `dx` 0.7.10 fails with "Missing linker args" when nothing has changed since its last build.

The first start compiles Bevy again and takes about five minutes. Once the window is open, saved changes inside systems and observers appear in it within a few seconds. The house and the card are rebuilt after each change, so edits to their layout, sizes and text show too. Restart after changing a struct's fields, startup code, or which systems and plugins are registered.

`scripts/check.sh` runs every check: formatting, comments, lints and tests. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
