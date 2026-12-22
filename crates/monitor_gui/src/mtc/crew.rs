//! F3 and F8 on screen: the crew's bar, the missing bottom bar, the functions
//! that skip the PIN, and layouts that are only kept once they are saved.
//!
//! What the configuration says and what counts as an unsaved layout is
//! `monitor_core::mtc::crew`. This file is a child of `app` (`app::mtc`), because
//! the bar works on the application's own state and through its own entrances:
//! every button ends in the function the stock bar calls, with its PIN check.

use monitor_core::mtc::crew::{Button, CrewUi, Free, SavedLayouts};

use super::*;

/// The crew screen of this run.
pub(super) struct CrewState {
    ui: CrewUi,
    saved: SavedLayouts,
}

impl CrewState {
    pub(super) fn new(config: &AppConfig) -> Self {
        let (ui, skipped) = CrewUi::read(config.mtc.as_ref());
        if !skipped.is_empty() {
            tracing::warn!(target: "xgview::mtc", ?skipped, "crew screen settings this build does not know");
        }
        Self { ui, saved: SavedLayouts::of(config) }
    }
}

/// The function of the crew's list a protected action belongs to, or `None` for
/// one that always asks.
fn freed_by(intent: &PendingIntent) -> Option<Free> {
    match intent {
        PendingIntent::SetLayout(..) | PendingIntent::LayoutPicker(_) => Some(Free::Layout),
        PendingIntent::ZoomChannel(..) | PendingIntent::ZoomHere(_) => Some(Free::Magnify),
        PendingIntent::Swap => Some(Free::Swap),
        PendingIntent::Settings(_)
        | PendingIntent::Devices
        | PendingIntent::TileBar(..)
        | PendingIntent::ContextMenu
        | PendingIntent::Unlock
        | PendingIntent::StartupUnlock
        | PendingIntent::DisableAccess
        | PendingIntent::ChangePin => None,
    }
}

impl XgViewApp {
    /// Reads the crew screen again after another configuration was imported.
    pub(super) fn mtc_reload(&mut self) {
        self.crew = CrewState::new(&self.config);
    }

    pub(super) fn mtc_status_bar(&self) -> bool {
        self.crew.ui.status_bar
    }

    pub(super) fn mtc_no_pin(&self, intent: &PendingIntent) -> bool {
        freed_by(intent).is_some_and(|what| self.crew.ui.is_free(what))
    }

    /// The configuration as it goes to disk: with the saved layouts in place of
    /// a draft, so an unsaved one is gone after a restart.
    pub(super) fn mtc_on_disk(&mut self) -> AppConfig {
        let mut config = self.config.clone();
        if self.crew.ui.saves_by_hand() {
            if !self.crew.saved.fits(&config) {
                self.crew.saved = SavedLayouts::of(&config);
            }
            self.crew.saved.put_into(&mut config);
        }
        config
    }

    fn mtc_layout_is_draft(&self) -> bool {
        self.crew.ui.saves_by_hand() && self.crew.saved.differs(&self.config)
    }

    fn mtc_save_layout(&mut self) {
        self.crew.saved = SavedLayouts::of(&self.config);
        // The draft was written around until now, so the file is behind even
        // though the program has seen this configuration before.
        self.persisted = AppConfig::default();
        self.mark_dirty();
        self.save_now();
        // A failed write has already said so, and is retried.
        if !self.dirty {
            self.flash("Layout saved", ToastKind::Info);
        }
    }

    /// Draws the crew's bar in place of the stock one. Returns whether it did.
    pub(super) fn mtc_toolbar(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(buttons) = self.crew.ui.toolbar.clone() else {
            return false;
        };
        self.nav.open("toolbar");
        self.page_prev_id = None;
        self.page_next_id = None;
        let mut items: Vec<(Id, Rect)> = Vec::new();
        ui.horizontal_centered(|ui| {
            Self::scale_bar(ui);
            // Whatever the list says: with a pointer alone this is the way back
            // from one camera to all of them.
            if self.scheduler.is_zoomed() {
                let back = ui.button("Back to all cameras");
                items.push((back.id, back.rect));
                self.name(&back, "toolbar-back-grid");
                if back.clicked() {
                    self.zoom_out();
                }
                ui.separator();
            }
            for (place, button) in buttons.into_iter().enumerate() {
                ui.push_id(("mtc-toolbar", place), |ui| self.mtc_button(ui, button, &mut items));
            }
        });
        self.nav.register_row(&mut items);
        self.nav.close();
        self.toolbar_items = items;
        true
    }

    /// One control of the bar: drawn, recorded for the arrows, and acted on
    /// before the next one is drawn, as the stock bar does.
    fn mtc_button(&mut self, ui: &mut egui::Ui, button: Button, items: &mut Vec<(Id, Rect)>) {
        match button {
            Button::Layouts => {
                let zoomed = self.scheduler.is_zoomed();
                for (response, layout) in Self::layout_buttons(ui, self.scheduler.layout(), !zoomed) {
                    items.push((response.id, response.rect));
                    self.name(&response, layout_hint(layout));
                    if response.clicked() {
                        self.set_layout(layout);
                    }
                }
                let current = self.scheduler.layout();
                let more = ui.selectable_label(
                    (!current.is_standard() && !self.scheduler.is_zoomed()) || self.layout_picker.is_open(),
                    current.toolbar_label(),
                );
                items.push((more.id, more.rect));
                self.name(&more, "toolbar-layout-more");
                self.layout_picker_button(&more, None);
                ui.separator();
            }
            Button::SaveLayout => {
                let draft = self.mtc_layout_is_draft();
                let save = ui
                    .add_enabled(draft, egui::Button::new("Save layout").selected(draft))
                    .on_hover_text("Keep this layout. Without saving, the last saved one comes back at the next start.")
                    .on_disabled_hover_text("This layout is saved");
                if draft {
                    items.push((save.id, save.rect));
                }
                if save.clicked() {
                    self.mtc_save_layout();
                }
            }
            Button::Pages => {
                let info = self.scheduler.page_info();
                let (can_prev, can_next) = (self.can_advance(false), self.can_advance(true));
                let (previous, next) = Self::page_buttons(ui, info.page, info.page_count, can_prev, can_next);
                self.page_prev_id = Some(previous.id);
                self.page_next_id = Some(next.id);
                for (step, can, forward) in [(previous, can_prev, false), (next, can_next, true)] {
                    if can {
                        items.push((step.id, step.rect));
                        self.name(&step, if forward { "toolbar-next-page" } else { "toolbar-prev-page" });
                    }
                    if step.clicked() {
                        self.advance(forward, !step.clicked_by(egui::PointerButton::Primary));
                    }
                }
            }
            Button::Minimize => {
                let minimize = ui.button("Minimize");
                items.push((minimize.id, minimize.rect));
                if minimize.clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
            Button::Fullscreen => {
                let text = if self.fullscreen { "Leave full screen" } else { "Full screen" };
                let fullscreen = ui.button(text);
                items.push((fullscreen.id, fullscreen.rect));
                self.name(
                    &fullscreen,
                    if self.fullscreen { "toolbar-fullscreen-leave" } else { "toolbar-fullscreen-enter" },
                );
                if fullscreen.clicked() {
                    let enabled = !self.fullscreen;
                    self.set_fullscreen(ui.ctx(), enabled);
                }
            }
            Button::Settings => {
                let settings = ui.add(egui::Button::new("Settings").selected(self.show_settings));
                items.push((settings.id, settings.rect));
                self.name(&settings, "toolbar-settings");
                if settings.clicked() {
                    if self.show_settings {
                        self.show_settings = false;
                    } else {
                        let tab = self.settings_tab;
                        self.open_settings(tab, SurfaceKind::Wall);
                    }
                }
            }
            Button::AddDevices => {
                let devices = ui.add(egui::Button::new("Add camera").selected(self.discovery.open));
                items.push((devices.id, devices.rect));
                self.name(&devices, "toolbar-add-devices");
                if devices.clicked() {
                    if self.discovery.open {
                        self.discovery.open = false;
                    } else {
                        let from = (!devices.clicked_by(egui::PointerButton::Primary)).then_some(devices.id);
                        self.open_discovery(SurfaceKind::Wall, from);
                    }
                }
            }
            Button::Lock => {
                if let Some(lock) = self.paint_lock_button(ui) {
                    items.push((lock.id, lock.rect));
                    self.apply_lock_button(lock, SurfaceKind::Wall);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_layouts_magnifying_and_swapping_can_skip_the_pin() {
        let grid = GridLayout::STANDARD[0];
        assert_eq!(freed_by(&PendingIntent::SetLayout(grid, None)), Some(Free::Layout));
        assert_eq!(freed_by(&PendingIntent::LayoutPicker(None)), Some(Free::Layout));
        assert_eq!(freed_by(&PendingIntent::ZoomChannel(3, None)), Some(Free::Magnify));
        assert_eq!(freed_by(&PendingIntent::ZoomHere(None)), Some(Free::Magnify));
        assert_eq!(freed_by(&PendingIntent::Swap), Some(Free::Swap));
        for gated in [
            PendingIntent::Settings(SettingsTab::default()),
            PendingIntent::Devices,
            PendingIntent::ContextMenu,
            PendingIntent::Unlock,
            PendingIntent::StartupUnlock,
            PendingIntent::DisableAccess,
            PendingIntent::ChangePin,
        ] {
            assert_eq!(freed_by(&gated), None, "{gated:?}");
        }
    }
}
