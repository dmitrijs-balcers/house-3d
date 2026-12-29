use crate::{
    details::{self, Details},
    equipment::{self, Equipment, Finish},
    house::{House, HouseRoot},
    link::Link,
    outline::{Outline, merged},
    paintable::{self, Paintable},
    placement::Placement,
    price::{Estimate, Euros},
    reveal::{self, Reveal, Revealed},
    roof::{Roof, RoofPart},
    selection::{Selection, WithoutEdges},
    tube::{self, Tube},
    ventilation_model::{
        self as model, BOX_HEIGHT_METERS, DUCT_RADIUS_METERS, DUCT_SPACING_METERS,
        MAIN_RADIUS_METERS, SILENCER_LENGTH_METERS, UNIT_METERS,
    },
    widget,
};
use bevy::{mesh::MeshMergeError, prelude::*};
use serde::Deserialize;
use std::{cmp::Ordering, iter};

const CARD_WIDTH_PIXELS: f32 = 340.0;
const CEILING_METERS: f32 = 2.7;
// why: extract ducts run above supply ducts, so the two can cross
const SUPPLY_LEVEL_METERS: f32 = 2.8;
const EXTRACT_LEVEL_METERS: f32 = 2.92;
// why: ducts to a wall valve turn towards it before the wall, which is up to 0.24 m thick
const WALL_APPROACH_METERS: f32 = 0.33;
const INSULATED_RADIUS_METERS: f32 = 0.11;
const SILENCER_RADIUS_METERS: f32 = 0.13;
const HOOD_ABOVE_ROOF_METERS: f32 = 0.45;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ventilation {
    name: String,
    link: Option<Link>,
    #[serde(default)]
    prices: VentilationPrices,
    unit: Placement,
    // why: from the floor to the bottom of the unit, which hangs on the wall
    height: f32,
    // why: each main duct ends at its last corner, which is the middle of the box for supply and extract, the outer face of the wall for outdoor, and below the roof hood for exhaust
    outdoor: Vec<Vec3>,
    exhaust: Vec<Vec3>,
    supply: Vec<Vec3>,
    extract: Vec<Vec3>,
    #[serde(default)]
    valves: Vec<Valve>,
    #[serde(default)]
    details: Vec<Details>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
struct VentilationPrices {
    unit: Option<Euros>,
    main_duct_meter: Option<Euros>,
    silencer: Option<Euros>,
    distribution_box: Option<Euros>,
    duct_meter: Option<Euros>,
    valve: Option<Euros>,
    outdoor_hood: Option<Euros>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Valve {
    room: String,
    air: RoomAir,
    at: Vec2,
    #[serde(default)]
    mount: Mount,
    cubic_meters_per_hour: f32,
    ducts: u16,
}

#[derive(Deserialize, Debug, Default, Clone, Copy, PartialEq)]
enum Mount {
    #[default]
    Ceiling,
    // why: a room open up to the roof has no ceiling to hide ducts
    Wall,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
enum RoomAir {
    Supply,
    Extract,
}

impl RoomAir {
    const ALL: [Self; 2] = [Self::Supply, Self::Extract];

    fn level(self) -> f32 {
        match self {
            Self::Supply => SUPPLY_LEVEL_METERS,
            Self::Extract => EXTRACT_LEVEL_METERS,
        }
    }

    fn air(self) -> Air {
        match self {
            Self::Supply => Air::Supply,
            Self::Extract => Air::Extract,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Air {
    Outdoor,
    Supply,
    Extract,
    Exhaust,
}

impl Air {
    const ALL: [Self; 4] = [Self::Outdoor, Self::Supply, Self::Extract, Self::Exhaust];

    fn name(self) -> &'static str {
        match self {
            Self::Outdoor => "Fresh air from outdoors",
            Self::Supply => "Warmed fresh air to rooms",
            Self::Extract => "Used air from rooms",
            Self::Exhaust => "Cooled used air to outdoors",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Outdoor => Color::srgb(0.2, 0.62, 0.3),
            Self::Supply => Color::srgb(0.12, 0.4, 0.9),
            Self::Extract => Color::srgb(0.95, 0.72, 0.1),
            Self::Exhaust => Color::srgb(0.36, 0.2, 0.12),
        }
    }

    fn spigot(self) -> Vec3 {
        match self {
            Self::Outdoor => model::spigot(0.101, 0.116),
            Self::Supply => model::spigot(0.497, 0.116),
            Self::Extract => model::spigot(0.497, 0.345),
            Self::Exhaust => model::spigot(0.101, 0.345),
        }
    }

    fn room_air(self) -> Option<RoomAir> {
        match self {
            Self::Supply => Some(RoomAir::Supply),
            Self::Extract => Some(RoomAir::Extract),
            Self::Outdoor | Self::Exhaust => None,
        }
    }

    fn is_outdoor_side(self) -> bool {
        self.room_air().is_none()
    }

    fn duct_radius(self) -> f32 {
        if self.is_outdoor_side() {
            INSULATED_RADIUS_METERS
        } else {
            MAIN_RADIUS_METERS
        }
    }
}

struct RoomDuct<'a> {
    valve: &'a Valve,
    turn: Vec2,
    end: Vec2,
}

impl RoomDuct<'_> {
    fn path(&self, port: Vec3) -> Vec<Vec3> {
        let level = self.valve.air.level();
        let at_level = |x: f32, y: f32| Vec3::new(x, level, y);
        vec![
            port,
            at_level(port.x, port.z),
            at_level(port.x, self.turn.y),
            at_level(self.turn.x, self.turn.y),
            Vec3::new(self.end.x, self.valve.height(), self.end.y),
        ]
    }
}

impl Valve {
    fn ducts(&self, from_box: Vec2) -> impl Iterator<Item = RoomDuct<'_>> {
        let along = (self.at.y - from_box.y).signum();
        let farther_first = (self.at.x - from_box.x).signum();
        let middle = f32::from(self.ducts.saturating_sub(1)) / 2.0;
        (0..self.ducts).map(move |number| {
            let offset = (f32::from(number) - middle) * DUCT_SPACING_METERS;
            let shift = -along * farther_first * offset;
            let (turn, end) = match self.mount {
                Mount::Ceiling => {
                    let place = self.at + Vec2::Y * shift;
                    (place, place)
                }
                Mount::Wall => {
                    let end = self.at + Vec2::X * offset;
                    let turn_y = self.at.y - along * WALL_APPROACH_METERS + shift;
                    (Vec2::new(end.x, turn_y), end)
                }
            };
            RoomDuct {
                valve: self,
                turn,
                end,
            }
        })
    }

    fn height(&self) -> f32 {
        match self.mount {
            Mount::Ceiling => CEILING_METERS,
            Mount::Wall => self.air.level(),
        }
    }

    fn face(&self) -> Vec3 {
        Vec3::new(self.at.x, self.height(), self.at.y)
    }

    fn facing(&self, from_box: Vec2) -> Vec3 {
        match self.mount {
            Mount::Ceiling => Vec3::NEG_Y,
            Mount::Wall => Vec3::Z * (self.at.y - from_box.y).signum(),
        }
    }
}

// why: in this order of ports no two ducts of one box cross
fn compare_ports(a: &RoomDuct, b: &RoomDuct, from_box: Vec2) -> Ordering {
    let key = |duct: &RoomDuct| {
        let to_turn = duct.turn - from_box;
        let nearest_outermost = -to_turn.y.abs() * to_turn.x.signum();
        (to_turn.y < 0.0, to_turn.x > 0.0, nearest_outermost)
    };
    let (a, b) = (key(a), key(b));
    (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2))
}

impl Ventilation {
    pub(crate) fn footprint(&self) -> (f32, Outline) {
        let top = self.height + UNIT_METERS.y;
        (top, self.unit.footprint(UNIT_METERS.xz()))
    }

    fn unit_place(&self) -> Transform {
        self.unit.transform(self.height)
    }

    fn main_duct(&self, air: Air) -> &[Vec3] {
        match air {
            Air::Outdoor => &self.outdoor,
            Air::Supply => &self.supply,
            Air::Extract => &self.extract,
            Air::Exhaust => &self.exhaust,
        }
    }

    fn box_middle(&self, air: RoomAir) -> Vec3 {
        let corners = self.main_duct(air.air());
        corners.last().copied().unwrap_or_default().xzy()
    }

    fn main_path(&self, air: Air, roofs: &[Roof]) -> Vec<Vec3> {
        let start = self.unit_place().transform_point(air.spigot());
        // why: a house file gives plan x, plan y and height, while height is y in the world
        let mut path: Vec<Vec3> = iter::once(start)
            .chain((self.main_duct(air).iter()).map(|corner| corner.xzy()))
            .collect();
        if let Some(room_air) = air.room_air() {
            let half_box = model::box_width(self.duct_count(room_air)) / 2.0;
            if let Some([before, middle]) = path.last_chunk_mut::<2>() {
                *middle = middle.move_towards(*before, half_box);
            }
        }
        if air == Air::Exhaust
            && let Some(&last) = path.last()
            && let Some(top) = roof_heights(roofs, last.xz()).map(|(_, top)| top)
        {
            path.push(last.with_y(top + HOOD_ABOVE_ROOF_METERS));
        }
        path
    }

    fn valves_of(&self, air: RoomAir) -> impl Iterator<Item = &Valve> {
        self.valves.iter().filter(move |valve| valve.air == air)
    }

    fn duct_count(&self, air: RoomAir) -> usize {
        let ducts = self.valves_of(air).map(|valve| usize::from(valve.ducts));
        ducts.sum()
    }

    fn cubic_meters_per_hour(&self, air: RoomAir) -> f32 {
        let flows = self.valves_of(air).map(|valve| valve.cubic_meters_per_hour);
        flows.sum()
    }

    fn room_ducts(&self, air: RoomAir) -> Vec<(&Valve, Vec<Vec3>)> {
        let middle = self.box_middle(air);
        let from_box = middle.xz();
        let mut ducts: Vec<RoomDuct> = self
            .valves_of(air)
            .flat_map(|valve| valve.ducts(from_box))
            .collect();
        ducts.sort_by(|a, b| compare_ports(a, b, from_box));
        let half_row = f32::from(u16::try_from(ducts.len()).unwrap_or(u16::MAX)) / 2.0;
        let first = middle + Vec3::Y * BOX_HEIGHT_METERS / 2.0
            - Vec3::X * (half_row - 0.5) * DUCT_SPACING_METERS;
        (0_u16..)
            .zip(ducts)
            .map(|(number, duct)| {
                let port = first + Vec3::X * f32::from(number) * DUCT_SPACING_METERS;
                (duct.valve, duct.path(port))
            })
            .collect()
    }

    fn room_duct_length(&self) -> f32 {
        let ducts = RoomAir::ALL
            .into_iter()
            .flat_map(|air| self.room_ducts(air));
        ducts.map(|(_, path)| tube::length(&path)).sum()
    }

    fn ductwork_price(&self, house: &House) -> Estimate {
        let prices = &self.prices;
        let main_length: f32 = Air::ALL
            .map(|air| tube::length(&self.main_path(air, &house.roofs)))
            .into_iter()
            .sum();
        let valves = self.valves.iter().map(|_| Estimate::from(prices.valve));
        [
            Estimate::from(prices.main_duct_meter) * main_length,
            Estimate::from(prices.duct_meter) * self.room_duct_length(),
            Estimate::from(prices.silencer) * 2.0,
            Estimate::from(prices.distribution_box) * 2.0,
            Estimate::from(prices.outdoor_hood) * 2.0,
        ]
        .into_iter()
        .chain(valves)
        .sum()
    }

    pub(crate) fn price(&self, house: &House) -> Estimate {
        Estimate::from(self.prices.unit) + self.ductwork_price(house)
    }

    fn fixed_models(&self, roofs: &[Roof]) -> Result<Vec<(Equipment, Transform)>, MeshMergeError> {
        let mut models = vec![(model::unit(Air::ALL.map(Air::spigot))?, self.unit_place())];
        for air in RoomAir::ALL {
            models.push((
                model::distribution_box(self.duct_count(air))?,
                Transform::from_translation(self.box_middle(air)),
            ));
        }
        let mut ducts = Equipment::default();
        for air in Air::ALL {
            let path = self.main_path(air, roofs);
            if air.is_outdoor_side() {
                ducts.pipe(Finish::Foam, &path, air.duct_radius())?;
            } else {
                ducts.pipe(Finish::Steel, &path, air.duct_radius())?;
                if let Some(ends) = silencer(&path) {
                    ducts.rod(Finish::Steel, ends, SILENCER_RADIUS_METERS)?;
                }
            }
            let &[.., before, end] = path.as_slice() else {
                continue;
            };
            match air {
                Air::Outdoor => {
                    let outwards = (end - before).normalize_or(Vec3::X);
                    models.push((model::wall_grille(end, outwards)?, Transform::IDENTITY));
                }
                Air::Exhaust => models.push((model::roof_hood(end)?, Transform::IDENTITY)),
                Air::Supply | Air::Extract => {}
            }
        }
        models.push((ducts, Transform::IDENTITY));
        Ok(models)
    }
}

fn roof_heights(roofs: &[Roof], point: Vec2) -> Option<(f32, f32)> {
    let heights = roofs.iter().filter_map(|roof| roof.heights_at(point));
    // why: where two wings meet, rooms reach up to the higher roof
    heights.reduce(|a, b| if a.0 > b.0 { a } else { b })
}

fn silencer(path: &[Vec3]) -> Option<[Vec3; 2]> {
    let steps = path.iter().zip(path.iter().skip(1));
    let (from, to) = steps.max_by(|a, b| a.0.distance(*a.1).total_cmp(&b.0.distance(*b.1)))?;
    let half = (*to - *from).normalize_or_zero() * SILENCER_LENGTH_METERS / 2.0;
    let middle = from.midpoint(*to);
    (from.distance(*to) > SILENCER_LENGTH_METERS).then_some([middle - half, middle + half])
}

pub fn plugin(app: &mut App) {
    app.add_observer(spawn_ventilation)
        .add_systems(PostUpdate, (show_room_ducts, show_cards).in_set(Reveal));
}

fn spawn_ventilation(
    root: On<Add<HouseRoot>>,
    house: Res<House>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    let Some(ventilation) = &house.ventilation else {
        return Ok(());
    };
    let models = ventilation.fixed_models(&house.roofs)?;
    for piece in equipment::pieces(models, &mut meshes, &mut materials) {
        commands.spawn((
            Paintable::Ventilation,
            WithoutEdges,
            piece,
            ChildOf(root.entity),
        ));
    }
    // why: blue edges around every latch would cover the unit, so a plain box carries them
    let hull = Mesh::from(Cuboid::from_size(UNIT_METERS));
    commands.spawn((
        Paintable::Ventilation,
        Mesh3d(meshes.add(hull.translated_by(Vec3::Y * UNIT_METERS.y / 2.0))),
        ventilation.unit_place(),
        ChildOf(root.entity),
    ));
    Ok(())
}

fn show_room_ducts(
    selection: Res<Selection>,
    house: Option<Res<House>>,
    root: Single<Entity, With<HouseRoot>>,
    roof_parts: Query<(Entity, &Paintable), With<RoofPart>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) -> Result {
    if selection.0 != Some(Paintable::Ventilation) {
        return Ok(());
    }
    let Some(house) = house else {
        return Ok(());
    };
    let Some(ventilation) = &house.ventilation else {
        return Ok(());
    };
    for (entity, part) in &roof_parts {
        if *part != Paintable::Finish(paintable::Finish::FlatRoof) {
            commands.entity(entity).insert(reveal::replaced());
        }
    }
    for air in Air::ALL {
        // why: the colored duct covers the real one, which has the same path
        const COVER_METERS: f32 = 0.004;
        let main = Tube {
            radius: air.duct_radius() + COVER_METERS,
            bend: air.duct_radius() * 3.0,
            sides: 24,
        };
        let branch = Tube {
            radius: DUCT_RADIUS_METERS,
            bend: DUCT_SPACING_METERS,
            sides: 12,
        };
        let main_mesh = main.mesh(&ventilation.main_path(air, &house.roofs));
        let room_meshes = (air.room_air().into_iter())
            .flat_map(|room_air| ventilation.room_ducts(room_air))
            .map(|(_, path)| branch.mesh(&path));
        if let Some(mesh) = merged(iter::once(main_mesh).chain(room_meshes))? {
            let ducts = reveal::in_color(
                Paintable::Ventilation,
                air.color(),
                mesh,
                &mut meshes,
                &mut materials,
            );
            commands.spawn((ducts, ChildOf(*root)));
        }
    }
    let valves = ventilation
        .valves
        .iter()
        .map(|valve| {
            let from_box = ventilation.box_middle(valve.air).xz();
            let model = model::valve(valve.face(), valve.facing(from_box))?;
            Ok((model, Transform::IDENTITY))
        })
        .collect::<Result<Vec<_>, MeshMergeError>>()?;
    for piece in equipment::pieces(valves, &mut meshes, &mut materials) {
        commands.spawn((Revealed, Paintable::Ventilation, piece, ChildOf(*root)));
    }
    Ok(())
}

fn show_cards(selection: Res<Selection>, house: Option<Res<House>>, mut commands: Commands) {
    if selection.0 != Some(Paintable::Ventilation) {
        return;
    }
    let Some(house) = house else {
        return;
    };
    let Some(ventilation) = &house.ventilation else {
        return;
    };
    let edge = px(widget::SCREEN_EDGE_PIXELS);
    widget::spawn_card(
        &mut commands,
        Revealed,
        Node {
            top: edge,
            right: edge,
            ..default()
        },
        CARD_WIDTH_PIXELS,
        |card| fill_with_unit(card, ventilation, &house),
    );
    widget::spawn_card(
        &mut commands,
        Revealed,
        Node {
            bottom: edge,
            left: edge,
            ..default()
        },
        CARD_WIDTH_PIXELS,
        |card| fill_with_rooms(card, ventilation),
    );
}

fn fill_with_unit(card: &mut ChildSpawnerCommands, ventilation: &Ventilation, house: &House) {
    details::spawn_title(card, &ventilation.name, ventilation.link.as_ref());
    details::spawn_groups(card, &ventilation.details);
    card.spawn(widget::separator());
    card.spawn(widget::label("In this house"));
    let length = format!("≈ {:.0} m", ventilation.room_duct_length());
    card.spawn(widget::value_row("Ducts to rooms, 75 mm", &length));
    let unit = Estimate::from(ventilation.prices.unit).text();
    card.spawn(widget::value_row("Unit with panel", &unit));
    let ductwork = ventilation.ductwork_price(house).text();
    card.spawn(widget::value_row("Ducts, valves, silencers", &ductwork));
}

fn fill_with_rooms(card: &mut ChildSpawnerCommands, ventilation: &Ventilation) {
    card.spawn(widget::title("Air in the house"));
    for air in Air::ALL {
        card.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(8),
            ..default()
        })
        .with_children(|row| {
            row.spawn(widget::swatch(
                widget::SMALL_SWATCH_PIXELS,
                ImageNode::solid_color(air.color()),
            ));
            row.spawn(widget::muted_text(air.name()));
        });
    }
    for (air, title) in RoomAir::ALL.into_iter().zip(["Supply", "Extract"]) {
        card.spawn(widget::separator());
        let total = format!("{:.0} m³/h", ventilation.cubic_meters_per_hour(air));
        card.spawn((
            widget::spread_row(),
            children![widget::label(title), widget::label(&total)],
        ));
        let ducts = ventilation.room_ducts(air);
        for valve in ventilation.valves_of(air) {
            let own = ducts.iter().filter(|(of, _)| std::ptr::eq(*of, valve));
            let longest = own.map(|(_, path)| tube::length(path)).fold(0.0, f32::max);
            let count = match valve.ducts {
                1 => "1 duct".to_owned(),
                count => format!("{count} ducts"),
            };
            let text = format!(
                "{count}, {longest:.0} m · {:.0} m³/h",
                valve.cubic_meters_per_hour
            );
            card.spawn(widget::value_row(&valve.room, &text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    fn sampled(path: &[Vec3]) -> Vec<Vec3> {
        path.windows(2)
            .flat_map(|step| (0_u8..=100).map(|n| step[0].lerp(step[1], f32::from(n) / 100.0)))
            .collect()
    }

    fn all_ducts(ventilation: &Ventilation, roofs: &[Roof]) -> Vec<(String, f32, Vec<Vec3>)> {
        let mains = Air::ALL.map(|air| {
            let path = ventilation.main_path(air, roofs);
            (format!("{air:?}"), air.duct_radius(), path)
        });
        let branches = RoomAir::ALL
            .into_iter()
            .flat_map(|air| ventilation.room_ducts(air))
            .map(|(valve, path)| (valve.room.clone(), DUCT_RADIUS_METERS, path));
        mains.into_iter().chain(branches).collect()
    }

    #[test]
    fn askersund_supplies_as_much_air_as_it_extracts() {
        let house = house::askersund();
        let ventilation = house.ventilation.as_ref().unwrap();
        let [supply, extract] = RoomAir::ALL.map(|air| ventilation.cubic_meters_per_hour(air));
        assert!((supply - extract).abs() < 0.1, "{supply} {extract}");
    }

    #[test]
    fn askersund_valves_are_in_or_on_the_wall_of_their_room() {
        let house = house::askersund();
        for valve in &house.ventilation.as_ref().unwrap().valves {
            let room = (house.rooms.iter())
                .find(|room| room.name == valve.room)
                .unwrap_or_else(|| panic!("no room {}", valve.room));
            let inwards = valve.at + Vec2::Y * 0.01;
            let (left, right) = room.outline.extent_at(inwards.y).unwrap();
            assert!(left < inwards.x && inwards.x < right, "{}", valve.room);
        }
    }

    #[test]
    fn askersund_ducts_run_square_and_do_not_touch() {
        let house = house::askersund();
        let ducts = all_ducts(house.ventilation.as_ref().unwrap(), &house.roofs);
        for (name, _, path) in &ducts {
            for step in path.windows(2) {
                let along = (step[1] - step[0]).abs();
                let sideways = along.element_sum() - along.max_element();
                assert!(sideways < 3e-3, "{name}: {} {}", step[0], step[1]);
            }
        }
        for (number, (name, radius, path)) in ducts.iter().enumerate() {
            for (other_name, other_radius, other) in ducts.iter().skip(number + 1) {
                let other_points = sampled(other);
                for point in sampled(path) {
                    let gap = other_points
                        .iter()
                        .map(|other| other.distance(point))
                        .fold(f32::MAX, f32::min);
                    assert!(
                        gap > radius + other_radius,
                        "{name} touches {other_name} at {point}: {gap}"
                    );
                }
            }
        }
    }

    #[test]
    fn askersund_ducts_stay_below_the_insulated_roof() {
        let house = house::askersund();
        for (name, radius, path) in all_ducts(house.ventilation.as_ref().unwrap(), &house.roofs) {
            let goes_through_roof = name == "Exhaust";
            let inside = path.len() - usize::from(goes_through_roof);
            for point in sampled(&path[..inside]) {
                let Some((underside, _)) = roof_heights(&house.roofs, point.xz()) else {
                    continue;
                };
                assert!(
                    point.y + radius < underside,
                    "{name} at {point}: {underside}"
                );
            }
        }
    }

    #[test]
    fn askersund_exhaust_is_far_enough_from_the_intake() {
        let house = house::askersund();
        let ventilation = house.ventilation.as_ref().unwrap();
        let end = |air| *ventilation.main_path(air, &house.roofs).last().unwrap();
        let (intake, exhaust) = (end(Air::Outdoor), end(Air::Exhaust));
        assert!(exhaust.y - intake.y > 1.0, "{intake} {exhaust}");
        assert!(intake.y - house.ground > 2.0, "{intake}");
    }
}
