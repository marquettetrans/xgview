//! F3 and F8: what the crew screen shows, what it may do without the PIN, and
//! which layout is the saved one. Plain data and rules; the drawing is
//! `monitor_gui`'s `app::mtc`.
//!
//! ```json
//! "mtc": { "ui": {
//!   "status_bar": false,
//!   "toolbar": ["layouts", "save_layout", "minimize", "fullscreen", "settings"],
//!   "no_pin": ["layout", "magnify", "swap"]
//! } }
//! ```
//!
//! Every key is optional and leaving one out means stock behaviour. The section
//! is kept as raw JSON in the configuration and read here key by key, so a value
//! this build does not understand costs that key alone, and is still in the file
//! after the next save.

use serde_json::Value;

use crate::config::AppConfig;
use crate::layout::GridLayout;

/// A control of the crew's bar, by its name in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Layouts,
    SaveLayout,
    Pages,
    Minimize,
    Fullscreen,
    Settings,
    AddDevices,
    Lock,
}

impl Button {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "layouts" => Self::Layouts,
            "save_layout" => Self::SaveLayout,
            "pages" => Self::Pages,
            "minimize" => Self::Minimize,
            "fullscreen" => Self::Fullscreen,
            "settings" => Self::Settings,
            "add_devices" => Self::AddDevices,
            "lock" => Self::Lock,
            _ => return None,
        })
    }
}

/// Something the crew may do without the PIN. Only these three can be freed:
/// settings, adding devices, the tile menu (it can delete a camera) and the
/// recording controls always ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Free {
    Layout,
    Magnify,
    Swap,
}

impl Free {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "layout" => Self::Layout,
            "magnify" => Self::Magnify,
            "swap" => Self::Swap,
            _ => return None,
        })
    }
}

/// The `mtc.ui` section, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewUi {
    pub status_bar: bool,
    /// The bar's controls in order, or `None` for the stock bar.
    pub toolbar: Option<Vec<Button>>,
    pub no_pin: Vec<Free>,
}

impl Default for CrewUi {
    fn default() -> Self {
        Self { status_bar: true, toolbar: None, no_pin: Vec::new() }
    }
}

impl CrewUi {
    /// Reads the section. The second value names what was not understood, for
    /// one line in the log.
    pub fn read(section: Option<&Value>) -> (Self, Vec<String>) {
        let mut ui = Self::default();
        let mut skipped = Vec::new();
        let Some(section) = section.and_then(|mtc| mtc.get("ui")) else {
            return (ui, skipped);
        };
        match section.get("status_bar") {
            None => {}
            Some(Value::Bool(shown)) => ui.status_bar = *shown,
            Some(_) => skipped.push("status_bar".to_string()),
        }
        if let Some(value) = section.get("toolbar") {
            let buttons = names(value, "toolbar", Button::from_name, &mut skipped);
            // A bar with nothing on it would leave no way to anything. A list
            // that names nothing this build knows is the stock bar instead.
            ui.toolbar = (!buttons.is_empty()).then_some(buttons);
        }
        if let Some(value) = section.get("no_pin") {
            ui.no_pin = names(value, "no_pin", Free::from_name, &mut skipped);
        }
        (ui, skipped)
    }

    /// Whether a layout is a draft until it is saved: only where the bar offers
    /// the way to save it. Everywhere else a change is kept at once, as stock.
    pub fn saves_by_hand(&self) -> bool {
        self.toolbar.as_ref().is_some_and(|bar| bar.contains(&Button::SaveLayout))
    }

    pub fn is_free(&self, what: Free) -> bool {
        self.no_pin.contains(&what)
    }
}

/// A list of names, each once, in the order given.
fn names<T: PartialEq>(
    value: &Value,
    key: &str,
    parse: impl Fn(&str) -> Option<T>,
    skipped: &mut Vec<String>,
) -> Vec<T> {
    let Some(list) = value.as_array() else {
        skipped.push(key.to_string());
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in list {
        match entry.as_str().and_then(&parse) {
            Some(known) if !out.contains(&known) => out.push(known),
            Some(_) => {}
            None => skipped.push(format!("{key}: {entry}")),
        }
    }
    out
}

/// What "Save layout" keeps of one group: the grids, and which camera is where.
/// The page and the cursor are not part of it; they follow the viewer around.
#[derive(Debug, Clone, PartialEq)]
struct SavedGroup {
    layout: GridLayout,
    portrait_layout: GridLayout,
    page_layouts: Vec<Option<GridLayout>>,
    order: Vec<String>,
}

/// The layouts as they were last saved.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedLayouts(Vec<SavedGroup>);

impl SavedLayouts {
    pub fn of(config: &AppConfig) -> Self {
        Self(
            config
                .groups
                .iter()
                .map(|group| SavedGroup {
                    layout: group.layout,
                    portrait_layout: group.portrait_layout,
                    page_layouts: group.page_layouts.clone(),
                    order: group.order.clone(),
                })
                .collect(),
        )
    }

    /// Whether these still describe the configuration's groups. A group added or
    /// removed in the settings moves the others along, so nothing can be put
    /// back by its place any more.
    pub fn fits(&self, config: &AppConfig) -> bool {
        self.0.len() == config.groups.len()
    }

    /// Whether what is on screen differs from what was saved.
    pub fn differs(&self, config: &AppConfig) -> bool {
        self.fits(config)
            && self.0.iter().enumerate().any(|(index, saved)| {
                let group = &config.groups[index];
                saved.layout != group.layout
                    || saved.portrait_layout != group.portrait_layout
                    || trimmed(&saved.page_layouts) != trimmed(&group.page_layouts)
                    || !same_order(config, index, &saved.order, &group.order)
            })
    }

    /// Puts the saved layouts into a configuration that is about to be written.
    pub fn put_into(&self, config: &mut AppConfig) {
        if !self.fits(config) {
            return;
        }
        for (saved, group) in self.0.iter().zip(&mut config.groups) {
            group.layout = saved.layout;
            group.portrait_layout = saved.portrait_layout;
            group.page_layouts = saved.page_layouts.clone();
            group.order = saved.order.clone();
        }
    }
}

/// Pages at the end that have no grid of their own say nothing.
fn trimmed(pages: &[Option<GridLayout>]) -> &[Option<GridLayout>] {
    let end = pages.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
    &pages[..end]
}

/// Whether two orders put the group's cameras in the same places. An empty order
/// is the file's own, and a camera only one of them knows was added or removed
/// since, which is not a rearrangement.
fn same_order(config: &AppConfig, group: usize, a: &[String], b: &[String]) -> bool {
    let ids: Vec<&str> = config
        .cameras
        .iter()
        .filter(|camera| usize::from(camera.group) == group)
        .map(|camera| camera.id.as_str())
        .collect();
    let read = |order: &[String]| -> Vec<String> {
        if order.is_empty() {
            ids.iter().map(|id| id.to_string()).collect()
        } else {
            order.iter().filter(|id| ids.contains(&id.as_str())).cloned().collect()
        }
    };
    let (a, b) = (read(a), read(b));
    let common = |from: &[String], other: &[String]| -> Vec<String> {
        from.iter().filter(|id| other.contains(id)).cloned().collect()
    };
    common(&a, &b) == common(&b, &a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> (CrewUi, Vec<String>) {
        CrewUi::read(Some(&serde_json::from_str(json).unwrap()))
    }

    fn config(json: &str) -> AppConfig {
        AppConfig::from_json(json).unwrap()
    }

    const WALL: &str = r#"{"version":1,"groups":[{"name":"All","layout":"2x2"}],"cameras":[
        {"id":"a","name":"A","host":"h","rtsp_main":"rtsp://h/a"},
        {"id":"b","name":"B","host":"h","rtsp_main":"rtsp://h/b"},
        {"id":"c","name":"C","host":"h","rtsp_main":"rtsp://h/c"}],
        "mtc":{"ui":{"status_bar":false,"toolbar":["save_layout"],"later":{"x":1}}}}"#;

    #[test]
    fn nothing_written_is_the_stock_screen() {
        assert_eq!(CrewUi::read(None), (CrewUi::default(), vec![]));
        assert_eq!(read("{}"), (CrewUi::default(), vec![]));
        let (ui, _) = read(r#"{"ui":{}}"#);
        assert!(ui.status_bar && ui.toolbar.is_none() && !ui.saves_by_hand());
    }

    #[test]
    fn the_bar_is_read_in_order() {
        let (ui, skipped) = read(
            r#"{"ui":{"status_bar":false,"toolbar":["layouts","save_layout","minimize","fullscreen","settings","layouts"],"no_pin":["layout","swap"]}}"#,
        );
        assert!(skipped.is_empty());
        assert!(!ui.status_bar && ui.saves_by_hand());
        assert_eq!(
            ui.toolbar.as_deref(),
            Some(&[Button::Layouts, Button::SaveLayout, Button::Minimize, Button::Fullscreen, Button::Settings][..])
        );
        assert!(ui.is_free(Free::Layout) && ui.is_free(Free::Swap) && !ui.is_free(Free::Magnify));
    }

    #[test]
    fn a_bad_value_costs_only_itself() {
        let (ui, skipped) =
            read(r#"{"ui":{"status_bar":"no","toolbar":["night","settings",7],"no_pin":["settings","magnify"]}}"#);
        assert!(ui.status_bar);
        assert_eq!(ui.toolbar, Some(vec![Button::Settings]));
        assert_eq!(ui.no_pin, vec![Free::Magnify], "settings can never be freed");
        assert_eq!(skipped.len(), 4, "{skipped:?}");
        // Nothing known on the bar is the stock bar, never an empty one.
        assert_eq!(read(r#"{"ui":{"toolbar":["night"]}}"#).0.toolbar, None);
        assert_eq!(read(r#"{"ui":{"toolbar":true}}"#).0.toolbar, None);
    }

    #[test]
    fn the_section_survives_a_save_whole() {
        let loaded = config(WALL);
        let back = config(&loaded.to_json().unwrap());
        assert_eq!(loaded.mtc, back.mtc);
        assert!(back.to_json().unwrap().contains("\"later\""), "keys this build does not know are kept");
        // A section of the wrong kind must not take the cameras with it.
        let odd = config(&WALL.replace(r#"{"ui":{"status_bar":false,"toolbar":["save_layout"],"later":{"x":1}}}"#, "7"));
        assert_eq!(odd.cameras.len(), 3);
        assert!(!AppConfig::default().to_json().unwrap().contains("\"mtc\""));
    }

    #[test]
    fn a_draft_stays_out_of_the_file_until_it_is_saved() {
        let mut live = config(WALL);
        let saved = SavedLayouts::of(&live);
        assert!(!saved.differs(&live));
        live.groups[0].layout = GridLayout::STANDARD[0];
        live.groups[0].order = vec!["c".into(), "b".into(), "a".into()];
        live.groups[0].page = 1;
        live.volume = 0.25;
        assert!(saved.differs(&live));
        let mut disk = live.clone();
        saved.put_into(&mut disk);
        assert_eq!(disk.groups[0].layout, config(WALL).groups[0].layout);
        assert!(disk.groups[0].order.is_empty());
        assert_eq!((disk.groups[0].page, disk.volume), (1, 0.25), "everything else is written");
        assert!(!SavedLayouts::of(&live).differs(&live), "saved");
    }

    #[test]
    fn only_a_rearrangement_is_a_draft() {
        let mut live = config(WALL);
        let saved = SavedLayouts::of(&live);
        // Swapped there and back: the order is written out, but nothing moved.
        live.groups[0].order = vec!["a".into(), "b".into(), "c".into()];
        assert!(!saved.differs(&live));
        // A camera removed in the settings.
        live.cameras.remove(1);
        live.groups[0].order = vec!["a".into(), "c".into()];
        assert!(!saved.differs(&live));
        // A page nobody gave a grid.
        live.groups[0].page_layouts = vec![None, None];
        assert!(!saved.differs(&live));
        // Another group: nothing to compare by place, and nothing to put back.
        live.groups.push(live.groups[0].clone());
        live.groups[0].layout = GridLayout::STANDARD[0];
        assert!(!saved.fits(&live) && !saved.differs(&live));
        let before = live.clone();
        saved.put_into(&mut live);
        assert!(live == before);
    }
}
