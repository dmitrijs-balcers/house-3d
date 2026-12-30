use crate::ui::widget;
use bevy::{prelude::*, ui_widgets::Activate};
use serde::Deserialize;

const LINK_START: &str = "https://";

#[derive(Component, Deserialize, Debug, Clone)]
#[serde(try_from = "String")]
pub(crate) struct Link(String);

impl TryFrom<String> for Link {
    type Error = String;

    // why: macOS would also open files and apps named in a house file
    fn try_from(address: String) -> Result<Self, String> {
        if address.starts_with(LINK_START) {
            Ok(Self(address))
        } else {
            Err(format!("link {address:?} does not start with {LINK_START}"))
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_observer(open_link);
}

fn open_link(activated: On<Activate>, links: Query<&Link>) -> Result {
    if let Ok(Link(address)) = links.get(activated.entity) {
        open_page(address)?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn open_page(address: &str) -> Result {
    let status = std::process::Command::new("open").arg(address).status()?;
    if !status.success() {
        error!("Cannot open {address}: {status}");
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn open_page(address: &str) -> Result {
    let window = web_sys::window().ok_or("the browser window is missing")?;
    // why: with noopener the browser returns no window, so a blocked tab cannot be told apart
    window
        .open_with_url_and_target_and_features(address, "_blank", "noopener")
        .map_err(|error| format!("cannot open {address}: {error:?}"))?;
    Ok(())
}

pub(crate) fn spawn_link(row: &mut ChildSpawnerCommands, name: &str, link: Option<&Link>) {
    if let Some(link) = link {
        row.spawn((
            link.clone(),
            widget::link_button(&format!("Open {name} in browser")),
        ));
    } else {
        row.spawn(widget::icon_space());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_can_be_linked() {
        assert!(Link::try_from("https://example.com".to_owned()).is_ok());
        for address in ["file:///Applications", "/Applications", "-a Calculator"] {
            assert!(Link::try_from(address.to_owned()).is_err(), "{address}");
        }
    }
}
