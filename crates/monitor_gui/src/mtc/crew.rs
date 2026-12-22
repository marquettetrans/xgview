//! F3 and F8 on screen: the crew's bar, the missing bottom bar, the functions
//! that skip the PIN, and layouts that are only kept once they are saved.
//!
//! What the configuration says and what counts as an unsaved layout is
//! `monitor_core::mtc::crew`. This file is a child of `app` (`app::mtc`), because
//! the bar works on the application's own state and through its own entrances:
//! every button ends in the function the stock bar calls, with its PIN check.

use monitor_core::mtc::crew::{Button, CrewUi, Free, SavedLayouts};

use super::*;

/// How long the way out of full screen stays up after the mouse last moved.
const LEAVE_FULLSCREEN_SECS: f64 = 3.0;

/// The crew screen of this run.
pub(super) struct CrewState {
    ui: CrewUi,
    saved: SavedLayouts,
    /// The window is closing and the question about an unsaved layout is up.
    asking: bool,
    /// Whether this frame's close request is held back. One answer for the whole
    /// frame, read by both places that act on a close.
    held: bool,
    /// That question has been answered: the next close request goes through.
    answered: bool,
    /// When the mouse last moved in full screen, on the frame clock.
    pointer_moved: Option<f64>,
}

impl CrewState {
    pub(super) fn new(config: &AppConfig) -> Self {
        let (ui, skipped) = CrewUi::read(config.mtc.as_ref());
        if !skipped.is_empty() {
            tracing::warn!(target: "xgview::mtc", ?skipped, "crew screen settings this build does not know");
        }
        Self {
            ui,
            saved: SavedLayouts::of(config),
            asking: false,
            held: false,
            answered: false,
            pointer_moved: None,
        }
    }

    pub(super) fn holds_close(&self) -> bool {
        self.held
    }
}

/// What the question about an unsaved layout was answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Save,
    Discard,
    Stay,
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

    /// Stands between a close request and the end of the program while a layout is
    /// unsaved. Returns whether the program has to stay up for now.
    ///
    /// Run at the top of the frame: the two places that act on a close request
    /// stop the cameras, and must not run before the question is answered.
    pub(super) fn mtc_hold_close(&mut self, ctx: &egui::Context) -> bool {
        self.crew.held = self.mtc_ask_before_closing(ctx);
        self.crew.held
    }

    fn mtc_ask_before_closing(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input(|input| input.viewport().close_requested()) && !self.crew.answered {
            if !self.mtc_layout_is_draft() {
                return false;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.crew.asking {
                self.crew.asking = true;
                // Closed from the taskbar: the question has to be seen.
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        if !self.crew.asking {
            return false;
        }
        if let Some(answer) = Self::mtc_ask_about_layout(ctx) {
            self.crew.asking = false;
            if answer == Closing::Save {
                self.mtc_save_layout();
            }
            // A layout that could not be written has said so on screen. Closing
            // now would lose it after the viewer asked for it to be kept.
            let kept = answer == Closing::Save && !self.dirty;
            if kept || answer == Closing::Discard {
                self.crew.answered = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // Nothing behind the question may act on this frame's input. The buttons
        // above have already been answered by it.
        ctx.input_mut(|input| input.events.clear());
        ctx.request_repaint();
        true
    }

    fn mtc_ask_about_layout(ctx: &egui::Context) -> Option<Closing> {
        let mut answer = None;
        egui::Modal::new(Id::new("mtc-unsaved-layout")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Save this layout?");
            ui.add_space(theme::space::S);
            ui.label("You changed the layout. If you don't save it, the last saved one comes back next time.");
            ui.add_space(theme::space::S * 2.0);
            ui.horizontal(|ui| {
                for (text, closing) in [
                    ("Save and close", Closing::Save),
                    ("Close without saving", Closing::Discard),
                    ("Cancel", Closing::Stay),
                ] {
                    if ui.button(text).clicked() {
                        answer = Some(closing);
                    }
                }
            });
        });
        ctx.input(|input| {
            if input.key_pressed(Key::Escape) {
                answer = Some(Closing::Stay);
            }
        });
        answer
    }

    /// In full screen the bar goes away and a mouse alone could not find it
    /// again. Moving the mouse shows this button over the picture instead; it
    /// takes no room, so the cameras do not move.
    pub(super) fn mtc_leave_fullscreen_button(&mut self, ctx: &egui::Context) {
        if !self.fullscreen || self.crew.ui.toolbar.is_none() {
            self.crew.pointer_moved = None;
            return;
        }
        if ctx.input(|input| input.pointer.is_moving()) {
            self.crew.pointer_moved = Some(self.time);
        }
        let shown = self.crew.pointer_moved.is_some_and(|at| self.time - at < LEAVE_FULLSCREEN_SECS);
        if !shown {
            return;
        }
        let button = egui::Area::new(Id::new("mtc-leave-fullscreen"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_TOP, vec2(-12.0, 12.0))
            .show(ctx, |ui| {
                ui.add(egui::Button::new(RichText::new("Leave full screen").size(16.0)).min_size(vec2(150.0, 36.0)))
            })
            .inner;
        if button.contains_pointer() {
            // Resting on it is about to press it.
            self.crew.pointer_moved = Some(self.time);
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if button.clicked() {
            self.crew.pointer_moved = None;
            self.set_fullscreen(ctx, false);
        }
        ctx.request_repaint_after(Duration::from_millis(200));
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
