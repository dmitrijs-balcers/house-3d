use crate::{
    house::{
        House,
        layer::MaterialLayer,
        opening::Opening,
        paintable::{Finish, Installation, Paintable},
        roof::Roof,
        slab::Slab,
        wall::Wall,
    },
    surfaces::surface::Surface,
    ui::widget::grouped,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    iter::{self, Sum},
    ops::{Add, Mul},
};

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(try_from = "f32")]
pub(crate) struct Euros(f32);

impl TryFrom<f32> for Euros {
    type Error = String;

    fn try_from(euros: f32) -> Result<Self, String> {
        if euros.is_finite() && euros > 0.0 {
            Ok(Self(euros))
        } else {
            Err(format!("price {euros} is not positive"))
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
pub(crate) enum UnitPrice {
    Length(Euros),
    Area(Euros),
    Volume(Euros),
}

#[derive(Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Prices {
    stud_cubic_meter: Option<Euros>,
    window_square_meter: Option<Euros>,
    entrance_door: Option<Euros>,
    inside_door: Option<Euros>,
    trim_meter: Option<Euros>,
    ridge_beam_meter: Option<Euros>,
    ridge_cap_meter: Option<Euros>,
    mouse_barrier_meter: Option<Euros>,
    // why: pipes in the foundation from the technical room to one fixture that uses water
    water_point: Option<Euros>,
    // why: screws, tapes and brackets, per m² of rooms
    assembly_square_meter: Option<Euros>,
    post_meter: Option<Euros>,
    fence_meter: Option<Euros>,
    surface_square_meter: HashMap<Surface, Euros>,
}

impl Prices {
    pub(crate) fn surface_price(&self, surface: Surface) -> Option<Euros> {
        self.surface_square_meter.get(&surface).copied()
    }

    fn surface(&self, surface: Surface) -> Estimate {
        self.surface_price(surface).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Coverage {
    Complete,
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Estimate {
    pub(crate) euros: f32,
    pub(crate) coverage: Coverage,
}

impl Estimate {
    const UNKNOWN: Self = Self {
        euros: 0.0,
        coverage: Coverage::Partial,
    };

    pub(crate) fn is_known(self) -> bool {
        self.euros > 0.0
    }

    pub(crate) fn text(self) -> String {
        if self.is_known() {
            format!("≈ €{}", grouped(self.euros))
        } else {
            "Unknown".into()
        }
    }
}

impl From<Option<Euros>> for Estimate {
    fn from(price: Option<Euros>) -> Self {
        price.map_or(Self::UNKNOWN, |Euros(euros)| Self {
            euros,
            coverage: Coverage::Complete,
        })
    }
}

impl Mul<f32> for Estimate {
    type Output = Self;

    fn mul(self, quantity: f32) -> Self {
        Self {
            euros: self.euros * quantity,
            ..self
        }
    }
}

impl Add for Estimate {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            euros: self.euros + other.euros,
            coverage: if other.coverage == Coverage::Partial {
                Coverage::Partial
            } else {
                self.coverage
            },
        }
    }
}

impl Sum for Estimate {
    fn sum<I: Iterator<Item = Self>>(estimates: I) -> Self {
        let nothing = Self {
            euros: 0.0,
            coverage: Coverage::Complete,
        };
        estimates.fold(nothing, Self::add)
    }
}

pub(crate) fn of_part(part: Paintable, house: &House) -> Option<Estimate> {
    let prices = &house.prices;
    Some(match part {
        Paintable::Wall(number) | Paintable::Lining(number) => {
            of_wall(part, house.walls.get(number)?, house)
        }
        Paintable::Floor(number) => {
            let room = house.rooms.get(number)?;
            prices.surface(room.floor) * room.outline.area()
        }
        Paintable::Slab(number) => of_slab(part, house.slabs.get(number)?, house),
        Paintable::Finish(Finish::Roof) => {
            let ridges: f32 = house.roofs.iter().map(Roof::ridge_length).sum();
            let covered =
                of_all_layers(part, house) + Estimate::from(prices.ridge_cap_meter) * ridges;
            // why: trusses above a level ceiling carry themselves without a beam under the ridge
            if house.roofs.iter().any(Roof::is_ceiling) {
                covered
            } else {
                covered + Estimate::from(prices.ridge_beam_meter) * ridges
            }
        }
        Paintable::Finish(Finish::FlatRoof) => {
            let area: f32 = house.roofs.iter().map(Roof::flat_area).sum();
            if area <= 0.0 {
                return None;
            }
            let painted_ceiling = prices.surface(Surface::Timber) * area;
            of_all_layers(part, house) + painted_ceiling
        }
        Paintable::Finish(Finish::Ceiling) => {
            let area: f32 = house.roofs.iter().map(Roof::ceiling_area).sum();
            if area <= 0.0 {
                return None;
            }
            of_all_layers(part, house) + prices.surface(house.finishes.ceiling) * area
        }
        Paintable::Finish(Finish::Trim) => {
            let length: f32 = house.roofs.iter().map(Roof::trim_length).sum();
            Estimate::from(prices.trim_meter) * length
        }
        Paintable::Finish(Finish::Posts) => house
            .posts
            .iter()
            .map(|post| Estimate::from(prices.post_meter) * post.height())
            .sum(),
        Paintable::Finish(Finish::Frames) => house
            .openings(Finish::Frames)
            .iter()
            .map(|window| Estimate::from(prices.window_square_meter) * window.hole().area())
            .sum(),
        Paintable::Finish(Finish::Entrance) => {
            each(prices.entrance_door, &house.openings(Finish::Entrance))
        }
        Paintable::Finish(Finish::Doors) => {
            each(prices.inside_door, &house.openings(Finish::Doors))
        }
        Paintable::Installation(Installation::HeatPump) => house.heat_pump.as_ref()?.price.into(),
        Paintable::Installation(Installation::Ventilation) => {
            house.ventilation.as_ref()?.price(house)
        }
        Paintable::Installation(Installation::Electrics) => house.electrics.as_ref()?.price(),
        Paintable::Installation(Installation::Appliance(_)) => return None,
    })
}

pub(crate) struct Cost {
    pub(crate) name: &'static str,
    pub(crate) estimate: Estimate,
}

pub(crate) enum HouseCost {
    Group {
        name: &'static str,
        costs: Vec<Cost>,
    },
    Single(Cost),
}

impl HouseCost {
    pub(crate) fn estimate(&self) -> Estimate {
        match self {
            Self::Group { costs, .. } => costs.iter().map(|cost| cost.estimate).sum(),
            Self::Single(cost) => cost.estimate,
        }
    }
}

pub(crate) fn of_house(house: &House) -> Vec<HouseCost> {
    let cost = |name, estimate| Cost { name, estimate };
    let parts = |parts: &[Paintable]| {
        parts
            .iter()
            .filter_map(|&part| of_part(part, house))
            .sum::<Estimate>()
    };
    let numbered = |count: usize, part: fn(usize) -> Paintable| {
        (0..count)
            .filter_map(|number| of_part(part(number), house))
            .sum()
    };
    let fences: Estimate = house
        .fences
        .iter()
        .map(|fence| Estimate::from(house.prices.fence_meter) * fence.length())
        .sum();
    let water_points = house
        .fixtures
        .iter()
        .filter(|fixture| fixture.uses_water())
        .map(|_| Estimate::from(house.prices.water_point))
        .sum();
    let assembly = Estimate::from(house.prices.assembly_square_meter) * house.floor_area();
    let roofs = [
        Finish::Roof,
        Finish::FlatRoof,
        Finish::Ceiling,
        Finish::Trim,
    ]
    .map(Paintable::Finish);
    let doors = [Finish::Entrance, Finish::Doors].map(Paintable::Finish);
    let installation = |installation| parts(&[Paintable::Installation(installation)]);
    vec![
        HouseCost::Group {
            name: "Walls, roof, windows",
            costs: vec![
                cost("Walls", numbered(house.walls.len(), Paintable::Wall)),
                cost("Roofs and ceilings", parts(&roofs)),
                cost("Windows", parts(&[Paintable::Finish(Finish::Frames)])),
                cost("Doors", parts(&doors)),
            ],
        },
        HouseCost::Group {
            name: "Slabs and floors",
            costs: vec![
                cost("Slabs", numbered(house.slabs.len(), Paintable::Slab)),
                cost("Floors", numbered(house.rooms.len(), Paintable::Floor)),
                cost(
                    "Posts and fences",
                    parts(&[Paintable::Finish(Finish::Posts)]) + fences,
                ),
            ],
        },
        HouseCost::Group {
            name: "Installations",
            costs: vec![
                cost("Heat pump", installation(Installation::HeatPump)),
                cost("Electrics", installation(Installation::Electrics)),
                cost("Ventilation", installation(Installation::Ventilation)),
                cost("Pipes", water_points),
            ],
        },
        HouseCost::Single(cost("Assembly materials", assembly)),
    ]
}

fn each(price: Option<Euros>, openings: &[Opening]) -> Estimate {
    openings.iter().map(|_| Estimate::from(price)).sum()
}

fn of_slab(part: Paintable, slab: &Slab, house: &House) -> Estimate {
    let edge = slab
        .edge_meter
        .map(|price| Estimate::from(Some(price)) * slab.outline.perimeter());
    iter::once(of_all_layers(part, house)).chain(edge).sum()
}

fn of_wall(part: Paintable, wall: &Wall, house: &House) -> Estimate {
    let prices = &house.prices;
    let inner_surface = match wall.lining {
        Some(_) => wall.lining_surface,
        None => wall.surface,
    };
    // why: metal is already priced as the outermost layer
    let outer_surface =
        (wall.surface != Surface::StandingSeam).then(|| prices.surface(wall.surface));
    let surfaces: Estimate = iter::once(prices.surface(inner_surface))
        .chain(outer_surface)
        .sum();
    let mouse_barrier = wall
        .lining
        .map(|_| Estimate::from(prices.mouse_barrier_meter) * wall.length());
    let sides = of_all_layers(part, house) + surfaces * wall.side_area(&house.roofs);
    iter::once(sides).chain(mouse_barrier).sum()
}

fn of_all_layers(part: Paintable, house: &House) -> Estimate {
    let layers = of_layers(part, house);
    if layers.is_empty() {
        return Estimate::UNKNOWN;
    }
    layers.into_iter().sum()
}

pub(crate) fn of_layers(part: Paintable, house: &House) -> Vec<Estimate> {
    let Some(square_meters) = layered_area(part, house) else {
        return Vec::new();
    };
    part.layers(house)
        .iter()
        .map(|layer| of_layer(layer, &house.prices) * square_meters)
        .collect()
}

fn layered_area(part: Paintable, house: &House) -> Option<f32> {
    Some(match part {
        Paintable::Wall(number) | Paintable::Lining(number) => {
            house.walls.get(number)?.side_area(&house.roofs)
        }
        Paintable::Slab(number) => house.slabs.get(number)?.outline.area(),
        Paintable::Finish(Finish::Roof | Finish::Trim) => {
            house.roofs.iter().map(Roof::tiled_area).sum()
        }
        Paintable::Finish(Finish::FlatRoof) => house.roofs.iter().map(Roof::flat_area).sum(),
        Paintable::Finish(Finish::Ceiling) => house.roofs.iter().map(Roof::ceiling_area).sum(),
        Paintable::Floor(_)
        | Paintable::Finish(Finish::Posts | Finish::Frames | Finish::Entrance | Finish::Doors)
        | Paintable::Installation(_) => return None,
    })
}

fn of_layer(layer: &MaterialLayer, prices: &Prices) -> Estimate {
    let stud_share = layer.stud_share();
    let material = match (layer.price, layer.spacing) {
        (Some(UnitPrice::Area(price)), _) => Estimate::from(Some(price)),
        (Some(UnitPrice::Volume(price)), _) => Estimate::from(Some(price)) * layer.thickness,
        (Some(UnitPrice::Length(price)), Some(spacing)) => {
            Estimate::from(Some(price)) * spacing.recip()
        }
        _ => Estimate::UNKNOWN,
    };
    let studs = (stud_share > 0.0)
        .then(|| Estimate::from(prices.stud_cubic_meter) * (stud_share * layer.thickness));
    iter::once(material * (1.0 - stud_share)).chain(studs).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house;

    fn house(surface: &str, lining_surface: &str) -> House {
        house::parse(&format!(
            r#"House(
                name: "Test",
                prices: Prices(
                    stud_cubic_meter: 400,
                    ridge_beam_meter: 40,
                    ridge_cap_meter: 10,
                    mouse_barrier_meter: 2,
                    water_point: 60,
                    assembly_square_meter: 7,
                    window_square_meter: 200,
                    surface_square_meter: {{ Plaster: 2, Timber: 3, StandingSeam: 30, BathroomTiles: 25, OakFloor: 40 }},
                ),
                materials: {{
                    "boards": Material(name: "Boards", fill: Wood(0.13), price: Area(20)),
                    "battens": Material(name: "Battens", fill: Ventilated, price: Length(1.5)),
                    "wool": Material(name: "Wool", fill: Insulation(0.035), price: Volume(50)),
                }},
                slab_types: {{ "base": SlabType(edge_meter: 30, layers: [Layer(material: "wool", thickness: 0.2)]) }},
                wall_types: {{ "outer": WallType(thickness: 0.25, layers: [
                    Layer(material: "boards", thickness: 0.02),
                    Layer(material: "battens", thickness: 0.03, spacing: 0.5),
                    Layer(material: "wool", thickness: 0.2, studs: Studs(width: 0.05, spacing: 0.5)),
                ]) }},
                walls: [Wall(
                    start: (0, 0), end: (5, 0), height: 3, type: "outer", lining: Left,
                    surface: {surface}, lining_surface: {lining_surface},
                    openings: [Window(at: 1, width: 2, sill: 0.5, height: 2.5)],
                )],
                slabs: [Slab(outline: [(0, 0), (5, 0), (5, 2), (0, 2)], surface: Concrete, type: "base")],
                rooms: [Room(name: "Hall", outline: [(0, 0), (5, 0), (5, 2), (0, 2)])],
                fixtures: [Fixture(kind: Sink, at: (1, 1)), Fixture(kind: Bed, at: (3, 1))],
            )"#
        ))
        .unwrap()
    }

    fn euros(part: Paintable, house: &House) -> f32 {
        let estimate = of_part(part, house).unwrap();
        assert_eq!(estimate.coverage, Coverage::Complete, "{part:?}");
        estimate.euros
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.01, "{actual} {expected}");
    }

    const WALL_SQUARE_METERS: f32 = 5.0 * 3.0 - 2.0 * 2.5;
    const BATTENS: f32 = 1.5 / 0.5;
    const WOOL_AND_STUDS: f32 = 0.2 * (0.9 * 50.0 + 0.1 * 400.0);

    #[test]
    fn wall_price_adds_layers_studs_and_both_surfaces() {
        let per_square_meter = 20.0 + BATTENS + WOOL_AND_STUDS + 3.0 + 2.0;
        let house = house("Timber", "Plaster");
        let mouse_barrier = 2.0 * 5.0;
        let expected = per_square_meter * WALL_SQUARE_METERS + mouse_barrier;
        assert_close(euros(Paintable::Wall(0), &house), expected);
        assert_close(euros(Paintable::Lining(0), &house), expected);
    }

    #[test]
    fn chosen_textures_change_the_wall_price() {
        let price = |surface, lining| euros(Paintable::Wall(0), &house(surface, lining));
        let usual = price("Timber", "Plaster");
        let metal_replaces_boards_and_paint = (30.0 - 20.0 - 3.0) * WALL_SQUARE_METERS;
        assert_close(
            price("StandingSeam", "Plaster") - usual,
            metal_replaces_boards_and_paint,
        );
        let tiles_replace_paint = (25.0 - 2.0) * WALL_SQUARE_METERS;
        assert_close(
            price("Timber", "BathroomTiles") - usual,
            tiles_replace_paint,
        );
    }

    #[test]
    fn house_price_is_the_sum_of_its_parts() {
        let house = house("Timber", "Plaster");
        let total: Estimate = of_house(&house).iter().map(HouseCost::estimate).sum();
        let slab = 10.0 * 0.2 * 50.0 + 14.0 * 30.0;
        let floor = 10.0 * 40.0;
        let assembly = 10.0 * 7.0;
        let pipes_of_the_sink = 60.0;
        let window = 2.0 * 2.5 * 200.0;
        assert_close(
            total.euros,
            euros(Paintable::Wall(0), &house)
                + slab
                + floor
                + assembly
                + pipes_of_the_sink
                + window,
        );
    }

    #[test]
    fn layer_costs_and_the_rest_of_a_part_add_up_to_its_price() {
        let layers = |part, house: &House| -> f32 {
            of_layers(part, house).iter().map(|layer| layer.euros).sum()
        };
        let mouse_barrier = 2.0 * 5.0;
        for (surface, paint) in [("Timber", 3.0 + 2.0), ("StandingSeam", 2.0)] {
            let house = house(surface, "Plaster");
            for part in [Paintable::Wall(0), Paintable::Lining(0)] {
                let rest = paint * WALL_SQUARE_METERS + mouse_barrier;
                assert_close(layers(part, &house) + rest, euros(part, &house));
            }
            let slab = Paintable::Slab(0);
            assert_close(layers(slab, &house) + 14.0 * 30.0, euros(slab, &house));
        }

        let askersund = house::askersund();
        let roof = Paintable::Finish(Finish::Roof);
        let ridges: f32 = askersund.roofs.iter().map(Roof::ridge_length).sum();
        let beams_and_caps = (61.0 + 33.0) * ridges;
        let difference = layers(roof, &askersund) + beams_and_caps - euros(roof, &askersund);
        assert!(difference.abs() < 1.0, "{difference}");
        assert_eq!(
            of_layers(roof, &askersund),
            of_layers(Paintable::Finish(Finish::Trim), &askersund)
        );
    }

    #[test]
    fn metal_replaces_the_outermost_layer_of_a_wall() {
        let costs = of_layers(Paintable::Wall(0), &house("StandingSeam", "Plaster"));
        let expected = [30.0, BATTENS, WOOL_AND_STUDS];
        assert_eq!(costs.len(), expected.len());
        for (cost, per_square_meter) in costs.iter().zip(expected) {
            assert_close(cost.euros, per_square_meter * WALL_SQUARE_METERS);
        }
    }

    #[test]
    fn missing_prices_are_reported_as_partial() {
        let house = house("Deck", "Plaster");
        let wall = of_part(Paintable::Wall(0), &house).unwrap();
        assert_eq!(wall.coverage, Coverage::Partial);
        assert!(wall.euros > 0.0);
    }

    #[test]
    fn roofs_price_the_layers_under_their_texture_and_the_ridge() {
        let price = |roof: &str| {
            let house = house::parse(&format!(
                r#"House(
                    name: "Test",
                    finishes: Finishes(roof: {roof}),
                    prices: Prices(ridge_beam_meter: 40, ridge_cap_meter: 10),
                    materials: {{
                        "tiles": Material(name: "Tiles", fill: Board(1.5), price: Area(9)),
                        "metal": Material(name: "Metal", fill: Board(50), price: Area(25)),
                    }},
                    walls: [],
                    roofs: [Gable(ridge: ((0, 0), (10, 0)), width: 8, eaves: 3, pitch: 60, overhang: 0)],
                    roof_layers: RoofLayers(
                        gable: [Layer(material: "tiles", thickness: 0.02)],
                        metal: [Layer(material: "metal", thickness: 0.001)],
                    ),
                )"#
            ))
            .unwrap();
            euros(Paintable::Finish(Finish::Roof), &house)
        };
        let square_meters = 10.0 * 8.0 * 2.0;
        assert_close(price("RoofTiles"), square_meters * 9.0 + 500.0);
        assert_close(price("StandingSeam"), square_meters * 25.0 + 500.0);
    }

    #[test]
    fn prices_must_be_positive() {
        for price in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(Euros::try_from(price).is_err(), "{price}");
        }
    }
}
