use crate::{
    link::{self, Link},
    widget,
};
use bevy::prelude::*;
use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Details {
    title: String,
    rows: Vec<(String, String)>,
}

pub(crate) fn spawn_title(card: &mut ChildSpawnerCommands, name: &str, link: Option<&Link>) {
    card.spawn(widget::row()).with_children(|row| {
        row.spawn(widget::title(name));
        link::spawn_link(row, name, link);
    });
}

pub(crate) fn spawn_groups(card: &mut ChildSpawnerCommands, groups: &[Details]) {
    for details in groups {
        card.spawn(widget::separator());
        card.spawn(widget::label(&details.title));
        for (name, value) in &details.rows {
            card.spawn(widget::value_row(name, value));
        }
    }
}
