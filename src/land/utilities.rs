pub(crate) use crate::land::utilities_panel::fill_with_outside;
use crate::{
    geometry::{outline::Outline, placement::at_level},
    house::House,
    installations::plumbing::{OutsideLine, Plumbing},
    land::{
        Ground, Land, LandSystems, read_ron,
        site::{HousePlace, Site},
        survey::Tree,
        tree,
        utilities_plan::{self, Exits, Plan, Plot},
    },
    surfaces::surface::Surface,
};
use bevy::prelude::*;
use serde::Deserialize;
use std::{io, path::Path};

const FILE_NAME: &str = "utilities.ron";

// why: written by hand like the offer, because no open data tells it
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Utilities {
    pub(super) water: WaterSource,
    pub(super) sewage: SewageOutlet,
    #[serde(default)]
    pub(super) notes: Vec<String>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) enum WaterSource {
    Street {
        operator: String,
        price_per_cubic_meter: Positive,
        #[serde(default)]
        at: Option<Point>,
    },
    Well {
        depth: Positive,
        price_per_meter: PriceRange,
    },
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) enum SewageOutlet {
    Street {
        operator: String,
        price_per_cubic_meter: Positive,
        main_depth: Positive,
        #[serde(default)]
        at: Option<Point>,
    },
    TreatmentPlant {
        name: String,
        price: PriceRange,
        deepest_inlet: Positive,
        field: (Positive, Positive),
    },
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(try_from = "f32")]
pub(super) struct Positive(pub(super) f32);

impl TryFrom<f32> for Positive {
    type Error = String;

    fn try_from(number: f32) -> Result<Self, String> {
        if number.is_finite() && number > 0.0 {
            Ok(Self(number))
        } else {
            Err(format!("{number} is not a positive number"))
        }
    }
}

// why: in meters from the middle of the parcel, as in the survey
#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(try_from = "Vec2")]
pub(super) struct Point(pub(super) Vec2);

impl TryFrom<Vec2> for Point {
    type Error = String;

    fn try_from(point: Vec2) -> Result<Self, String> {
        if point.is_finite() {
            Ok(Self(point))
        } else {
            Err(format!("{point} is not a place"))
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(try_from = "(Positive, Positive)")]
pub(super) struct PriceRange {
    pub(super) low: f32,
    pub(super) high: f32,
}

impl TryFrom<(Positive, Positive)> for PriceRange {
    type Error = String;

    fn try_from((Positive(low), Positive(high)): (Positive, Positive)) -> Result<Self, String> {
        if low <= high {
            Ok(Self { low, high })
        } else {
            Err(format!(
                "the prices {low} and {high} are the wrong way around"
            ))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoPlan {
    NoFile,
    BrokenFile,
}

#[derive(Resource)]
pub(crate) struct UtilitiesFile(Result<Utilities, NoPlan>);

// why: follows the house when it rests, and is missing without a land
#[derive(Resource, Debug, PartialEq)]
pub(crate) struct Connections(pub(super) Result<Plan, NoPlan>);

pub(super) fn load(folder: &Path, commands: &mut Commands) {
    let path = folder.join(FILE_NAME);
    let file = read_ron(&path).map_err(|error| {
        // why: nobody has asked about the connections of every land
        if error.kind() == io::ErrorKind::NotFound {
            return NoPlan::NoFile;
        }
        error!("Cannot open {}: {error}", path.display());
        NoPlan::BrokenFile
    });
    commands.insert_resource(UtilitiesFile(file));
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        connect
            .run_if(resource_exists::<House>)
            .run_if(
                resource_exists_and_changed::<Ground>
                    .or_eager(resource_exists_and_changed::<Site>)
                    .or_eager(resource_exists_and_changed::<House>),
            )
            .in_set(LandSystems::Drape),
    );
}

pub(super) fn connect(
    house: Res<House>,
    utilities: Res<UtilitiesFile>,
    land: Res<Land>,
    site: Res<Site>,
    place: Res<HousePlace>,
    ground: Res<Ground>,
    previous: Option<ResMut<Connections>>,
    mut commands: Commands,
) {
    let Some(plumbing) = &house.plumbing else {
        commands.remove_resource::<Connections>();
        return;
    };
    let trees = tree::standing(&land.survey.trees, &site);
    let Some(plot) = plot(&land, trees, (&house, &place), &ground) else {
        commands.remove_resource::<Connections>();
        return;
    };
    let exits = exits(plumbing, &house, &place);
    let plan = match &utilities.0 {
        Ok(utilities) => Ok(utilities_plan::plan(utilities, &exits, &plot)),
        Err(reason) => Err(*reason),
    };
    let connections = Connections(plan);
    if let Some(mut previous) = previous {
        previous.set_if_neq(connections);
    } else {
        commands.insert_resource(connections);
    }
}

fn plot<'a>(
    land: &'a Land,
    trees: impl Iterator<Item = &'a Tree>,
    (house, place): (&House, &'a HousePlace),
    ground: &'a Ground,
) -> Option<Plot<'a>> {
    let works = ground.works.as_ref()?;
    Some(Plot {
        land,
        ground,
        works,
        walls: place.walls(),
        house: place.to_land.translation.xz(),
        paving: (house.slabs.iter())
            .filter(|slab| slab.surface == Surface::Paving)
            .map(|slab| {
                let corners = slab.outline.points().iter();
                Outline::new(
                    corners
                        .map(|&corner| on_land(house, place, at_level(corner, 0.0)).xz())
                        .collect(),
                )
            })
            .collect(),
        kept_trees: trees
            .filter(|tree| tree::stays(works, tree.at) && land.parcel.contains(tree.at))
            .copied()
            .collect(),
    })
}

fn exits(plumbing: &Plumbing, house: &House, place: &HousePlace) -> Exits {
    let exit = |line| on_land(house, place, plumbing.exit(line));
    Exits {
        water: exit(OutsideLine::Water),
        sewage: exit(OutsideLine::Sewage),
    }
}

// why: on the land, heights are above sea level
fn on_land(house: &House, place: &HousePlace, point: Vec3) -> Vec3 {
    place.to_land * (point - at_level(house.center(), 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geometry::outline::distance_to_any,
        house,
        land::{
            self,
            grading::Earthworks,
            parcel::Parcel,
            pipe_route::samples,
            road,
            utilities_places::WELL_TO_FIELD_METERS,
            utilities_plan::{End, Line, Missing, PIPE_STRIP_METERS, Warning},
        },
    };

    struct Example {
        land: Land,
        ground: Ground,
        place: HousePlace,
        plan: Plan,
    }

    fn folder(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("lands")
            .join(name)
    }

    fn utilities(name: &str) -> Utilities {
        read_ron(&folder(name).join(FILE_NAME)).unwrap()
    }

    fn example(name: &str, utilities: &Utilities, house: &House, change: fn(&mut Site)) -> Example {
        let (land, mut ground) = land::read(&folder(name).join("survey.ron")).unwrap();
        let mut site = Site::read(&folder(name).join("site.ron")).unwrap();
        change(&mut site);
        let place = HousePlace::new(&site, house, &ground.natural);
        ground.regrade(Earthworks {
            pad: place.pad.clone(),
            driveway: road::driveway_to_house(
                &land,
                site.driveway_entry,
                &place.pad,
                &ground.natural,
            ),
        });
        let trees = tree::standing(&land.survey.trees, &site);
        let plot = plot(&land, trees, (house, &place), &ground).unwrap();
        let exits = exits(house.plumbing.as_ref().unwrap(), house, &place);
        let plan = utilities_plan::plan(utilities, &exits, &plot);
        Example {
            land,
            ground,
            place,
            plan,
        }
    }

    fn assert_around_the_house(example: &Example, line: &Line) {
        let walls = example.place.walls();
        let nearest = samples(&line.route[1..])
            .map(|point| distance_to_any(walls, point))
            .fold(f32::INFINITY, f32::min);
        let is_reported =
            (line.warnings.iter()).any(|warning| matches!(warning, Warning::CloseToHouse { .. }));
        assert!(nearest > 0.5, "{nearest}");
        assert!(
            nearest > PIPE_STRIP_METERS - 0.1 || is_reported,
            "{nearest}"
        );
    }

    fn assert_inside_or_reported(parcel: &Parcel, line: &Line) {
        let is_outside = samples(&line.route)
            .any(|point| !parcel.contains(point) && parcel.distance_to(point) > 0.5);
        assert!(!is_outside || line.warnings.contains(&Warning::LeavesParcel));
    }

    #[test]
    fn both_houses_connect_to_the_street_in_baltezers() {
        for house in house::all() {
            let example = example("baltezers", &utilities("baltezers"), &house, |_| {});
            let (Ok(water), Ok(sewage)) = (&example.plan.water, &example.plan.sewage) else {
                panic!("{:?}", example.plan);
            };
            for line in [water, sewage] {
                assert!(matches!(line.end, End::Street { .. }));
                assert_around_the_house(&example, line);
                assert_inside_or_reported(&example.land.parcel, line);
                let end = line.route.last().unwrap();
                let entry = road::nearest_entry(&example.land.survey.road_edges, *end).unwrap();
                assert!(entry.distance(*end) < 1.0, "{end}");
            }
            let shared = samples(&sewage.route)
                .filter(|&point| samples(&water.route).any(|other| other.distance(point) < 1.0));
            assert!(shared.count() < 16, "the pipes lie on top of each other");
        }
    }

    #[test]
    fn well_plant_and_field_keep_their_distances_in_turaida() {
        for house in house::all() {
            let example = example("turaida", &utilities("turaida"), &house, |_| {});
            let (Ok(water), Ok(sewage)) = (&example.plan.water, &example.plan.sewage) else {
                panic!("{:?}", example.plan);
            };
            for line in [water, sewage] {
                assert_around_the_house(&example, line);
                assert_inside_or_reported(&example.land.parcel, line);
            }
            let field = sewage.field().unwrap();
            let (well, plant) = (water.route.last().unwrap(), sewage.route.last().unwrap());
            assert!(field.distance_to(*well) >= WELL_TO_FIELD_METERS);
            let works = example.ground.works.as_ref().unwrap();
            for &point in field.points().iter().chain([well, plant]) {
                assert!(example.land.parcel.contains(point));
                assert!(example.land.parcel.distance_to(point) >= 3.0);
                assert!(works.distance_to(point) >= 5.0);
            }
            let natural = &example.ground.natural;
            assert!(natural.height(*well) > natural.height(field.points()[0]));
        }
    }

    #[test]
    fn a_moved_house_gets_other_pipes_and_the_same_place_gives_the_same_ones() {
        let house = house::askersund();
        for name in ["baltezers", "turaida"] {
            let utilities = utilities(name);
            let plan = |change| example(name, &utilities, &house, change).plan;
            let before = plan(|_| {});
            assert_eq!(before, plan(|_| {}));
            let moved = plan(|site| {
                site.position.x -= 4.0;
                site.turn(40.0);
            });
            assert_ne!(before.water.unwrap().route, moved.water.unwrap().route);
        }
    }

    #[test]
    fn a_parcel_without_room_reports_it_instead_of_a_bad_place() {
        let house = house::askersund();
        let mut utilities = utilities("turaida");
        if let SewageOutlet::TreatmentPlant { field, .. } = &mut utilities.sewage {
            *field = (Positive(60.0), Positive(60.0));
        }
        let plan = example("baltezers", &utilities, &house, |_| {}).plan;
        assert_eq!(plan.sewage.unwrap_err(), Missing::PlantPlace);
        assert!(plan.water.is_ok());
    }

    #[test]
    fn a_known_connection_replaces_the_guess() {
        let mut utilities = utilities("baltezers");
        let known = Vec2::new(0.0, -41.0);
        if let WaterSource::Street { at, .. } = &mut utilities.water {
            *at = Some(Point(known));
        }
        let plan = example("baltezers", &utilities, &house::askersund(), |_| {}).plan;
        assert_eq!(plan.water.unwrap().route.last(), Some(&known));
    }

    #[test]
    fn mistakes_in_the_file_are_reported() {
        let file = |water: &str| {
            let text = format!(
                "(water: {water}, sewage: Street(operator: \"A\", price_per_cubic_meter: 2, main_depth: 1.8))"
            );
            ron::from_str::<Utilities>(&text)
        };
        assert!(file("Well(depth: 100, price_per_meter: (25, 65))").is_ok());
        for wrong in [
            "Well(depth: -1, price_per_meter: (25, 65))",
            "Well(depth: inf, price_per_meter: (25, 65))",
            "Well(depth: 100, price_per_meter: (65, 25))",
            "Well(depth: 100, price_per_meter: (25, 65), width: 1)",
            "Street(operator: \"A\", price_per_cubic_meter: 2, at: Some((NaN, 1)))",
        ] {
            assert!(file(wrong).is_err(), "{wrong}");
        }
    }
}
