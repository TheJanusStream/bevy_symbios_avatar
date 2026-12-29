//! Choices of which only one holds: a menu each, closed on what is picked.
//!
//! A row of buttons is good for two of them. Of a hundred coats, or the wardrobe,
//! it was a wall between one slider and the next.

use bevy_egui::egui;

use super::swatch;

/// How wide a closed menu is and how high an open one grows before it scrolls, in
/// points.
const WIDE: f32 = 130.0;
const HIGH: f32 = 420.0;

/// The lines of a menu that belong together, under a word of their own: `""` for
/// none.
pub(super) type Group<'a, T> = (&'a str, Vec<(&'a str, T)>);

/// A menu, `label` beside it. Closed it shows the line that is `picked`, or
/// `otherwise` where none is; open it stands at that line. What was picked in its
/// place, if anything was.
pub(super) fn choice<T>(
    ui: &mut egui::Ui,
    label: &str,
    otherwise: &str,
    groups: Vec<Group<T>>,
    picked: impl Fn(&T) -> bool,
) -> Option<T> {
    let shown = groups
        .iter()
        .flat_map(|(_, lines)| lines)
        .find(|(_, value)| picked(value))
        .map_or(otherwise, |(name, _)| *name)
        .to_owned();
    let was_open = egui::ComboBox::is_open(ui.ctx(), ui.make_persistent_id(label));
    let mut taken = None;
    egui::ComboBox::new(label, label)
        .selected_text(shown)
        .width(WIDE)
        .height(HIGH)
        .show_ui(ui, |ui| {
            for (word, lines) in groups {
                if !word.is_empty() && !lines.is_empty() {
                    ui.small(word);
                }
                for (name, value) in lines {
                    let own = picked(&value);
                    let line = ui.selectable_label(own, name);
                    if own && !was_open {
                        line.scroll_to_me(Some(egui::Align::Center));
                    }
                    if line.clicked() && !own {
                        taken = Some(value);
                    }
                }
            }
        });
    taken
}

/// Colours to begin from: a word for them, where along their ramp they are taken,
/// and the ramp.
pub(super) struct Ramp<'a> {
    pub(super) word: &'a str,
    pub(super) stops: u16,
    pub(super) paint: &'a dyn Fn(f32) -> [f32; 3],
}

/// Quick picks of a colour in a menu of swatches, a row a ramp: the one picked, and
/// where on its ramp it is. The one `worn` says it is wears a mark.
pub(super) fn presets(
    ui: &mut egui::Ui,
    id: &str,
    ramps: &[Ramp],
    worn: impl Fn([f32; 3], f32) -> bool,
) -> Option<([f32; 3], f32)> {
    let mut taken = None;
    egui::ComboBox::from_id_salt((id, "presets"))
        .selected_text("presets")
        .width(0.0)
        .height(HIGH)
        .show_ui(ui, |ui| {
            for ramp in ramps {
                ui.small(ramp.word);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for stop in 0..ramp.stops {
                        let at = f32::from(stop) / f32::from((ramp.stops - 1).max(1));
                        let tone = (ramp.paint)(at);
                        let own = worn(tone, at);
                        let button = egui::Button::new(if own { "•" } else { " " })
                            .fill(swatch(symbios_avatar::Vec3::from_array(tone)))
                            .min_size(egui::vec2(20.0, 20.0));
                        let name = format!("{} {at:.2}", ramp.word);
                        let button = ui.add(button).on_hover_text(&name);
                        // Its colour says what it is to nobody who cannot see it.
                        button.widget_info(|| {
                            egui::WidgetInfo::selected(egui::WidgetType::Button, true, own, &name)
                        });
                        if button.clicked() {
                            taken = Some((tone, at));
                        }
                    }
                });
            }
        });
    taken
}
