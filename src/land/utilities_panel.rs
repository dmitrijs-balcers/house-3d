use crate::{
    land::{
        utilities::{Connections, NoPlan},
        utilities_places::WELL_TO_FIELD_METERS,
        utilities_plan::{
            CUBIC_METERS_PER_YEAR, Cost, Depth, End, FROST_FREE_DEPTH_METERS, Line, Missing, Plan,
            StreetPlace,
        },
    },
    ui::widget::{self, grouped},
};
use bevy::prelude::*;

pub(crate) fn fill_with_outside(
    panel: &mut ChildSpawnerCommands,
    connections: Option<&Connections>,
) {
    match connections {
        None => {
            panel.spawn(widget::note("Choose a land to see its connections"));
        }
        Some(Connections(Err(NoPlan::NoFile))) => {
            panel.spawn(widget::note(
                "Nobody has written down how this land gets water and where sewage goes",
            ));
        }
        Some(Connections(Err(NoPlan::BrokenFile))) => {
            panel.spawn(widget::warning_note(
                "The file utilities.ron of this land has an error and cannot be read",
            ));
        }
        Some(Connections(Ok(plan))) => fill_with_plan(panel, plan),
    }
}

fn fill_with_plan(panel: &mut ChildSpawnerCommands, plan: &Plan) {
    for (name, line) in [("Water", &plan.water), ("Sewage", &plan.sewage)] {
        widget::spawn_section(panel, name);
        match line {
            Ok(line) => {
                for (name, value) in rows(line) {
                    panel.spawn(widget::value_row(name, &value));
                }
                for warning in &line.warnings {
                    panel.spawn(widget::warning_note(&warning.text()));
                }
            }
            Err(missing) => {
                panel.spawn(widget::warning_note(&missing.text()));
            }
        }
    }
    widget::spawn_section(panel, "Permits");
    panel.spawn(widget::note(permits(plan)));
    widget::spawn_section(panel, "Assumptions");
    for note in &plan.notes {
        panel.spawn(widget::note(note));
    }
    panel.spawn(widget::note(&assumptions(plan)));
}

fn rows(line: &Line) -> Vec<(&'static str, String)> {
    let mut rows = vec![match &line.end {
        End::Street { operator, .. } => ("From the street", operator.clone()),
        End::Well { depth, .. } => ("Own well", format!("{depth:.0} m deep")),
        End::Plant { name, .. } => ("Own treatment plant", name.clone()),
    }];
    rows.push(("Pipe", format!("{:.0} m", line.length())));
    rows.push(("Depth of the pipe", depth_text(line.depth)));
    if let Some(fall) = line.fall {
        rows.push(("Fall", format!("{:.1} %", fall * 100.0)));
    }
    match &line.end {
        End::Street { .. } | End::Well { to_field: None, .. } => {}
        End::Well {
            to_field: Some(distance),
            ..
        } => rows.push(("Well to the field", format!("{distance:.0} m"))),
        End::Plant { field, .. } => {
            rows.push(("Infiltration field", format!("{:.0} m²", field.area())));
        }
    }
    rows.push(match line.cost {
        Cost::Yearly(euros) => ("Cost in a year", format!("≈ €{}", grouped(euros))),
        Cost::Once(price) => (
            match &line.end {
                End::Well { .. } => "Drilling",
                End::Street { .. } | End::Plant { .. } => "Price of the plant",
            },
            format!("€{} to {}", grouped(price.low), grouped(price.high)),
        ),
    });
    rows
}

fn depth_text(Depth { least, most }: Depth) -> String {
    let [least, most] = [least, most].map(|depth| format!("{depth:.1}"));
    if least == most {
        format!("{least} m")
    } else {
        format!("{least} to {most} m")
    }
}

fn has_own(plan: &Plan) -> (bool, bool) {
    let has_well = match &plan.water {
        Ok(line) => matches!(line.end, End::Well { .. }),
        Err(missing) => *missing == Missing::WellPlace,
    };
    let has_plant = match &plan.sewage {
        Ok(line) => line.field().is_some(),
        Err(missing) => *missing == Missing::PlantPlace,
    };
    (has_well, has_plant)
}

fn permits(plan: &Plan) -> &'static str {
    match has_own(plan) {
        (true, true) => {
            "A well deeper than 20 m needs a licence from VVD. In a village, register the treatment plant with the municipality."
        }
        (true, false) => "A well deeper than 20 m needs a licence from VVD.",
        (false, true) => "In a village, register the treatment plant with the municipality.",
        (false, false) => "Ask the operator for its technical rules before you design the pipes.",
    }
}

fn assumptions(plan: &Plan) -> String {
    let mut sentences = vec![format!(
        "Water for 4 people at 110 L a day, about {CUBIC_METERS_PER_YEAR:.0} m³ a year. Water pipes lie {FROST_FREE_DEPTH_METERS} m deep, below the frost."
    )];
    if has_own(plan) == (true, true) {
        sentences.push(format!(
            "No law gives a distance from a well to a field, so {WELL_TO_FIELD_METERS:.0} m is our own careful guess. A private well needs no protection zone by law only if no sewage soaks in near it."
        ));
    }
    if has_own(plan).1 {
        sentences.push("Wells of the neighbors are not checked.".into());
    }
    if plan.lines().any(|line| {
        matches!(
            line.end,
            End::Street {
                place: StreetPlace::Guessed,
                ..
            }
        )
    }) {
        sentences.push(
            "The pipes go to the nearest edge of the street, as the real place is unknown.".into(),
        );
    }
    sentences.extend(plan.lines().filter_map(|line| match line.end {
        End::Street { main_depth, .. } => {
            main_depth.map(|depth| format!("The street sewer is taken to lie {depth:.1} m deep."))
        }
        End::Well { .. } | End::Plant { .. } => None,
    }));
    sentences.push("Digging and pipes are not in the costs.".into());
    sentences.join(" ")
}
