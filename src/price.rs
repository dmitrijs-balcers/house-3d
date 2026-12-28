use crate::{
    build_up::MaterialLayer,
    house::House,
    opening::Opening,
    paintable::{Finish, Paintable},
    roof::Roof,
    slab::Slab,
    surface::Surface,
    wall::Wall,
};
use serde::Deserialize;
use std::{collections::HashMap, iter::Sum, ops::Mul};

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
    fn surface(&self, surface: Surface) -> Estimate {
        self.surface_square_meter.get(&surface).copied().into()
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

    pub(crate) fn text(self) -> String {
        if self.euros > 0.0 {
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

impl Sum for Estimate {
    fn sum<I: Iterator<Item = Self>>(estimates: I) -> Self {
        let nothing = Self {
            euros: 0.0,
            coverage: Coverage::Complete,
        };
        estimates.fold(nothing, |total, next| Self {
            euros: total.euros + next.euros,
            coverage: if next.coverage == Coverage::Partial {
                Coverage::Partial
            } else {
                total.coverage
            },
        })
    }
}

fn grouped(euros: f32) -> String {
    let digits = format!("{euros:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

pub(crate) fn of_part(part: Paintable, house: &House) -> Option<Estimate> {
    let prices = &house.prices;
    Some(match part {
        Paintable::Wall(number) | Paintable::Lining(number) => {
            of_wall(house.walls.get(number)?, house)
        }
        Paintable::Floor(number) => {
            let room = house.rooms.get(number)?;
            prices.surface(room.floor) * room.outline.area()
        }
        Paintable::Slab(number) => of_slab(house.slabs.get(number)?, prices),
        Paintable::Finish(Finish::Roof) => {
            let area: f32 = house.roofs.iter().map(Roof::tiled_area).sum();
            let ridges: f32 = house.roofs.iter().map(Roof::ridge_length).sum();
            [
                of_layers(house.gable_layers(), prices) * area,
                Estimate::from(prices.ridge_beam_meter) * ridges,
                Estimate::from(prices.ridge_cap_meter) * ridges,
            ]
            .into_iter()
            .sum()
        }
        Paintable::Finish(Finish::FlatRoof) => {
            let area: f32 = house.roofs.iter().map(Roof::flat_area).sum();
            let painted_ceiling = prices.surface(Surface::Timber);
            [of_layers(&house.flat_layers, prices), painted_ceiling]
                .into_iter()
                .sum::<Estimate>()
                * area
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
    })
}

pub(crate) fn of_house(house: &House) -> Vec<(&'static str, Estimate)> {
    let finishes = |finishes: &[Finish]| {
        finishes
            .iter()
            .filter_map(|&finish| of_part(Paintable::Finish(finish), house))
            .sum()
    };
    let numbered = |count: usize, part: fn(usize) -> Paintable| {
        (0..count)
            .filter_map(|number| of_part(part(number), house))
            .sum()
    };
    let fences = house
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
    vec![
        ("Walls", numbered(house.walls.len(), Paintable::Wall)),
        (
            "Roofs",
            finishes(&[Finish::Roof, Finish::FlatRoof, Finish::Trim]),
        ),
        ("Windows", finishes(&[Finish::Frames])),
        ("Doors", finishes(&[Finish::Entrance, Finish::Doors])),
        ("Floors", numbered(house.rooms.len(), Paintable::Floor)),
        ("Slabs", numbered(house.slabs.len(), Paintable::Slab)),
        (
            "Posts and fences",
            [finishes(&[Finish::Posts]), fences].into_iter().sum(),
        ),
        ("Pipes", water_points),
        ("Assembly materials", assembly),
    ]
}

fn each(price: Option<Euros>, openings: &[Opening]) -> Estimate {
    openings.iter().map(|_| Estimate::from(price)).sum()
}

fn of_slab(slab: &Slab, prices: &Prices) -> Estimate {
    let edge = slab
        .edge_meter
        .map(|price| Estimate::from(Some(price)) * slab.outline.perimeter());
    [of_layers(&slab.layers, prices) * slab.outline.area()]
        .into_iter()
        .chain(edge)
        .sum()
}

fn of_wall(wall: &Wall, house: &House) -> Estimate {
    let prices = &house.prices;
    let inner_surface = match wall.lining {
        Some(_) => wall.lining_surface,
        None => wall.surface,
    };
    let mut per_square_meter = vec![
        covered_layers(&wall.layers, wall.surface, prices),
        prices.surface(inner_surface),
    ];
    if wall.surface != Surface::StandingSeam {
        per_square_meter.push(prices.surface(wall.surface));
    }
    let mouse_barrier = wall
        .lining
        .map(|_| Estimate::from(prices.mouse_barrier_meter) * wall.length());
    [per_square_meter.into_iter().sum::<Estimate>() * wall.side_area(&house.roofs)]
        .into_iter()
        .chain(mouse_barrier)
        .sum()
}

// why: metal sheets take the place of the boards that the layers list as the outermost
fn covered_layers(layers: &[MaterialLayer], surface: Surface, prices: &Prices) -> Estimate {
    match layers.split_first() {
        Some((_, below)) if surface == Surface::StandingSeam => {
            [prices.surface(surface), of_layers(below, prices)]
                .into_iter()
                .sum()
        }
        _ => of_layers(layers, prices),
    }
}

fn of_layers(layers: &[MaterialLayer], prices: &Prices) -> Estimate {
    if layers.is_empty() {
        return Estimate::UNKNOWN;
    }
    layers.iter().map(|layer| of_layer(layer, prices)).sum()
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
    [material * (1.0 - stud_share)]
        .into_iter()
        .chain(studs)
        .sum()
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
                slabs: [Slab(outline: [(0, 0), (5, 0), (5, 2), (0, 2)], thickness: 0.3, surface: Concrete, type: "base")],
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
        let total: Estimate = of_house(&house).into_iter().map(|(_, price)| price).sum();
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
                    roofs: [Gable(ridge: ((0, 0), (10, 0)), width: 8, eaves: 3, pitch: 60, overhang: 0, thickness: 0.2)],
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

    #[test]
    fn thousands_are_grouped() {
        for (euros, text) in [
            (7.4, "7"),
            (999.0, "999"),
            (1234.0, "1,234"),
            (123_456.0, "123,456"),
        ] {
            assert_eq!(grouped(euros), text);
        }
    }
}
