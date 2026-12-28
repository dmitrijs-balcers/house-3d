# Plan

Build a small set of generic blocks that can describe many different houses.
The first test house is [Askersund](https://modern-house.lv/storage/product-images/privatmajas/askersund/plan/7XV7jjt9jd.jpg), a single-storey house from the [Modern House catalogue](https://modern-house.lv/lv/privatmajas).

Work through one phase at a time. Each phase ends with something visible, and `scripts/check.sh` passes.

## Design rules

- **Blocks know nothing about houses.** A house is only data that uses blocks. If Askersund needs a special case inside a block, the block is wrong.
- **One `House` value is the source of truth.** Bevy entities and meshes are only a view of it, rebuilt after each change. Nothing reads house data back from entities.
- **One file per block**, holding its data type, its calculations and how it is shown.
- **Real dimensions only**, in meters. Plan `x` points right, plan `y` points down the drawing and becomes world `z`.
- **Blocks store their own base height once a second floor needs it**, not before.

## House files

Each house is one [RON](https://github.com/ron-rs/ron) text file in `houses/`, opened with `cargo run -- houses/askersund.ron`.

```ron
House(
    name: "Askersund",
    wall_height: 2.7,
    wall_types: {
        "outer": WallType(thickness: 0.345),
    },
    walls: [
        Wall(
            start: (2.865, 16.7415),
            end: (10.375, 16.7415),
            type: "outer",
            openings: [
                Window(at: 1.4, width: 1.1, sill: 0.9, height: 1.2),
            ],
        ),
    ],
)
```

- `start` and `end` lie on the middle line of the wall.
- A wall's own `thickness` and `height` win over those of its `type`, which win over the house's `wall_height`. Each of them is optional, but every wall must end up with both values.
- An opening's `at` is the distance from the start of its wall to its nearest edge.
- A door also has a `hinge` (`Start` or `End` of its opening) and `opens` to the `Left` or `Right`, as seen on the plan when looking from the start of the wall to its end. Doors are shown open, as in the drawing.
- Openings live inside their wall, so they move and disappear with it.
- A gable roof's `ridge` gives its two ends on the plan, `width` is measured between the outer wall faces, `eaves` is the height of its underside there, `pitch` is in degrees, and `overhang` extends all four sides.
- An outline lists its corners in order, in either direction, without repeating the first one. Its edges must not touch each other.
- A slab's `top` is its height above the house floor, 0 if left out. The ground is at -0.3.
- A fixture's `at` is the middle of its footprint, and `size` is its width and depth. `rotation` is in degrees clockwise on the plan. At 0 its back points to the top of the drawing. Heights come from its `kind`. A sink or hob is drawn at worktop height, so place it on a counter.
- Files hold only the description, never meshes.
- A variation is a copy of the file. Copies are independent: a fix in one does not reach the others.
- Git keeps the history.
- Fields added later get defaults, so older files keep loading. Unknown fields are errors, so typos are noticed.

## Blocks

| Block | Data | Phase |
|---|---|---|
| Wall | start, end, thickness, height | 1 |
| Opening | kind, distance along its wall, width, height; sill height for windows; hinge and side for doors | 2 |
| Slab | outline, top height, thickness, material | 3 |
| Room | name, outline | 3 |
| Roof | gable: ridge, width, eaves height, pitch, overhang, thickness; flat: outline, top height, thickness | 5 |
| Post | position, bottom height, top height, size | 5 |
| Fixture | kind, position, rotation; size if it differs from the usual one | 6 |

## Phase 1: House files and walls

- [x] Add `house.rs`: the `House` value, loaded from the file given on the command line. Without one, open Askersund.
- [x] Add the `serde` and `ron` dependencies.
- [x] Add a key (R) that reloads the file. If the file is broken, log the reason and line, and keep showing the last good house.
- [x] Reload the file by itself when it is saved.
- [x] Add `wall.rs`: the wall data and the meshes built from it. Rebuild all walls when the house changes.
- [x] Walls can point in any direction, even though Askersund only has right angles.
- [x] A wall fills exactly the space from start to end. At a corner one wall runs through and the other stops at its face, so no corner calculation is needed yet.
- [x] Add `houses/askersund.ron` with the walls listed below, and remove the sample wall from `scene.rs`.
- [x] Center the house on the grid.

**Tests:** wall length, middle point and rotation, including a diagonal wall; every file in `houses/` loads; a broken file gives an error.
**Done when:** the Askersund walls stand on the grid, the outline is 10.72 × 17.81 m including the wall stubs, and an edit to the file shows after pressing the reload key.

## Phase 2: Openings

- [x] Add window, door and empty gap openings.
- [x] Split a wall into boxes around its openings: beside, above and below. No general 3D cutting.
- [x] Reject openings that overlap or do not fit in their wall, and log a warning.
- [x] Add a glass pane for windows and a simple leaf for doors.
- [x] Add the openings to `askersund.ron`, measured from the drawing.

**Tests:** the boxes and openings together fill the wall exactly; openings at the edge; several openings in one wall; invalid openings.
**Done when:** you can look through every window and doorway shown in the drawing.

## Phase 2.5: Shared values in house files

RON has no constants, so the same numbers are repeated on every wall.

- [x] Add house-wide defaults, such as `wall_height`, that a wall can override.
- [x] Add named wall types, such as `"outer"` and `"inner"`, that hold thickness and height.
- [x] Use them in `askersund.ron`.

**Tests:** a wall's own value wins over the default; an unknown wall type is an error; files without shared values still load.
**Done when:** changing the wall height of Askersund is an edit in one place, and the house looks the same as before.

## Phase 3: Slabs and rooms

- [x] Add slabs from any simple outline, including L-shapes: house floor, terrace, carport base and entrance step.
- [x] Add rooms with a name, an outline and a calculated area.
- [x] Draw outlines by hand. Finding rooms from walls automatically can wait until editing needs it.

**Tests:** area of a rectangle and an L-shape, with points in either direction. Askersund rooms match the printed areas below within 0.1 m², except the entrance hall.
**Done when:** every room has a floor and all room areas match, except the entrance hall.

## Phase 4: Plan view

- [x] Add a key that switches between the orbit camera and a straight-down view without perspective.
- [x] Show room names and areas.
- [x] Show outer dimensions.

**Done when:** the top view can be compared side by side with the original drawing.

### Checkpoint: a second house

Before the roof, describe one more catalogue house with a different shape, as a new file and without changing Rust code. Fix the blocks if it does not fit. This is the real test that they are generic, and it is cheaper now than after editing exists.

## Phase 5: Roof

- [x] Add a gable roof and a flat roof.
- [x] Raise walls under a gable up to the roof slope.
- [x] Join the main roof and the bedroom wing roof. Overlapping roofs are fine if the result looks right.
- [x] Add the flat carport roof and its posts.
- [x] Add a key to show or hide roofs.

**Tests:** ridge height from width and pitch; wall height under the slope.
**Done when:** the outside resembles the catalogue pictures.

## Phase 6: Fixtures

- [x] Add furniture, kitchen and bathroom fixtures as plain boxes with real sizes.
- [x] Add the fixtures to `askersund.ron`, measured from the drawing.
- [x] Use detailed models only if the boxes are not good enough. They are good enough, so none were added.

**Tests:** the boxes of each kind stay inside its footprint; rotation; impossible sizes.
**Done when:** each room can be recognised without its label.

## Phase 7: Visual editing

- [ ] Save the house back to its file, or to a new file as a variation. Hand-written comments and formatting in the file are lost.
- [ ] Keep wall types and the house wall height when saving. Loading currently replaces them with plain numbers on each wall.
- [ ] Select a block and change its values.
- [ ] Draw and drag walls, snapping to the grid and to other walls.
- [ ] Add undo by keeping earlier copies of the `House` value.

This phase is large. Split it into smaller phases when we reach it.

**Done when:** Askersund can be drawn from an empty plan without editing its file by hand, then saved and opened again.

## Later, only if needed

In-app house picker, linked variations, second floors and stairs, sloped window tops, automatic wall corners, automatic rooms, hipped roofs, material choices.

## Askersund data

Meters from the outer top-left corner of the house. Values combine the printed dimensions with measurements of the image, where one pixel is about 1 cm. Each row gives the space a wall fills, before openings are cut. In the house file, use the middle line of that space.

### Outer walls

| Wall | x | y |
|---|---|---|
| Top | 0 to 10.72 | 0 to 0.345 |
| Right, with stub | 10.375 to 10.72 | 0.345 to 17.814 |
| Bottom | 2.865 to 10.375 | 16.569 to 16.914 |
| Main left, with stub | 2.52 to 2.865 | 7.054 to 17.814 |
| Wing bottom | 0.345 to 2.865 | 6.709 to 7.054 |
| Wing left | 0 to 0.345 | 0.345 to 7.054 |

### Inner walls

| Wall | x | y |
|---|---|---|
| Bedroom 1, right | 3.252 to 3.393 | 0.345 to 4.083 |
| Bedroom 2, right | 7.400 to 7.541 | 0.345 to 2.842 |
| Bedroom 2, bottom | 3.393 to 8.006 | 2.842 to 2.983 |
| Corridor, right | 7.865 to 8.006 | 2.983 to 11.540 |
| Bedroom 1, corridor and closet, shared | 0.345 to 6.765 | 4.083 to 4.224 |
| Bedroom 3, bottom | 8.006 to 10.375 | 4.083 to 4.224 |
| Bedroom 4, right | 4.384 to 4.525 | 4.224 to 7.311 |
| Bedroom 4, bottom | 2.865 to 4.384 | 6.709 to 6.850 |
| Closet, bottom | 4.384 to 6.765 | 7.311 to 7.452 |
| Corridor, left, upper part | 6.625 to 6.765 | 4.224 to 7.311 |
| Corridor, left, lower part | 6.625 to 6.765 | 7.452 to 11.540 |
| Between bathrooms | 8.006 to 10.375 | 6.237 to 6.470 |
| Bathroom 2, bottom | 8.006 to 10.375 | 8.290 to 8.460 |
| Bedroom 5, bottom | 2.865 to 6.625 | 9.878 to 10.053 |
| Living room, top | 2.865 to 10.375 | 11.540 to 11.771 |

### Printed room areas

| Room | m² |
|---|---|
| Bedroom 1 (top left) | 10.9 |
| Bedroom 2 (top middle) | 10.0 |
| Bedroom 3 (top right) | 10.0 |
| Bedroom 4 (wing, lower) | 10.0 |
| Bedroom 5 (main body, L-shaped) | 10.0 |
| Corridor | 10.4 |
| Closet | 6.5 |
| Bathroom 1 (upper) | 4.8 |
| Bathroom 2 (lower) | 4.3 |
| Entrance hall, including part of the corridor | 10.7 |
| Technical room | 5.6 |
| Living room and kitchen | 36.0 |
| **Total** | **129.2** |
| Terrace | 46.6 |
| Carport | 27.1 |

The catalogue gives 129.10 m² for the total. The difference is rounding.

The entrance hall is 10.25 m² in the house file. The corridor and hall are printed as 21.1 m² together, but the walls leave only 20.7 m². The catalogue probably counted a strip of the corridor twice. The file splits them where the opening to the hall starts.

The printed carport area includes the entrance step.

### Not in the drawing

These are starting guesses. Adjust them against the catalogue pictures.

| Value | Guess |
|---|---|
| Wall height | 2.7 m |
| Door height | 2.1 m |
| Window sill height | 0.9 m |
| Window top height | 2.1 m |
| Gap height | 2.1 m |
| Glass beside doors and the terrace sliding door | floor to 2.1 m |
| Roof pitch | 28°, measured from the catalogue pictures |
| Fixture heights | common sizes, set per kind in `fixture.rs` |
| Fridge | left end of the kitchen counter |
| Ground, below the house floor | 0.3 m |
| Terrace top | level with the house floor |
| Entrance step top | 0.15 m below the house floor |
| Carport top | 0.25 m below the house floor |
