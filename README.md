# House 3D

A small, light house planner for macOS and the browser, made with Rust and Bevy.

Try it at [house.balcers.cloud](https://house.balcers.cloud), in a browser with WebGPU. Edits there last until the page is reloaded. See [Web version](#web-version) for its limits and how to build it.

## Run on macOS

    cargo run --release

This opens `houses/askersund.ron` on a flat lawn. To change the house or the land, click their names at the top left. The menu shows every file in `houses/` and every folder in `lands/`. Any house goes with any land.

To start with another house and land, give their paths:

    cargo run --release -- houses/askersund.ron lands/baltezers

The first build compiles all of Bevy and takes a few minutes.

## Controls

| Input | Action |
| --- | --- |
| Drag, middle-drag, or Shift + right-drag | Pan |
| Right-drag | Turn the 3D view around the point under the cursor, or pan the plan view |
| Scroll, or pinch | Zoom to the point under the cursor, and on through walls, windows and roofs into the rooms |
| Double-click | Fly to the point under the cursor, up to 6 m from it |
| A | Show the whole house, beside the open panel. The button beside the compass does the same |
| Rest the mouse on a part | Show a hand if a click selects the part |
| Click | Select a wall, floor, slab, roof, door or window frame, choose its texture in the panel at the top right, and see its layers, area and price. Click the heat pump, its pipes or the manifold, or the ventilation unit, its ducts or roof hood, to see its details. Click the water meter, the manifolds of the water or the vent of the sewage pipes to see the water and sewage pipes. Click the distribution board, a socket, a switch or a light to see the electrics. Click a fixture with water or an appliance, such as a sink or the washing machine, to see only its own pipes and cables, with the sewage collectors and the water main. What you click of an installation also turns on its pipes, ducts or cables, which then stay on. While any of them is on, the house in the orbit view turns see-through, so that every pipe, duct and cable shows at its true depth. The part you selected keeps its look, and so do the terrace, the driveway and the carport |
| Rest the mouse on a row of a circuit or of the pipes of a fixture | Show that run strongly and all others faintly. In the plan view and the front view of a wall the others disappear, except the sewage collectors and the water main. The rows are in the tab Circuits of the electrics, in the tab Fixtures of the water, and on the page of an appliance or a fixture |
| Click such a row | Keep that run shown after the mouse leaves. Click it again to show all runs as before. It also ends when you switch an installation on or off, click another fixture with pipes or cables, or open another house or land |
| Front view, on the page of a wall | Show that side of the wall straight from the front, as a drawing with its openings, sockets, switches, wall lights, the distribution board and the cabinet of the water manifolds. Each has its height above the finished floor beside it and its distance from the nearest corner below the wall, in millimeters. E adds the cables and the devices of later, and U the pipes and the places of the taps, as far as they run in the wall or up to 0.15 m in front of this side. Drag, scroll, double-click and A work as in the plan view. P, the tab 3D or Escape returns to the house as you saw it before |
| Escape | Deselect the part, or close an open menu. A click elsewhere does the same. Pipes, ducts and cables that are on stay on, and so does a run that you keep shown. A second Escape shows all runs again |
| Tab, then Space or Enter | Move between the controls and use them |
| P | Switch between the orbit view and the plan view, a drawing with room names, areas and dimensions in millimeters. Of the installations, the plan shows the electrics and the water. Heating and ventilation show again in the orbit view |
| T | Switch the plan view between the drawing and the textured model from above |
| Cmd + Z or Ctrl + Z | Undo the last edit: a chosen texture, or a change of the land such as a move of the house, the driveway or a tree. The Undo button at the top does the same, and is there only while there is something to undo. One drag, one press of a key or one click is one edit. The newest 100 edits are kept until another house or land is opened. An edit cannot be redone. A texture that has changed in the house file since is left alone |
| H | Show or hide the roofs. The plan view always hides them. H, O, P and T deselect a wall or another part of the house, but keep the page of an installation open |
| M | Show or hide debug info: a chart of how long frames take, how many meshes are drawn and which shadow maps are in use. The chart ends at 33 ms, and longer frames have a white tip. An idle app draws no frames, so few frames in the last second are normal |
| O | Open or close all doors, the front door included |
| E | Show or hide the electrics in every view: cables, circuits, load, use and price. Only E, or its switch in the menu Show, hides them again |
| U | Show or hide the water and sewage pipes in every view: routes, checks and price. On the plan and the front view of a wall, cold water is blue, hot water red, sewage brown and its vent violet. A dot marks where a pipe rises, and a number beside a sewage pipe is its size in millimeters. Only U, or its switch in the menu Show, hides them again |
| Show, then Heating or Ventilation | Show or hide the heating pipes or the air ducts of the 3D view. All installations can be shown at the same time |
| W | Color the walls of the orbit view by type and list the types, or show their textures again. Coloring them also hides the roofs |

The bar at the bottom left holds the compass, the button for the whole house and, in the 3D view, the clock. Click the time to open its sliders:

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
| G, then drag | Move the house. Shift + drag still pans, and right-drag turns. The land is graded again when the house rests |
| G, then Q or R | Turn the house by 5° to the left or right, or by 1° with Shift. Without the tool Move house these keys do nothing |
| G, then ↑ or ↓ | Raise or lower the floor by 0.1 m. Auto above the tool bar lets it follow the ground again |
| D, then click | Move the driveway entry to the nearest point where a road touches the parcel, drawn in blue |
| F, then click | Click a tree that is gone in reality to remove it, or empty ground to add a tree of 15 m with a crown of 5 m. To move a tree, remove it and add it elsewhere |
| C | Hide or show the trees and bushes to clear, to see the land after the work |
| Z | The same as Cmd + Z, while editing trees |
| Escape, or the same key again | Stop moving, choosing or editing |

On macOS the house reloads by itself when its file is saved. If the file has a mistake, the reason and line are logged and the last good house stays. A chosen texture is written to the house file at once. The web version keeps it only until the page is reloaded.

## Estimates

All numbers are estimates to compare choices, not a design to build by.

- **Price:** materials only. It leaves out work, machines, documents, transport, waste, furniture and bathroom fixtures, except that the electrics page adds an estimate of its work. Parts without a known price are left out and the panel says so. The total includes the land when it is for sale.
- **Area:** walls leave out their openings and include the gable above them. Roofs are measured along the slope with their overhangs.
- **U-value:** the lower limit method of ISO 6946, for gable roofs and walls with a lining.
- **Floor heating and ventilation:** the pipe loops, duct routes and airflows are assumptions, not a design. The loops are found by themselves: all lie at one level without crossing, and none is longer than 100 m. Leads to other rooms warm part of a floor too, and the panel of the heat pump names each room where pipes miss more than half of the floor. The heat that a room needs is not calculated.
- **Water and sewage:** the routes are found by themselves and are not a design. The wait for hot water counts all cold water from the tank to the tap: the pipe from the tank, the way to the manifold and along it, and the pipe of the fixture. The flow is the hot water flow of LBN 221-15 for each fixture: 0.18 L/s for a bathtub and 0.09 L/s for a shower or a sink. The checks cover only the wait for hot water and the end of the vent in the Latvian LBN 221-15. Water pipes go up inside inner walls. At outer walls they stay in front of the wall, where they cannot freeze. Point 241.1 of LBN 221-15 forbids sewage pipes in the floor of living rooms. In both houses they lie in the ground below the floor, in the stones and sand under the insulation, which point 239.2 lists separately as pipes below the floor. The designer should confirm that this is allowed. Heating loops keep 0.05 m away from pipes that come up through the floor. All windows count as ones that open.
- **Electrics:** each cable is the thinnest that its breaker protects in an insulated wall (method A2 of HD 60364-5-52) and that loses at most 3 % of the voltage for lights and 5 % for the rest. The checks do not cover every rule of the Latvian LBN 261-15, such as short circuits and earthing. A certified electrician must make the real design.

Pipes, cables and membranes are drawn thicker than real ones, so that they can be seen. A pipe, duct or cable that is on gets paler with each wall in front of it. Where the ground or another solid thing hides it, a light tint of the same color still shows its way.

## Sun, moon and night

The sun and the moon stand where they really are at the date and time of the clock, so the shadows show which rooms and which parts of the garden get sun. The app starts on 21 June at 16:00. The clock shows Latvian time, with summer time. With a land, the place comes from its survey and north follows the turn of the house. Without one, the house stands in Riga with the top of its plan to the north.

From sunset to sunrise the lights in the `electrics` of the house file are on, without those planned for later. A house without electrics stays dark. The plan view always has the same daylight.

- Under a roof, rooms get less light from the sky than the garden does, and their corners and the gaps below furniture are darker. This fades out from about 12 m away, so it costs nothing in a view of the whole house. In the browser only the corners are darker, as WebGPU cannot give rooms their own light yet.
- Trees, slopes and the neighboring houses on the land cast shadows. Everything beyond it is a flat horizon.
- The sun and the moon are drawn about three times as large as they look in reality. Moonlight and lamps are much stronger than real ones beside daylight, so this does not show how well a room is lit.

## Land

The land shows the ground, trees and bushes of a laser scan, the parcel boundary in red, the roads, and the neighboring houses as gray blocks. North is at the top of the house plan until the house is turned. The plan view shows only the house.

The ground is graded around the house: level up to 1 m from it, then with banks that rise or fall 1 m over 2 m. A driveway 3.5 m wide runs from the road to the house with an even slope. The floor follows the mean height of the ground under the house until it is raised or lowered.

Trees on the parcel have a color. Red ones must go, because their trunk is within 3 m of the house or the driveway. Orange ones are at risk, because the work reaches their roots, which are taken to be as wide as the crown. The others keep their natural colors and stay. The panel counts only trees and bushes on the parcel.

Each land has a folder in `lands/`. `survey.ron` holds the open data and `site.ron` holds your decisions: the place of the house, the driveway entry and the edited trees. On macOS the app writes `site.ron` after each change, and a new import does not touch it. To start over, delete it.

If the land is for sale, write `offer.ron` in the same folder by hand, as in `lands/baltezers/offer.ron`: the link to the advertisement, the price in euros, the day it was updated, and any details. The Listing tab then shows the price and the details, and its arrow opens the advertisement. The app does not follow later changes of the advertisement.

### Water and sewage outside

`utilities.ron` in the same folder says where water comes from and where sewage goes. Write it by hand, as in `lands/baltezers/utilities.ron` for a street and `lands/turaida/utilities.ron` for an own well and treatment plant:

- `water` is a `Street` with its operator and price per m³, or a `Well` with its depth and the range of prices per meter.
- `sewage` is a `Street` with its operator, price per m³ and the depth of the sewer, or a `TreatmentPlant` with its price, its deepest inlet and the size of the infiltration field.
- `at: Some((x, y))` in a `Street` is the real place of the connection in meters from the middle of the parcel. Without it, the pipes go to the nearest edge of the street.

Press U to see the pipes as bands on the ground, blue for water and brown for sewage. Press it again to hide them. The Outside tab shows their length, depth, fall and cost, and warns about problems, such as sewage that needs a pump. The app places the pipes, well, plant and field again when the house rests. It keeps the well, plant and field on the parcel and away from the house, the driveway and streams, with the well at least 30 m from the field.

### Import another plot

Find the 11-digit cadastral number of the land parcel, for example on [kadastrs.lv](https://www.kadastrs.lv/), and choose a folder name:

    cargo run --release --bin import_land -- 80440130409 baltezers

This works for plots in Latvia. It downloads the parcels and buildings of the municipality, the laser scan around the plot and the roads, and writes `lands/baltezers/survey.ron`. The downloads stay in `target/land-cache`. Delete that folder to get newer data.

Streets that OpenStreetMap has only as planned or under construction are left out, and the import names them. If some of them exist in reality, add their names:

    cargo run --release --bin import_land -- 80960041136 dzidrinas "Upeņu iela" "Vīnogu iela" "Brūkleņu iela"

### Limits

- The ground and plants are as old as the scan, and the Land tab shows its year. For Baltezers and Dzidriņas it is 2015, so trees have grown, fallen or been felled since. In Dzidriņas the streets, the pond between them and the first new houses came later too, so only the streets are drawn. If the plot lies on scans of several years, it is the oldest.
- The import reads one municipality. Near its border, houses and road parcels on the other side are missing, and the import says so.
- Where no scan is published, as at the sea, the ground is a guess without plants, and the import says so.
- Trees are estimated from the shape of their crowns. Crowns that touch can count as one tree, wide crowns as two, and small trees under tall ones are missed. Count the trees on site before planning to fell them.
- The height, the width of the crown and the height where it starts are measured for each tree, but the species is a guess from that shape: a tall bare trunk makes a pine, a slender crown a spruce, a wide one a birch, and a low wide one a young broadleaf tree.
- Bushes are square meters with low plants, and may include fences.
- This is not a surveyor's plan. The boundary and heights are not precise enough to build by, and the scan knows nothing about pipes, cables, protection zones or building rules.
- Private streets are ordinary land in the cadastre. A neighboring parcel counts as a street when a road from OpenStreetMap covers more than 15 % of it, so check the blue line on site.
- A road beside the parcel is not a permit to connect a driveway to it. The owner of the road decides about that.
- The pipes outside are a sketch, not a design. They avoid the house, but not trees, terraces, cables or other pipes, and nobody has tested the soil. Terraces and roofs hide the bands on the ground. The frost depth, the use of water and the 30 m between well and field are assumptions. By law a private well needs no protection zone only if no sewage soaks in near it, and the app does not check wells of the neighbors. The costs leave out digging, pipes, pumps and connection fees.
- The soil leaves out the pit of the foundation and topsoil. The driveway does not avoid trees, and its slope is not checked.
- Road widths are mostly typical values, and buildings missing in the scan are drawn 4 m high.

Parcels and buildings are open data of the State Land Service of Latvia (CC BY 4.0), the scan is from the Latvian Geospatial Information Agency (CC0), and roads are © OpenStreetMap contributors (ODbL). Links are in `assets/CREDITS.md`.

## Code

Each folder in `src` holds one area, and the file with the same name beside it, if any, combines its plugins. `src/bin/import_land/` is a separate program that makes `survey.ron` from open data.

- `assets/`: textures and models, all CC0, and the Geist font under the OFL. Sources are in `assets/CREDITS.md`
- `web/`: the page around the web version
- `lands/`: one folder per land
- `houses/`: one file per house

## House files

Coordinates are meters on the plan: `x` to the right, `y` down the drawing. An opening's `at` is its distance from the start of its wall.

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
- `prices: Prices(...)` holds the other prices in euros: `stud_cubic_meter`, `window_square_meter`, `entrance_door`, `inside_door`, `trim_meter`, `ridge_beam_meter`, `ridge_cap_meter`, `mouse_barrier_meter`, `post_meter`, `fence_meter`, `assembly_square_meter`, and `surface_square_meter: { Plaster: 2.0 }` with one entry per texture. Each one is optional.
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

### Plumbing

`plumbing: Plumbing(...)` is optional. Every toilet, sink, shower, bathtub and laundry tower in `fixtures` gets its water pipes and its drain by itself, so a new sink needs only its fixture. A fixture outside the foundation is a mistake.

- `entry` is a `Placement` like those of the heat pump. The water meter, filter, pressure reducer, leak valve and both manifolds hang on the wall there. One water pipe runs from a manifold to each fixture, in the concrete below the heating pipes. Hot water goes to a fixture that takes up to 0.1 L/s in a thinner pipe of 14 × 2 mm, and to others in 16 × 2 mm. The cold pipe of the tank is 20 × 2 mm. The ends of `ColdWater` and `HotWater` of the heat pump are connected too. `HotWater` can also end above the floor, on the wall beside the manifold and at the height of its hot bar (0.68 m), for a shorter way. It must end within 0.1 m of that bar.
- `water_exit` and `sewer_exit` are `(x, y, height)` of the ends of the pipes at the edge of the foundation, where 0 is the floor.
- `collectors: [[(x, y), ...]]` lists the corners of the 110 mm sewage pipes, from the lower end up. The first one starts at `sewer_exit`, and the others at the nearest point of an earlier one. Their falls are found by themselves, and a cleaning access is at the upper end of each. Each fixture joins the nearest pipe. A pipe that would rise into the concrete is a mistake, so `sewer_exit` must be deep enough.
- `vent: [(x, y, height), ...]` goes up from the floor at its first corner and ends open at its last one, above the roof.
- `prices: PlumbingPrices(...)` holds `water_pipe_meter`, `mains_pipe_meter`, `copper_pipe_meter`, `drain_50_meter`, `drain_110_meter`, `fixture_fittings`, `manifold_port`, `cabinet`, `meter`, `filter_and_reducer`, `leak_valve` and `vent_end` in euros. Each one is optional.
- `name`, `link` and `details` are the text of its page in the panel, as for the heat pump.

### Impossible plans

A house does not load when its pipes, ducts or cables could not be built as described. The error lists every problem with its place as `x`, `y` and height:

- Two of them run through each other, with their insulation counted. Drains may join each other, and cables may lie in bundles.
- One runs through a window or a door.
- A pipe or duct lies half in the face of a wall instead of inside it or beside it.
- A duct other than the exhaust runs into the roof.

Numbers that cannot be true are refused too, such as a valve outside its room or a manifold without heating pipes below it. Things that could be built but are bad, such as unequal airflows or used air that leaves less than 2 m from the air intake, are warnings in the panel. The app does not check beams, trusses, studs or furniture, or whether a wall is weakened by what goes through it.

### Electrics

`electrics: Electrics(...)` is optional.

- `main_breaker` is in amperes for each of the three phases. `board: Board(at: (x, y), height: 1.45, modules: 96)` hangs the distribution board on the nearest wall, with `height` at its middle.
- `devices: { "sauna": Device(name: "Sauna", shape: Connection, watts: 6000, peak_share: 0.5, kilowatt_hours_per_year: 700, price: 5) }` lists what can be connected. `peak_share` is the part of its watts that counts at the busiest moment of the house, and 1 when left out. A negative yearly use is electricity it makes. `shape` is `Socket`, `DoubleSocket`, `Switch`, `CeilingLight`, `WallLight`, `SmokeAlarm`, `Connection`, `Wallbox`, or `Concealed` for a lamp that the fixtures already draw.
- `circuits: [Circuit(name: "Sauna", phase: All, breaker: 16, points: [Point(device: "sauna", at: (x, y))])]` connects them. `phase` is `L1`, `L2`, `L3` or `All`. `stage: Later` keeps room on the board and leaves the circuit out of the price and use of today. `leak_protection: MainOnly` leaves out its own 30 mA device, which only fixed appliances may do.
- The cable runs from the board to each point in order, above the ceiling and down the walls. Devices on walls snap to the nearest wall face. `height` replaces the usual height of the shape, and `through: [(x, y, height)]` lists the corners on the way to a point, for rooms without a ceiling and around windows. A corner `(x, y)` without a height is just above the ceiling, at the level of its kind of circuit. `cord: [(x, y, height)]` draws the cord from the wall into the appliance, which is not in the price. The appliance it ends in shows this circuit when clicked.
- `prices: ElectricsPrices(...)` holds euros for the parts, `cable_meter` for each cable such as `"3x2.5"`, `kilowatt_hour`, and `work_point` for the work on each point. Each one is optional.

To connect something new, add a device and a circuit with a point for it. The cable, load, price and checks follow.

## Web version

The same app runs in the browser at [house.balcers.cloud](https://house.balcers.cloud). It needs a browser with WebGPU: a current Chrome or Edge, or Safari on macOS 26 or newer.

`web/safari_shaders.js` rewrites Bevy's shaders for Safari, which rejects some of their code. Delete it once Bevy includes [pull request 26780](https://github.com/bevyengine/bevy/pull/26780).

Build it with the [Bevy CLI](https://github.com/TheBevyFlock/bevy_cli) 0.1.0-alpha.2, `wasm-opt` from Binaryen, and the version of `wasm-bindgen` in `Cargo.lock`:

    scripts/web.sh

The page is then in `target/bevy_web/web-release/house-3d`. To open it at http://localhost:8000:

    python3 -m http.server 8000 --bind 127.0.0.1 --directory target/bevy_web/web-release/house-3d

The `Dockerfile` puts the finished page into an nginx image, so run `scripts/web.sh` first:

    docker build --platform linux/arm64 -t house-3d .

`.github/workflows/web-image.yml` does both after each push to `main`, publishes the image as `ghcr.io/<owner>/house-3d:edge`, and tells Coolify to deploy it.

In Coolify, add the image as a Docker Image resource with the tag `edge`:

- Domain `https://house.balcers.cloud`, exposed port 8080, and no port mapping.
- A Docker network of its own as the destination, so that it cannot reach other apps.
- A memory limit of 64 MB, in the resource limits.
- Custom Docker options: `--read-only --tmpfs /tmp --cap-drop=ALL --security-opt=no-new-privileges:true`

If the image is private, sign in to `ghcr.io` on the server first.

The deploy step needs two GitHub Actions secrets:

- `COOLIFY_WEBHOOK`: the deploy webhook URL from the Webhooks page of the resource.
- `COOLIFY_TOKEN`: a Coolify API token with only the `deploy` permission. API access must be on in the Coolify settings.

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

`scripts/check.sh` runs every check: formatting, comments, lints for macOS and the web, and tests. `scripts/visual.sh check` draws the app off-screen, compares it with the approved pictures in `visual/references`, and tests the buttons and camera with a simulated mouse. Rules for people and coding agents are in `AGENTS.md`. Claude Code formats Rust files after each edit and runs the checks before it finishes.
