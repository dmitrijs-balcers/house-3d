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
| Click | Select a wall, floor, slab, roof, door or window frame, choose its texture in the card at the top right, and see its layers in the 3D view. Click the heat pump, its pipes or the manifold, or the ventilation unit, its ducts or roof hood, to see its details. Click the distribution board, a socket, a switch or a light to see the electrics |
| Escape, or a click elsewhere | Close the texture card |
| P | Switch between the orbit view and the plan view, a drawing with room names, areas and dimensions in millimeters |
| T | Switch the plan view between the drawing and the textured model from above |
| H | Show or hide the roofs. The plan view always hides them |
| O | Open or close all doors, the front door included |
| E | Show or hide the electrics in either view: cables, circuits, load, use and price |
| W | Color the walls of the orbit view by type and list the types, or show their textures again. Coloring them also hides the roofs |

The house reloads by itself when its file is saved. If the file has a mistake, the reason and line are logged and the last good house stays.

A chosen texture is saved in the house file at once, and the rest of the file stays as it was. The card shows only textures that the maker of Askersund offers for the part, plus the one in use, as a list or as icons. The − and + buttons change the size of the icons, and a drag of the card's bottom left corner resizes the card. Textures that do not fit scroll inside it. Gable roofs, flat roofs, trim, posts, window frames and doors share one texture each across the house.

The card at the bottom right shows the area of the selected part. Walls leave out their openings and include the gable above them, roofs are measured along the slope with their overhangs, and windows and doors are counted and added up. Trim, which is the edges of gable roofs, and posts have no area.

The same card estimates the price of materials: of the whole house when nothing is selected, and of the selected part otherwise. It follows the geometry and the chosen textures by itself, so standing seam metal replaces the price of the boards or tiles it covers. A wall counts whole, with its layers and both surfaces but without its windows and doors, whichever side is selected. Roofs, windows, doors, trim and posts are added up across the house, like their textures. It also counts the foundation down to its geotextile, a glued beam under each ridge, pipes to each fixture that uses water, and assembly materials by floor area. The heat pump counts with its price in the house file, without its manifold and pipes. Ventilation counts with its unit, ducts, silencers, boxes, valves and hoods. Electrics count with their cables, board, sockets, switches and lights, without the circuits planned for later. It leaves out work, machines, documents, transport, waste, and furniture and bathroom fixtures. Parts without a known price are left out and the card says so.

The card at the bottom left shows the layers of the selected wall or roof from outside to inside, as a section to scale and as a list with their thickness and the cost of each across the whole part. A layer without a known price shows no cost. Hovering a layer in either highlights it in both, and the arrow beside a layer opens its product page in the browser. For gable roofs and for walls with a lining, which face outdoors, it also estimates the U-value with the lower limit method of ISO 6946. Selecting the tiles or the edge of a gable roof shows the same layers. Selecting a flat roof or a slab shows its layers without a U-value, and selecting window frames or the front door shows the parts they are made of. The card appears only for parts that the house file describes.

In the 3D view a selected wall, roof or slab opens up: its layers end in steps from the clicked side to the far one, each as thick as in the house file, with studs, battens, rebar and pipes at their real width and spacing. Membranes are drawn 3 mm thick, as real ones are too thin to see. Hovering a layer there highlights it in the card, and the other way round. A slab is shown alone, without the house and the lawn that cover it. The foundation is selected by its edge under the outer walls.

Roofs and slabs are drawn as thick as their layers together, so a foundation reaches below the lawn, and gable roofs get thicker or thinner with the chosen texture. Gable roofs grow upwards from the ceiling, which keeps the height of the rooms, and flat roofs grow downwards from their top.

A click on the heat pump shows its performance, sizes and connections at the top right, and shows the floor heating inside the foundation: warm pipes in red and cooler ones in blue, from the manifold through each room and back. The floors are hidden and the concrete above the pipes is clear meanwhile. The pipes lie as deep as the `HeatingPipe` layer of the slab, and are drawn thicker than real ones. The loops follow the rooms by themselves, about 0.2 m apart and at most about 100 m long without the way to the room, which is an assumption and not a heating design.

A click on the ventilation unit, or on its hood on the roof, shows how the house gets fresh air. The gable roofs are hidden meanwhile, and each duct has the color of its air: green from outdoors, blue to the rooms, yellow from the rooms and brown to outdoors. The card at the bottom left lists the airflow, ducts and longest duct of each valve. Ducts run above a ceiling at 2.7 m, which the model does not draw, and end in the wall of the living room, which is open up to the roof. The airflows and routes are an assumption and not a ventilation design.

E, or a click on the distribution board or a device, shows the electrics. The gable roofs are hidden meanwhile, and cables have the color of their circuit: lights, sockets, appliances, or planned for later. They are drawn on the walls and thicker than real ones, and go on as cords into the appliances. The cords stay visible without the electrics. The plan view draws the same cables from above, side by side where they really run above each other, and gives each device the number of its circuit in the list. Switching between the views keeps the electrics open. Hovering a circuit in the list shows only its cables in either view, and its numbers on the plan. The card at the top right shows the load of each phase at the busiest moment against the main breaker, the use in a year, the price with an estimate of the work, and the problems found. The card at the bottom left lists the phase, breaker, cable, length and voltage drop of each circuit.

A click on an appliance, such as the fridge, the kitchen counter, the laundry tower, the TV or a pendant lamp, shows only the way of its electricity from the board, with its breaker, cable and load. The heat pump and the ventilation unit show it beside their own cards.

The cable of a circuit is the thinnest that its breaker protects in an insulated wall (method A2 of HD 60364-5-52) and that loses at most 3 % of the voltage for lights and 5 % for the rest. The checks find overloaded circuits, a board or main breaker that is too small, lights and sockets without their own 30 mA protection, and sockets or switches under 0.6 m from a bath or shower. They do not cover every rule of the Latvian LBN 261-15, such as short circuits and earthing. The routes, loads and use are assumptions and not an electrical design, which a certified electrician must make.

The card at the top left shows the house name and total room area. Its controls do the same as P, T, H, O, W and E, and it lists only the controls and mouse gestures that work in the current view.

While the walls are colored by type, a card beside it explains the colors: exterior, load-bearing interior, non-load-bearing interior and outdoor walls. For each type in the house it shows the number of walls in the house file, their thickness and the price of their materials. Walls without a role in the house file keep their textures. The card of a selected wall names its type too.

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
- `src/cutaway.rs`: the layers of the selected part in the 3D view
- `src/wall_role.rs`: colors walls by type, and the card that explains the colors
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
- `src/heat_pump.rs`: the heat pump of the house file, its pipes and the card with its details
- `src/heat_pump_model.rs`: the shapes of the indoor and outdoor unit and their connections
- `src/floor_heating.rs`: the manifold, and the pipe loops of each room
- `src/ventilation.rs`: the ventilation of the house file, the routes of its ducts and the cards with its details
- `src/ventilation_model.rs`: the shapes of the unit, distribution boxes, valves and hoods
- `src/electrics.rs`: the electrics of the house file, their load, use, price and checks, and their cables in the 3D view
- `src/circuit.rs`: circuits with their devices, cable routes, cable sizes and voltage drop
- `src/circuit_hover.rs`: shows only the cables of the circuit under the mouse in a card
- `src/electrics_card.rs`: the cards with the load, use, price and circuits
- `src/electrics_plan.rs`: the symbols, cables and circuit numbers in the plan view
- `src/electrics_model.rs`: the shapes of the distribution board and the devices
- `src/details.rs`: the rows of text that a house file gives for its equipment
- `src/equipment.rs`: metal, plastic and foam pieces such as valves and nuts, merged into one mesh per material
- `src/tube.rs`: pipes with rounded bends
- `src/rounded.rs`: boxes with rounded edges
- `src/placement.rs`: turns a place on the plan into a place in the 3D view
- `src/link.rs`: links in the cards that open in the browser
- `src/hud.rs`: the card over the view, with the house name, controls and mouse hints
- `src/selection.rs`: the part selected by a click, and its blue edges
- `src/picker.rs`: the card that changes the texture of the selected part
- `src/measure.rs`: the card with the area of the selected part and the price
- `src/price.rs`: estimates the price of materials for a part and for the whole house
- `src/layer.rs`: materials, the layers of walls, roofs and slabs, and their U-value
- `src/build_up.rs`: the card that shows the layers of the selected part
- `src/reveal.rs`: shows cards and insides for the selected part, and removes them with the selection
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
        "inner": WallType(role: Partition, thickness: 0.12, layers: [
            Layer(material: "gypsum", thickness: 0.0125),
            Layer(material: "wool", studs: Studs(width: 0.045, spacing: 0.6)),
            Layer(material: "gypsum", thickness: 0.0125),
        ]),
    },

- `fill` is `Wood`, `Board` or `Insulation` with a conductivity in W/(m K), or `Ventilated`, `Membrane` or `HeatingPipe`.
- `role` of a wall type is `Exterior`, `LoadBearing`, `Partition` for an interior wall that carries no load, or `Outdoor` for a wall outdoors on both sides, such as a porch wall.
- Layers run from outside to inside. Membranes and heating pipes have the thickness 0.0.
- One layer may leave out its thickness and takes what the others leave of the wall. Otherwise the layers must add up to the wall's thickness within 2 mm.
- `link` must start with `https://`.
- `price` of a material is `Area(...)`, `Volume(...)` or `Length(...)`, in euros per m², m³ or m. A layer whose material is priced by length needs a `spacing`, the distance between its battens in meters.
- `prices: Prices(...)` holds the other prices in euros: `stud_cubic_meter`, `window_square_meter`, `entrance_door`, `inside_door`, `trim_meter`, `ridge_beam_meter`, `ridge_cap_meter`, `mouse_barrier_meter`, `post_meter`, `fence_meter`, `water_point`, `assembly_square_meter`, and `surface_square_meter: { Plaster: 2.0 }` with one entry per texture. Each one is optional.
- `color: (0.9, 0.9, 0.88)` of a material is its red, green and blue in the layers. Without it the color follows from `fill`.
- A layer with a `spacing` is drawn as bars, as wide as its `width`, or as wide as thick without one. `run` is the direction of its bars or studs: `Upright`, which is the default, `Level` or `Both`. In roofs `Level` is along the ridge, and in slabs along plan `x`.
- `roof_layers: RoofLayers(gable: [...], flat: [...])` lists the layers of the roofs in the same way. `metal: [...]` replaces `gable` when the roof has the `StandingSeam` texture. Each layer needs a thickness, and together they give the thickness of the roof. A roof needs its own `thickness` only when no layers are listed for it.
- `slab_types: { "foundation": SlabType(name: "Foundation", edge_meter: 60, layers: [...]) }` names the slabs, lists the layers of slabs from top to bottom, and the price of their edge in euros per meter. A slab uses one with `type: "foundation"` and is as thick as its layers. A slab without layers needs a `thickness`.
- `window_parts: [Part(name: "...", link: "...")]` lists the parts of windows and front doors.

### Heat pump

`heat_pump: HeatPump(...)` is optional. Its units have the shape of the Panasonic Aquarea T-CAP K 9 kW with a 185 L tank.

- `indoor`, `outdoor` and `manifold` are `Placement(at: (x, y), rotation: 270)`, turned like fixtures. The outdoor unit stands on the lawn.
- `pipes: [Pipe(line: HeatingSupply, corners: [(x, y, height), ...])]` lists the corners between the connections, which are found by themselves. `line` is `HeatingSupply`, `HeatingReturn`, `RefrigerantGas`, `RefrigerantLiquid`, `ColdWater` or `HotWater`. The last two end at their last corner.
- `details: [Details(title: "...", rows: [("Weight", "90 kg")])]` is the text of its card. `name`, `link` and `price` in euros are shown too.

### Ventilation

`ventilation: Ventilation(...)` is optional. Its unit has the shape of the Komfovent Domekt R 350 V, right version.

- `unit` is a `Placement` like those of the heat pump, and `height` is from the floor to the bottom of the unit.
- `outdoor`, `exhaust`, `supply` and `extract` list the corners `(x, y, height)` of the 160 mm ducts after the unit. `outdoor` ends at the outer face of a wall, `exhaust` goes up through the roof from its last corner, and the other two end in the middle of their distribution box.
- `valves: [Valve(room: "...", air: Supply, at: (x, y), cubic_meters_per_hour: 30, ducts: 1)]` places the valves. `air` is `Supply` or `Extract`. `mount: Wall` puts a valve on a wall that runs along plan `x`, instead of the ceiling. Routes from the box to the valves are found by themselves.
- `prices: VentilationPrices(...)` holds `unit`, `main_duct_meter`, `silencer`, `distribution_box`, `duct_meter`, `valve` and `outdoor_hood` in euros. Each one is optional.
- `name`, `link` and `details` are the text of its card, as for the heat pump.

### Electrics

`electrics: Electrics(...)` is optional.

- `main_breaker` is in amperes for each of the three phases. `board: Board(at: (x, y), height: 1.45, modules: 96)` hangs the distribution board on the nearest wall, with `height` at its middle.
- `devices: { "sauna": Device(name: "Sauna", shape: Connection, watts: 6000, peak_share: 0.5, kilowatt_hours_per_year: 700, price: 5) }` lists what can be connected. `peak_share` is the part of its watts that counts at the busiest moment of the house, and 1 when left out. A negative yearly use is electricity it makes. `shape` is `Socket`, `DoubleSocket`, `Switch`, `CeilingLight`, `WallLight`, `SmokeAlarm`, `Connection`, `Wallbox`, or `Concealed` for a lamp that the fixtures already draw.
- `circuits: [Circuit(name: "Sauna", phase: All, breaker: 16, points: [Point(device: "sauna", at: (x, y))])]` connects them. `phase` is `L1`, `L2`, `L3` or `All`. `stage: Later` keeps room on the board and leaves the circuit out of the price and use of today. `leak_protection: MainOnly` leaves out its own 30 mA device, which only fixed appliances may do.
- The cable runs from the board to each point in order, above the ceiling and down the walls. Devices on walls snap to the nearest wall face. `height` replaces the usual height of the shape, and `through: [(x, y, height)]` lists the corners on the way to a point, for rooms without a ceiling and around windows. A corner `(x, y)` without a height is just above the ceiling, at the level of its kind of circuit. `cord: [(x, y, height)]` draws the cord from the wall into the appliance, which is not in the price. The appliance it ends in shows this circuit when clicked.
- `prices: ElectricsPrices(...)` holds euros for the parts, `cable_meter` for each cable such as `"3x2.5"`, `kilowatt_hour`, and `work_point` for the work on each point. Each one is optional.

To connect something new, add a device and a circuit with a point for it. The cable, load, price and checks follow.

## Development

To see code changes without restarting the app, install the Dioxus CLI once. Its version must match `dioxus-devtools` in `Cargo.lock`:

    cargo install dioxus-cli --version 0.7.10 --locked --features disable-telemetry

Then start the app with it:

    touch src/main.rs && dx serve --hot-patch --features hotpatching

Without the `touch`, `dx` 0.7.10 fails with "Missing linker args" when nothing has changed since its last build.

The first start compiles Bevy again and takes about five minutes. Once the window is open, saved changes inside systems and observers appear in it within a few seconds. The house and the card are rebuilt after each change, so edits to their layout, sizes and text show too. Restart after changing a struct's fields, startup code, or which systems and plugins are registered.

`scripts/check.sh` runs every check: formatting, comments, lints and tests. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
