# House 3D

A small, light house planner for macOS, made with Rust and Bevy.

## Run

    cargo run --release

This opens `houses/askersund.ron` on a flat lawn. To change the house or the land, click their names at the top left. The menu shows every file in `houses/`, now Askersund and Māja 80, and every folder in `lands/`. Any house goes with any land.

To start with another house and land, give their paths:

    cargo run --release -- houses/askersund.ron lands/baltezers

Without a land the house stands on a flat lawn.

The first build compiles all of Bevy and takes a few minutes. Later builds are much faster.

## Controls

| Input | Action |
| --- | --- |
| Right-drag | Orbit, or pan in plan view |
| Shift + right-drag, or middle-drag | Pan |
| Scroll | Zoom |
| Click | Select a wall, floor, slab, roof, door or window frame, choose its texture in the panel at the top right, and see its layers in the 3D view. Click the heat pump, its pipes or the manifold, or the ventilation unit, its ducts or roof hood, to see its details. Click the distribution board, a socket, a switch or a light to see the electrics |
| Escape | Deselect the part, or close an open menu. A click elsewhere does the same |
| Tab, then Space or Enter | Move between the controls and use them |
| P | Switch between the orbit view and the plan view, a drawing with room names, areas and dimensions in millimeters |
| T | Switch the plan view between the drawing and the textured model from above |
| H | Show or hide the roofs. The plan view always hides them |
| O | Open or close all doors, the front door included |
| E | Show or hide the electrics in either view: cables, circuits, load, use and price |
| W | Color the walls of the orbit view by type and list the types, or show their textures again. Coloring them also hides the roofs |

The bar at the bottom left holds the compass and, in the 3D view, the clock. Click the time to open its sliders:

| Input | Action |
| --- | --- |
| Drag the upper slider, or click on it | Change the time of day in steps of 5 minutes. ← and → do the same after Tab |
| Drag the lower slider, or click on it | Change the day of the year |
| Play, or K | Run the clock by 10 minutes each second, to see the shadows and the daylight move. K again pauses it |
| Fast forward, or L | Run the clock by an hour each second. L again returns to the normal speed |
| Pause | Stop the clock. It also rests in the plan view |
| Now | Stop the clock and set it to the current date and time |
| Click the compass | Turn the 3D view to the north |

With a land, the 3D view has more controls:

| Input | Action |
| --- | --- |
| G, then left-drag | Move the house. The land is graded again when the house rests |
| Q and R | Turn the house by 5° to the left and right, or by 1° with Shift |
| ↑ and ↓ | Raise or lower the floor by 0.1 m. Auto above the tool bar lets it follow the ground again |
| D, then click | Move the driveway entry to the nearest point where a road touches the parcel, drawn in blue |
| F, then click | Click a tree that is gone in reality to remove it, or empty ground to add a tree of 15 m with a crown of 5 m. To move a tree, remove it and add it elsewhere |
| Z | Undo the last edit of a tree, while editing trees |
| C | Hide or show the trees and bushes to clear, to see the land after the work |
| Escape, or the same key again | Stop moving, choosing or editing |

The house reloads by itself when its file is saved. If the file has a mistake, the reason and line are logged and the last good house stays.

A chosen texture is saved in the house file at once, and the rest of the file stays as it was. The panel shows only textures that the makers of the houses offer for the part, plus the one in use. Gable roofs, flat roofs, trim, posts, window frames and doors share one texture each across the house.

The panel shows the area of the selected part under its name. Walls leave out their openings and include the gable above them, roofs are measured along the slope with their overhangs, and windows and doors are counted and added up. Trim, which is the edges of gable roofs, and posts have no area.

The panel also estimates the price of materials: of the whole house when nothing is selected, and of the selected part otherwise. The Costs tab starts with the total, which includes the price of the land when it is for sale, and its groups open to show their rows. Its last row opens the page of the maker of the house, from `link` in the house file. It follows the geometry and the chosen textures by itself, so standing seam metal replaces the price of the boards or tiles it covers. A wall counts whole, with its layers and both surfaces but without its windows and doors, whichever side is selected. Roofs, windows, doors, trim and posts are added up across the house, like their textures. It also counts the foundation down to its geotextile, a glued beam under each ridge of a house without a ceiling, whose roof stands on trusses instead, pipes to each fixture that uses water, and assembly materials by floor area. The heat pump counts with its price in the house file, without its manifold and pipes. Ventilation counts with its unit, ducts, silencers, boxes, valves and hoods. Electrics count with their cables, board, sockets, switches and lights, without the circuits planned for later. It leaves out work, machines, documents, transport, waste, and furniture and bathroom fixtures. Parts without a known price are left out and the panel says so.

The panel shows the layers of the selected wall or roof from outside to inside, as a section to scale and as a list with their thickness and the cost of each across the whole part. A layer without a known price shows no cost. Hovering a layer in either highlights it in both, and the arrow beside a layer opens its product page in the browser. For gable roofs and for walls with a lining, which face outdoors, it also estimates the U-value with the lower limit method of ISO 6946. Selecting the tiles or the edge of a gable roof shows the same layers. Selecting a flat roof or a slab shows its layers without a U-value, and selecting window frames or the front door shows the parts they are made of. The layers appear only for parts that the house file describes.

In the 3D view a selected wall, roof or slab opens up: its layers end in steps from the clicked side to the far one, each as thick as in the house file, with studs, battens, rebar and pipes at their real width and spacing. Membranes are drawn 3 mm thick, as real ones are too thin to see. Hovering a layer there highlights it in the panel, and the other way round. A slab is shown alone, without the house and the lawn that cover it. The foundation is selected by its edge under the outer walls.

Roofs and slabs are drawn as thick as their layers together, so a foundation reaches below the lawn, and gable roofs get thicker or thinner with the chosen texture. Gable roofs grow upwards from the ceiling, which keeps the height of the rooms, and flat roofs grow downwards from their top.

A click on the heat pump shows its performance, sizes and connections at the top right, and shows the floor heating inside the foundation: warm pipes in red and cooler ones in blue, from the manifold through each room and back. The floors are hidden and the concrete above the pipes is clear meanwhile. The pipes lie as deep as the `HeatingPipe` layer of the slab, and are drawn thicker than real ones. The loops follow the rooms by themselves, about 0.2 m apart and at most about 100 m long without the way to the room, which is an assumption and not a heating design.

A click on the ventilation unit, or on its hood on the roof, shows how the house gets fresh air. The gable roofs are hidden meanwhile, and each duct has the color of its air: green from outdoors, blue to the rooms, yellow from the rooms and brown to outdoors. The Rooms tab lists the airflow, ducts and longest duct of each valve. Ducts run above a ceiling at 2.7 m. In Askersund the model does not draw it, and the ducts end in the wall of the living room, which is open up to the roof. The airflows and routes are an assumption and not a ventilation design.

E, or a click on the distribution board or a device, shows the electrics. The gable roofs are hidden meanwhile, and cables have the color of their circuit: lights, sockets, appliances, or planned for later. They are drawn on the walls and thicker than real ones, and go on as cords into the appliances. The cords stay visible without the electrics. The plan view draws the same cables from above, side by side where they really run above each other, and gives each device the number of its circuit in the list. Switching between the views keeps the electrics open. Hovering a circuit in the list shows only its cables in either view, and its numbers on the plan. The Summary tab shows the load of each phase at the busiest moment against the main breaker, the use in a year, the price with an estimate of the work, and the problems found. The Circuits tab lists the phase, breaker, cable, length and voltage drop of each circuit.

A click on an appliance, such as the fridge, the kitchen counter, the laundry tower, the TV or a pendant lamp, shows only the way of its electricity from the board, with its breaker, cable and load. The heat pump and the ventilation unit show it below their own details.

The cable of a circuit is the thinnest that its breaker protects in an insulated wall (method A2 of HD 60364-5-52) and that loses at most 3 % of the voltage for lights and 5 % for the rest. The checks find overloaded circuits, a board or main breaker that is too small, lights and sockets without their own 30 mA protection, and sockets or switches under 0.6 m from a bath or shower. They do not cover every rule of the Latvian LBN 261-15, such as short circuits and earthing. The routes, loads and use are assumptions and not an electrical design, which a certified electrician must make.

The bar at the top left shows the names of the house and the land, the 3D and Plan tabs, and the Show menu, whose switches do the same as H, O, W, E, T and C. The menu lists only what works in the current view. The ? button at the bottom right lists the mouse gestures and keys. The button at the top of the panel closes it, which leaves only the total.

While the walls are colored by type, the panel explains the colors: exterior, load-bearing interior, non-load-bearing interior and outdoor walls. For each type in the house it shows the number of walls in the house file, their thickness and the price of their materials. Walls without a role in the house file keep their textures. The panel of a selected wall names its type too.

## Sun, moon and night

The sun and the moon stand where they really are at the date and time of the clock, so the shadows show which rooms and which parts of the garden get sun. The app starts on 21 June at 16:00. The clock shows Latvian time, with summer time. With a land, the place comes from its survey and north follows the turn of the house. Without one, the house stands in Riga with the top of its plan to the north.

The compass shows north, and a yellow and a blue dot for the directions of the sun and the moon while they are above the horizon. The clock menu gives the direction and height of the sun.

From sunset to sunrise the lights in the `electrics` of the house file are on, without those planned for later. A house without electrics stays dark. The plan view always has the same daylight.

- Trees, slopes and the neighboring houses on the land cast shadows. Everything beyond it is a flat horizon.
- The sun and the moon are drawn about three times as large as they look in reality. Moonlight and lamps are much stronger than real ones beside daylight, so this does not show how well a room is lit.

## Land

The land shows the ground, trees and bushes of a laser scan, the parcel boundary in red, the roads, and the neighboring houses as gray blocks. North is at the top of the house plan until the house is turned. The plan view shows only the house.

The ground is graded around the house: level up to 1 m from it, then with banks that rise or fall 1 m over 2 m. A driveway 3.5 m wide runs from the road to the house with an even slope. The floor follows the mean height of the ground under the house until it is raised or lowered.

The tool bar at the bottom holds one tool at a time: Select, Move house, Driveway and Trees. The options of the tool in use appear above it. The Land tab of the panel, which opens with a tool, shows the parcel number, the distance from the walls to the boundary, the plants to clear, the soil to dig and to fill, and the length and slope of the driveway. It warns when any part of the house, its terrace or its paving crosses the boundary. The area of the parcel is in the menu at the top left.

Trees on the parcel have a color. Red ones must go, because their trunk is within 3 m of the house or the driveway. Orange ones are at risk, because the work reaches their roots, which are taken to be as wide as the crown. The others keep their natural colors and stay. The panel counts only trees and bushes on the parcel.

Each land has a folder in `lands/`. `survey.ron` holds the open data and `site.ron` holds your decisions: the place of the house, the driveway entry and the edited trees. The app writes `site.ron` after each change, and a new import does not touch it. To start over, delete it.

If the land is for sale, write `offer.ron` in the same folder by hand, as in `lands/baltezers/offer.ron`: the link to the advertisement, the price in euros, the day it was updated, and any details. The Listing tab then shows the price and the details, and its arrow opens the advertisement. The app does not follow later changes of the advertisement.

### Import another plot

Find the 11-digit cadastral number of the land parcel, for example on [kadastrs.lv](https://www.kadastrs.lv/), and choose a folder name:

    cargo run --release --bin import_land -- 80440130409 baltezers

This works for plots in Latvia. It downloads the parcels and buildings of the municipality, the laser scan around the plot and the roads, and writes `lands/baltezers/survey.ron`. The downloads stay in `target/land-cache`. Delete that folder to get newer data.

### Limits

- The ground and plants are as old as the scan, and the Land tab shows its year. For Baltezers it is 2015, so trees have grown, fallen or been felled since. If the plot lies on scans of several years, it is the oldest.
- The import reads one municipality. Near its border, houses and road parcels on the other side are missing, and the import says so.
- Where no scan is published, as at the sea, the ground is a guess without plants, and the import says so.
- Trees are estimated from the shape of their crowns. Crowns that touch can count as one tree, wide crowns as two, and small trees under tall ones are missed. Count the trees on site before planning to fell them.
- The height, the width of the crown and the height where it starts are measured for each tree, but the species is a guess from that shape: a tall bare trunk makes a pine, a slender crown a spruce, a wide one a birch, and a low wide one a young broadleaf tree.
- Bushes are square meters with low plants, and may include fences.
- This is not a surveyor's plan. The boundary and heights are not precise enough to build by, and the scan knows nothing about pipes, cables, protection zones or building rules.
- Private streets are ordinary land in the cadastre. A neighboring parcel counts as a street when a road from OpenStreetMap covers more than 15 % of it, so check the blue line on site.
- A road beside the parcel is not a permit to connect a driveway to it. The owner of the road decides about that.
- The soil leaves out the pit of the foundation and topsoil. The driveway does not avoid trees, and its slope is not checked.
- Road widths are mostly typical values, and buildings missing in the scan are drawn 4 m high.

Parcels and buildings are open data of the State Land Service of Latvia (CC BY 4.0), the scan is from the Latvian Geospatial Information Agency (CC0), and roads are © OpenStreetMap contributors (ODbL). Links are in `assets/CREDITS.md`.

## Code

Each folder in `src` holds one area, and the file with the same name beside it combines its plugins.

### Start

- `src/main.rs`: window and app setup
- `src/files.rs`: reads, lists and replaces files, with the storage of the platform
- `src/files/disk.rs`: the files on the disk of the Mac
- `src/files/replace.rs`: replaces a file as a whole, so a crash cannot leave half of it
- `src/files/bundle.rs`: the houses and lands compiled into the web version, with changes kept in memory
- `src/code_reload.rs`: rebuilds the house and the bars after a code change, only with the `hotpatching` feature

### `src/house/`, the parts of the house

- `src/house.rs`: house files, shared values, loading and reload
- `src/house/watcher.rs`: notices when the house file is saved, only on macOS
- `src/house/wall.rs`: wall block, split around its openings
- `src/house/opening.rs`: windows with frames, doors and gaps
- `src/house/door.rs`: opens and closes all doors, with the animation
- `src/house/slab.rs`: floor slabs, terraces and steps
- `src/house/room.rs`: rooms, their floors and areas
- `src/house/roof.rs`: gable and flat roofs, level ceilings, and the walls raised under them
- `src/house/post.rs`: posts
- `src/house/fence.rs`: terrace fences
- `src/house/fixture.rs`: furniture, kitchen, bathroom and technical fixtures, built from boxes or glTF models
- `src/house/layer.rs`: materials, the layers of walls, roofs and slabs, and their U-value
- `src/house/panel.rs`: the flat faces of a part, cut into steps that show its layers
- `src/house/price.rs`: estimates the price of materials for a part and for the whole house
- `src/house/paintable.rs`: parts that can be selected, and the textures that suit them
- `src/house/repaint.rs`: writes a new texture into the text of a house file, and keeps the rest of the file as it is

### `src/installations/`, what runs through the house

- `src/installations/heat_pump.rs`: the heat pump of the house file, and its pipes
- `src/installations/heat_pump_model.rs`: the shapes of the indoor and outdoor unit and their connections
- `src/installations/floor_heating.rs`: the manifold, and the pipe loops of each room
- `src/installations/ventilation.rs`: the ventilation of the house file, and the routes of its ducts
- `src/installations/ventilation_model.rs`: the shapes of the unit, distribution boxes, valves and hoods
- `src/installations/electrics.rs`: the electrics of the house file, their load, use, price and checks, and their cables in the 3D view
- `src/installations/electrics_model.rs`: the shapes of the distribution board and the devices
- `src/installations/heat_pump_panel.rs`, `ventilation_panel.rs`, `electrics_panel.rs`, `circuits_panel.rs`: their pages in the panel
- `src/installations/electricity_path.rs`: the way of the electricity to the selected appliance or unit
- `src/installations/installation_page.rs`: the title and price that these pages share
- `src/installations/electrics_plan.rs`: the symbols, cables and circuit numbers in the plan view
- `src/installations/circuit.rs`: circuits with their devices, cable routes, cable sizes and voltage drop
- `src/installations/circuit_hover.rs`: shows only the cables of the circuit under the mouse in the panel
- `src/installations/equipment.rs`: metal, plastic and foam pieces such as valves and nuts, merged into one mesh per material

### `src/land/`, everything around the house

- `src/land.rs`: opens a land and holds its survey, parcel and ground
- `src/land/survey.rs`: the format of `survey.ron`, shared by the app and the importer
- `src/land/site.rs`: the place of the house on the land, moving it, and `site.ron`
- `src/land/parcel.rs`: the shape of the parcel, which may have holes
- `src/land/grading.rs`: heights of the ground, banks around the house and driveway, and the soil moved
- `src/land/terrain.rs`: shapes and draws the ground, draws the boundary, and moves the land under the house
- `src/land/road.rs`: roads and the driveway
- `src/land/neighbor.rs`: the neighboring houses
- `src/land/tree.rs`: trees and bushes, and which of them must go
- `src/land/tree_model.rs`: guesses the species of a tree from its shape, and grows its model
- `src/land/foliage.rs`: paints the twigs and bark for the tree models
- `src/land/scene.rs`: the flat lawn of a house without a land
- `src/land/edit.rs`: clicks that choose the driveway entry and edit trees
- `src/land/toolbar.rs`: the tool bar, with one tool at a time
- `src/land/tool_options.rs`: the options of the tool in use, above the tool bar
- `src/land/facts.rs`: the Land tab of the panel
- `src/land/tree_bar.rs`: the bar with the trees to remove, at risk and to keep
- `src/land/listing.rs`: the Listing tab of the panel
- `src/land/offer.rs`: reads `offer.ron`, the price and link of a land for sale

### `src/sky/`, sun, moon and night

- `src/sky.rs`: the directions of the sun, the moon and north in the 3D view
- `src/sky/clock.rs`: the date and time in Latvia
- `src/sky/orbits.rs`: where the sun and the moon stand at a time and place
- `src/sky/daylight.rs`: sunlight, moonlight, the color of the sky and shadows
- `src/sky/bodies.rs`: draws the sun and the moon with its phase
- `src/sky/lamps.rs`: turns on the lights of the house at night
- `src/sky/compass.rs`: the compass
- `src/sky/clock_bar.rs`: the bar with the compass, playback and time
- `src/sky/clock_menu.rs`: the sliders that open from the time
- `src/sky/clock_text.rs`: the texts of the time, the date and the sun

### `src/inspect/`, looking into a selected part

- `src/inspect/selection.rs`: what a click does, the selected part and its blue edges
- `src/inspect/reveal.rs`: shows the insides of the selected part, and removes them with the selection
- `src/inspect/cutaway.rs`: the layers of the selected part in the 3D view
- `src/inspect/build_up.rs`: the layers of the selected part
- `src/inspect/measure.rs`: the name, area and price of the selected part
- `src/inspect/costs.rs`: the total price and the Costs tab
- `src/inspect/picker.rs`: the choice of texture of the selected part
- `src/inspect/wall_role.rs`: colors walls by type
- `src/inspect/wall_legend.rs`: explains these colors in the panel

### The rest

- `src/plan.rs`: the plan view, a flat black and white drawing made from the same house
- `src/panel.rs`: the panel at the top right, which the other areas fill with their pages
- `src/hud.rs`: the bar at the top left and the help button
- `src/hud/project.rs`: the menu that opens another house or land
- `src/hud/choice.rs`: the houses and lands to choose from
- `src/hud/view_tabs.rs`: the 3D and Plan tabs
- `src/hud/show_menu.rs`: the switches of the Show menu
- `src/hud/help.rs`: the mouse gestures and keys
- `src/view/camera.rs`: orbit and plan cameras, and the style of the plan
- `src/view/layers.rs`: render layers, and the surroundings that hide while a slab is open
- `src/surfaces/surface.rs`: textured materials that all parts share
- `src/surfaces/mipmap.rs`: smaller texture copies, so distant patterns do not shimmer
- `src/surfaces/loading.rs`: redraws until textures and models are loaded
- `src/ui/widget.rs`: colors, font, switches and tabs in the style of [shadcn/ui](https://ui.shadcn.com/)
- `src/ui/tabs.rs`, `popover.rs`, `tooltip.rs`, `collapsible.rs`, `icon.rs`: the parts of the interface that need their own behavior
- `src/ui/link.rs`: links in the panel that open in the browser
- `src/ui/details.rs`: the rows of text that a house file gives for its equipment
- `src/geometry/polygon.rs`: polygon math, shared by the app and the importer
- `src/geometry/projection.rs`: turns places in the Latvian grid into latitude and longitude, shared by the app and the importer
- `src/geometry/outline.rs`: simple polygons, their area and meshes
- `src/geometry/mesh.rs`: triangle meshes from rows of points
- `src/geometry/placement.rs`: turns a place on the plan into a place in the 3D view
- `src/geometry/tube.rs`: pipes with rounded bends
- `src/geometry/rounded.rs`: boxes with rounded edges
- `src/bin/import_land/`: a separate program that makes `survey.ron` from open data
### Other folders

- `assets/`: textures and models, all CC0, and the Geist font under the OFL. Sources are in `assets/CREDITS.md`
- `web/`: the page around the web version, with its loading and error messages
- `lands/`: one folder per land, with `survey.ron` from open data `site.ron` with your decisions and `offer.ron` with the price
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
- `details: [Details(title: "...", rows: [("Weight", "90 kg")])]` is the text of its page in the panel. `name`, `link` and `price` in euros are shown too.

### Ventilation

`ventilation: Ventilation(...)` is optional. Its unit has the shape of the Komfovent Domekt R 350 V, right version.

- `unit` is a `Placement` like those of the heat pump, and `height` is from the floor to the bottom of the unit.
- `outdoor`, `exhaust`, `supply` and `extract` list the corners `(x, y, height)` of the 160 mm ducts after the unit. `outdoor` ends at the outer face of a wall, `exhaust` goes up through the roof from its last corner, and the other two end in the middle of their distribution box.
- `valves: [Valve(room: "...", air: Supply, at: (x, y), cubic_meters_per_hour: 30, ducts: 1)]` places the valves. `air` is `Supply` or `Extract`. `mount: Wall` puts a valve on a wall that runs along plan `x`, instead of the ceiling. Routes from the box to the valves are found by themselves.
- `prices: VentilationPrices(...)` holds `unit`, `main_duct_meter`, `silencer`, `distribution_box`, `duct_meter`, `valve` and `outdoor_hood` in euros. Each one is optional.
- `name`, `link` and `details` are the text of its page in the panel, as for the heat pump.

### Electrics

`electrics: Electrics(...)` is optional.

- `main_breaker` is in amperes for each of the three phases. `board: Board(at: (x, y), height: 1.45, modules: 96)` hangs the distribution board on the nearest wall, with `height` at its middle.
- `devices: { "sauna": Device(name: "Sauna", shape: Connection, watts: 6000, peak_share: 0.5, kilowatt_hours_per_year: 700, price: 5) }` lists what can be connected. `peak_share` is the part of its watts that counts at the busiest moment of the house, and 1 when left out. A negative yearly use is electricity it makes. `shape` is `Socket`, `DoubleSocket`, `Switch`, `CeilingLight`, `WallLight`, `SmokeAlarm`, `Connection`, `Wallbox`, or `Concealed` for a lamp that the fixtures already draw.
- `circuits: [Circuit(name: "Sauna", phase: All, breaker: 16, points: [Point(device: "sauna", at: (x, y))])]` connects them. `phase` is `L1`, `L2`, `L3` or `All`. `stage: Later` keeps room on the board and leaves the circuit out of the price and use of today. `leak_protection: MainOnly` leaves out its own 30 mA device, which only fixed appliances may do.
- The cable runs from the board to each point in order, above the ceiling and down the walls. Devices on walls snap to the nearest wall face. `height` replaces the usual height of the shape, and `through: [(x, y, height)]` lists the corners on the way to a point, for rooms without a ceiling and around windows. A corner `(x, y)` without a height is just above the ceiling, at the level of its kind of circuit. `cord: [(x, y, height)]` draws the cord from the wall into the appliance, which is not in the price. The appliance it ends in shows this circuit when clicked.
- `prices: ElectricsPrices(...)` holds euros for the parts, `cable_meter` for each cable such as `"3x2.5"`, `kilowatt_hour`, and `work_point` for the work on each point. Each one is optional.

To connect something new, add a device and a circuit with a point for it. The cable, load, price and checks follow.

## Web version

The same app runs in the browser at [house.balcers.cloud](https://house.balcers.cloud). It needs a browser with WebGPU.

Build it with the [Bevy CLI](https://github.com/TheBevyFlock/bevy_cli) 0.1.0-alpha.2, `wasm-opt` from Binaryen, and the version of `wasm-bindgen` in `Cargo.lock`:

    scripts/web.sh

The page is then in `target/bevy_web/web-release/house-3d`. To open it at http://localhost:8000:

    python3 -m http.server 8000 --bind 127.0.0.1 --directory target/bevy_web/web-release/house-3d

The `Dockerfile` puts the finished page into an nginx image, so run `scripts/web.sh` first:

    docker build --platform linux/arm64 -t house-3d .

`.github/workflows/web-image.yml` does both after each push to `main` and publishes the image as `ghcr.io/<owner>/house-3d:edge`.

In Coolify, add the image as a Docker Image resource:

- Domain `https://house.balcers.cloud`, exposed port 8080, and no port mapping.
- A Docker network of its own as the destination, so that it cannot reach other apps.
- A memory limit of 64 MB, in the resource limits.
- Custom Docker options: `--read-only --tmpfs /tmp --cap-drop=ALL --security-opt=no-new-privileges:true`

If the image is private, sign in to `ghcr.io` on the server first. To update, deploy again.

### Limits of the web version

- Changed textures, trees and places of the house last until the page is reloaded.
- It shows the houses and lands that were in the folders when it was built. Files are not watched.
- It needs a mouse and a keyboard, and downloads up to 30 MB of textures and models besides the app.

## Development

To see code changes without restarting the app, install the Dioxus CLI once. Its version must match `dioxus-devtools` in `Cargo.lock`:

    cargo install dioxus-cli --version 0.7.10 --locked --features disable-telemetry

Then start the app with it:

    touch src/main.rs && dx serve --hot-patch --features hotpatching

To open the house on a land, pass both paths, because `dx` starts the app without them:

    touch src/main.rs && dx serve --hot-patch --features hotpatching --args "houses/askersund.ron lands/baltezers"

Without the `touch`, `dx` 0.7.10 fails with "Missing linker args" when nothing has changed since its last build.

The first start compiles Bevy again and takes about five minutes. Once the window is open, saved changes inside systems and observers appear in it within a few seconds. The house and the bars are rebuilt after each change, so edits to their layout, sizes and text show too. Restart after changing a struct's fields, startup code, or which systems and plugins are registered.

`scripts/check.sh` runs every check: formatting, comments, lints and tests. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
