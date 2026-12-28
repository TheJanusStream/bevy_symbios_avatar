//! The panel of an animal of the families: which species it is, how it differs
//! from it, and what it wears.

use bevy::color::{LinearRgba, Srgba};
use bevy_egui::egui;
use symbios_avatar::AnimalParams;
use symbios_avatar::animal::species::{Born, Family, Species};
use symbios_avatar::animal::{HEADS, TAILS_MOST, coats};
use symbios_avatar::extras::{self, Extra};
use symbios_avatar::plan::Cross;

use super::{axis, chooser, free_colour, next_marks, signed};

/// An animal's body: its species, what it is crossed with, how many heads and
/// tails it has, and the sliders that bend all of it.
pub(super) fn body(ui: &mut egui::Ui, params: &mut AnimalParams) -> bool {
    let mut changed = false;
    if !params.is_understood() {
        ui.small(format!(
            "\"{}\" is a species this build does not know: a {} stands in for it, and the name \
             is kept until another is picked",
            params.species,
            params.kind().name
        ));
    }
    let mut family = params.kind().family;
    if chooser(ui, "family", &mut family, &Family::all(), Family::name)
        && let Some(first) = family.species().next()
    {
        params.become_species(first);
        changed = true;
    }
    changed |= species_row(ui, params);
    changed |= cross(ui, params);

    let traits = &mut params.traits;
    changed |= axis(ui, "young", &mut traits.young, 0.0..=1.0);
    for (name, value) in [
        ("size", &mut traits.size),
        ("stout", &mut traits.heft),
        ("long", &mut traits.long),
        ("legs", &mut traits.legs),
        ("neck", &mut traits.neck),
        ("head", &mut traits.head),
        ("muzzle", &mut traits.muzzle),
        ("eyes", &mut traits.eyes),
        ("ears", &mut traits.ears),
        ("tail", &mut traits.tail),
        ("fur", &mut traits.fur),
    ] {
        changed |= signed(ui, name, value);
    }
    let own = params.kind();
    changed |= count(ui, "heads", &mut params.heads, own.heads, HEADS);
    changed |= count(ui, "tails", &mut params.tails, own.tails, TAILS_MOST);
    changed
}

fn species_row(ui: &mut egui::Ui, params: &mut AnimalParams) -> bool {
    let kind = params.kind();
    let known = params.is_understood();
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.label("species");
        for other in kind.family.species() {
            let own = known && other.name == kind.name;
            if ui.selectable_label(own, other.name).clicked() && !own {
                picked = Some(other);
            }
        }
    });
    if let Some(picked) = picked {
        params.become_species(picked);
    }
    picked.is_some()
}

/// Another species of its family, and how far it goes toward it. A new cross
/// starts half way.
fn cross(ui: &mut egui::Ui, params: &mut AnimalParams) -> bool {
    let kind = params.kind();
    let with = params.crossed().map(|(other, _)| other);
    let others: Vec<&'static Species> = kind
        .family
        .species()
        .filter(|other| other.name != kind.name)
        .collect();
    if others.is_empty() {
        return false;
    }
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label("crossed with");
        if ui.selectable_label(with.is_none(), "nothing").clicked() && with.is_some() {
            params.cross = None;
            changed = true;
        }
        for other in others {
            let own = with.is_some_and(|with| with.name == other.name);
            if ui.selectable_label(own, other.name).clicked() && !own {
                params.cross = Some(Cross {
                    with: other.name.into(),
                    share: 0.5,
                });
                changed = true;
            }
        }
    });
    if with.is_some()
        && let Some(cross) = &mut params.cross
    {
        // Not to nought: that is no cross, and the slider would go with it.
        changed |= axis(ui, "how far", &mut cross.share, 0.001..=1.0);
    }
    changed
}

/// How many of a part there are. As many as its species has is stored as
/// nought, so that a change of species brings its own.
fn count(ui: &mut egui::Ui, name: &str, stored: &mut u8, own: u8, most: u8) -> bool {
    let mut shown = if *stored == 0 { own } else { *stored };
    let moved = ui
        .add(egui::Slider::new(&mut shown, 1..=most).text(name))
        .changed();
    let new = if shown == own { 0 } else { shown };
    if !moved || new == *stored {
        return false;
    }
    *stored = new;
    true
}

/// What its species is born with, horns or a mane or wings: to be changed, which
/// puts the piece on the record as it is, or taken away and given back.
pub(super) fn born(
    ui: &mut egui::Ui,
    kinds: &[&'static extras::Kind],
    own: &[Born],
    worn: &mut Vec<Extra>,
) -> bool {
    let mut changed = false;
    for own in own {
        let Some(kind) = kinds.iter().find(|kind| kind.name == own.kind) else {
            continue;
        };
        let taken = worn
            .iter()
            .position(|piece| piece.kind == own.kind && piece.style == extras::NONE);
        if taken.is_none() && worn.iter().any(|piece| piece.kind == own.kind) {
            continue;
        }
        ui.push_id(own.kind, |ui| {
            ui.horizontal_wrapped(|ui| {
                let style = kind.style(own.style).or(kind.styles.first());
                let label = style.map_or("", |style| style.label);
                if let Some(at) = taken {
                    ui.label(format!("born with {}: taken away", kind.label));
                    if ui.small_button("give back").clicked() {
                        worn.remove(at);
                        changed = true;
                    }
                    return;
                }
                ui.label(format!("born with {}: {label}", kind.label));
                let room = worn.len() < extras::MOST;
                if ui
                    .add_enabled(room, egui::Button::new("change").small())
                    .clicked()
                {
                    worn.push(own.extra());
                    changed = true;
                }
                if ui
                    .add_enabled(room, egui::Button::new("take away").small())
                    .clicked()
                {
                    worn.push(Extra::new(own.kind, extras::NONE));
                    changed = true;
                }
            });
        });
    }
    changed
}

/// An animal's coat: the ones its species wears, everybody else's, where the
/// patches, spots and stripes of it lie, and colours of its own over any of them.
pub(super) fn coat(ui: &mut egui::Ui, params: &mut AnimalParams) -> bool {
    let mut changed = false;
    egui::CollapsingHeader::new("coat").show(ui, |ui| {
        let own = params.kind().coats;
        let worn = coats::named(&params.coat).unwrap_or(&own[0]).name;
        let mut row = |ui: &mut egui::Ui, label: &str, names: &[&'static str]| {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                for &name in names {
                    if ui.selectable_label(name == worn, name).clicked() && name != worn {
                        params.coat = name.into();
                        changed = true;
                    }
                }
            });
        };
        let usual: Vec<_> = own.iter().map(|coat| coat.name).collect();
        let others: Vec<_> = coats::ALL
            .iter()
            .map(|coat| coat.name)
            .filter(|name| !usual.contains(name))
            .collect();
        row(ui, "its own", &usual);
        row(ui, "of others", &others);
        ui.horizontal(|ui| {
            ui.label("where its marks lie");
            if ui.button("lay them anew").clicked() {
                params.marks = next_marks(params.marks);
                changed = true;
            }
            if params.marks != 0 && ui.button("as the coat is shown").clicked() {
                params.marks = 0;
                changed = true;
            }
        });

        let inks = params.dressed().inks;
        let iris = params.kind().iris[0];
        let colours = &mut params.colours;
        for (name, stored, shown) in [
            ("ground", &mut colours.ground, painted(inks[0])),
            ("dark", &mut colours.dark, painted(inks[1])),
            ("light", &mut colours.light, painted(inks[2])),
            ("warm", &mut colours.warm, painted(inks[3])),
            ("nose and lips", &mut colours.leather, painted(inks[4])),
            ("eyes", &mut colours.iris, iris),
        ] {
            changed |= colour(ui, name, stored, shown);
        }
    });
    changed
}

/// A colour of its own over the coat's, and the way back to the coat's.
fn colour(ui: &mut egui::Ui, name: &str, stored: &mut Option<[f32; 3]>, follows: [f32; 3]) -> bool {
    let mut changed = false;
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            let mut shown = stored.unwrap_or(follows);
            if free_colour(ui, &mut shown) {
                *stored = Some(shown);
                changed = true;
            }
            if stored.is_some() && ui.button("the coat's").clicked() {
                *stored = None;
                changed = true;
            }
        });
    });
    changed
}

/// A coat's ink, which is linear light, as the sRGB the pickers show.
fn painted(ink: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = ink;
    let shown = Srgba::from(LinearRgba::rgb(r, g, b));
    [shown.red, shown.green, shown.blue]
}

#[cfg(test)]
mod tests {
    use symbios_avatar::animal::species;
    use symbios_avatar::{Archetype, AvatarRecord, LockSet};

    use super::super::tests::{centre, headless_frame, labels, offered, press};
    use super::super::{identity, triangle_ceiling};
    use super::*;

    /// Frames of an animal's body and coat with every section open.
    struct Panel {
        ctx: egui::Context,
        params: AnimalParams,
    }

    impl Panel {
        fn of(params: AnimalParams) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
            Self { ctx, params }
        }

        /// One frame: what stands on it and where, and whether it says it
        /// changed anything.
        fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<(String, egui::Rect)>, bool) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 3000.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let (mut changed, params) = (false, &mut self.params);
            let output = headless_frame(&self.ctx, input, |ui| {
                changed |= body(ui, params);
                changed |= coat(ui, params);
            });
            let update = output.platform_output.accesskit_update;
            let nodes = update.expect("AccessKit is on").nodes;
            let shown = nodes.iter().filter_map(|(_, node)| {
                let text = node.label().or(node.value())?;
                let at = node.bounds()?;
                let rect = egui::Rect::from_min_max(centre(at.x0, at.y0), centre(at.x1, at.y1));
                Some((text.to_owned(), rect))
            });
            (shown.collect(), changed)
        }

        /// Clicks the topmost thing of this name.
        fn click(&mut self, label: &str) -> bool {
            self.frame(Vec::new());
            let (shown, _) = self.frame(Vec::new());
            let at = shown
                .iter()
                .filter(|(text, _)| text == label)
                .map(|(_, rect)| rect.center())
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no {label}: {shown:?}"));
            self.frame(vec![egui::Event::PointerMoved(at), press(at, true)]);
            self.frame(vec![press(at, false)]).1
        }

        fn shows(&mut self, label: &str) -> bool {
            self.frame(Vec::new());
            self.frame(Vec::new())
                .0
                .iter()
                .any(|(text, _)| text == label)
        }
    }

    /// An animal with every axis off its species' and every colour its own.
    fn fiddled() -> AnimalParams {
        let mut own = AnimalParams {
            cross: Some(Cross {
                with: species::RED_FOX.name.into(),
                share: 0.437,
            }),
            coat: "merle".into(),
            marks: 54_321,
            heads: 2,
            tails: 4,
            ..AnimalParams::of(&species::CORGI)
        };
        own.traits.young = 0.313;
        let traits = &mut own.traits;
        for (slider, i) in [
            &mut traits.size,
            &mut traits.heft,
            &mut traits.long,
            &mut traits.legs,
            &mut traits.neck,
            &mut traits.head,
            &mut traits.muzzle,
            &mut traits.eyes,
            &mut traits.ears,
            &mut traits.tail,
            &mut traits.fur,
        ]
        .into_iter()
        .zip(0u8..)
        {
            *slider = -0.777 + 0.123 * f32::from(i);
        }
        let colours = &mut own.colours;
        for (colour, i) in [
            &mut colours.ground,
            &mut colours.dark,
            &mut colours.light,
            &mut colours.warm,
            &mut colours.leather,
            &mut colours.iris,
        ]
        .into_iter()
        .zip(0u8..)
        {
            let at = 0.101 * f32::from(i + 1);
            *colour = Some([at, at + 0.1, at + 0.2]);
        }
        own
    }

    /// What is stored between two steps of a slider, or as a colour no picker
    /// shows exactly, stays as it is until somebody moves it.
    #[test]
    fn the_panel_writes_nothing_merely_by_being_drawn() {
        for own in [fiddled(), AnimalParams::default()] {
            let mut record = AvatarRecord::new("Rover", Archetype::Animal(own));
            record.sanitize();
            let Archetype::Animal(own) = record.archetype else {
                panic!("an animal");
            };
            let mut panel = Panel::of(own.clone());
            for _ in 0..4 {
                assert!(!panel.frame(Vec::new()).1, "a frame said it changed");
            }
            assert_eq!(panel.params, own);
        }
    }

    /// Every axis on the page has its slider, by the name it is known by.
    #[test]
    fn every_axis_of_an_animal_is_offered() {
        let mut panel = Panel::of(fiddled());
        for label in [
            "young",
            "size",
            "stout",
            "long",
            "legs",
            "neck",
            "head",
            "muzzle",
            "eyes",
            "ears",
            "tail",
            "fur",
            "heads",
            "tails",
            "how far",
            "ground",
            "dark",
            "light",
            "warm",
            "nose and lips",
        ] {
            assert!(panel.shows(label), "no {label}");
        }
        for species in Family::Dogs.species() {
            assert!(panel.shows(species.name), "no {}", species.name);
        }
        for coat in &coats::ALL {
            assert!(panel.shows(coat.name), "no {}", coat.name);
        }
    }

    #[test]
    fn another_species_is_picked_and_the_sliders_stay() {
        let mut own = AnimalParams::of(&species::GREY_WOLF);
        own.traits.legs = -0.5;
        let traits = own.traits;
        let mut panel = Panel::of(own);
        assert!(panel.click(species::CORGI.name));
        assert_eq!(panel.params.species, species::CORGI.name);
        assert_eq!(panel.params.traits, traits);
    }

    #[test]
    fn a_cross_goes_on_half_way_and_comes_off_again() {
        let mut panel = Panel::of(AnimalParams::of(&species::THREE_HEADS));
        assert!(!panel.shows("how far"));
        // The species' own row stands above the row it is crossed from: the
        // lower one of the two is meant.
        let (shown, _) = panel.frame(Vec::new());
        let at = shown
            .iter()
            .filter(|(text, _)| text == species::RED_FOX.name)
            .map(|(_, rect)| rect.center())
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .expect("a fox to cross with");
        panel.frame(vec![egui::Event::PointerMoved(at), press(at, true)]);
        assert!(panel.frame(vec![press(at, false)]).1);
        let (other, share) = panel.params.crossed().expect("a cross");
        assert_eq!((other.name, share), (species::RED_FOX.name, 0.5));
        assert!(panel.shows("how far"));
        assert!(panel.click("nothing"));
        assert_eq!(panel.params.cross, None);
    }

    /// As many heads as the species has is stored as none of its own, so the
    /// next species brings as many as it has.
    #[test]
    fn a_count_like_the_species_is_not_stored() {
        let mut stored = 0;
        let frame = |stored: &mut u8| {
            let mut changed = false;
            labels(|ui| changed |= count(ui, "heads", stored, 3, HEADS));
            changed
        };
        assert!(!frame(&mut stored));
        assert_eq!(stored, 0);
        let mut panel = Panel::of(AnimalParams {
            heads: 5,
            ..AnimalParams::of(&species::THREE_HEADS)
        });
        assert!(panel.click(species::GREY_WOLF.name));
        assert_eq!(panel.params.heads, 0);
    }

    #[test]
    fn a_coat_of_another_species_is_put_on_and_its_colour_goes_back() {
        let mut panel = Panel::of(AnimalParams::default());
        assert!(panel.click(coats::RED_FOX.name));
        assert_eq!(panel.params.coat, coats::RED_FOX.name);
        panel.params.colours.ground = Some([0.1, 0.2, 0.3]);
        assert!(panel.click("the coat's"));
        assert_eq!(panel.params.colours.ground, None);
    }

    #[test]
    fn a_coats_marks_are_laid_anew_and_put_back() {
        let mut panel = Panel::of(AnimalParams::of(&species::COW));
        assert!(!panel.shows("as the coat is shown"));
        assert!(panel.click("lay them anew"));
        let first = panel.params.marks;
        assert!(panel.click("lay them anew"));
        assert!(first != 0 && panel.params.marks != first);
        assert!(panel.click("as the coat is shown"));
        assert_eq!(panel.params.marks, 0);
    }

    /// A species of a newer build keeps its name until another is picked, and
    /// its stand-in can be picked too.
    #[test]
    fn a_species_of_a_newer_build_is_kept_and_said() {
        let own = AnimalParams {
            species: "manticore".into(),
            ..AnimalParams::default()
        };
        let mut panel = Panel::of(own);
        let (shown, changed) = panel.frame(Vec::new());
        assert!(!changed);
        assert!(shown.iter().any(|(text, _)| text.contains("manticore")));
        assert_eq!(panel.params.species, "manticore");
        assert!(panel.click(species::GREY_WOLF.name));
        assert_eq!(panel.params.species, species::GREY_WOLF.name);
    }

    /// Of the sections every body has, an animal is offered those it uses, and
    /// no lock on what it never rolls.
    #[test]
    fn an_animal_is_offered_what_it_has() {
        let mut record = AvatarRecord::new("Rover", Archetype::Animal(AnimalParams::default()));
        let shown = offered(&mut record);
        assert!(shown.iter().any(|label| label == "coat"), "{shown:?}");
        assert!(shown.iter().any(|label| label == "extras"), "{shown:?}");
        for section in ["skin", "eyes", "face", "hair", "outfit"] {
            assert!(
                !shown.iter().any(|label| label == section),
                "{section}: {shown:?}"
            );
        }
        let shown = labels(|ui| {
            identity(ui, &mut record);
        });
        for lock in ["fur", "colouring", "head"] {
            assert!(
                shown.iter().any(|label| label == lock),
                "no {lock}: {shown:?}"
            );
        }
        for lock in ["hair", "outfit"] {
            assert!(
                !shown.iter().any(|label| label == lock),
                "{lock}: {shown:?}"
            );
        }
    }

    /// What a species is born with can be changed, taken away and given back;
    /// a record says nothing of it until then.
    #[test]
    fn what_it_is_born_with_is_changed_taken_away_and_given_back() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
        let mut record = AvatarRecord::new(
            "Ivory",
            Archetype::Animal(AnimalParams::of(&species::UNICORN)),
        );
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 3000.0));
        let frame = |record: &mut AvatarRecord, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut changed = false;
            let output = headless_frame(&ctx, input, |ui| {
                changed |= super::super::extra_axes(ui, record);
            });
            let nodes = output.platform_output.accesskit_update.expect("on").nodes;
            let shown: Vec<_> = nodes
                .iter()
                .filter_map(|(_, node)| {
                    let at = node.bounds()?;
                    let text = node.label().or(node.value())?;
                    Some((text.to_owned(), centre(at.x0, at.y0), centre(at.x1, at.y1)))
                })
                .collect();
            (shown, changed)
        };
        let click = |record: &mut AvatarRecord, label: &str| {
            frame(record, Vec::new());
            let (shown, _) = frame(record, Vec::new());
            let at = shown
                .iter()
                .filter(|(text, ..)| text == label)
                .map(|&(_, low, high)| low + (high - low) * 0.5)
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no {label}: {shown:?}"));
            frame(record, vec![egui::Event::PointerMoved(at), press(at, true)]);
            assert!(frame(record, vec![press(at, false)]).1, "{label}");
        };
        // The horn stands first of what a unicorn is born with.
        let horn = &species::UNICORN.born[0];
        click(&mut record, "take away");
        assert_eq!(record.extras, [Extra::new(horn.kind, extras::NONE)]);
        click(&mut record, "give back");
        assert!(record.extras.is_empty());
        click(&mut record, "change");
        assert_eq!(record.extras, [horn.extra()]);
        click(&mut record, "take off");
        assert_eq!(record.extras, [Extra::new(horn.kind, extras::NONE)]);
        click(&mut record, "give back");
        click(&mut record, "change");
        click(&mut record, "as it was born");
        assert!(record.extras.is_empty());
    }

    /// A body drawn for a species stays under the ceiling the readout names.
    #[test]
    fn a_rolled_animal_stays_under_its_ceiling() {
        let config = symbios_avatar::AvatarConfig {
            atlas: 64,
            ..Default::default()
        };
        for seed in 0..12 {
            let mut record = AvatarRecord::new("Rover", Archetype::Animal(AnimalParams::default()));
            record.locks = LockSet::NONE;
            record.reroll(seed);
            let avatar = symbios_avatar::Avatar::build_with(&record, &config).expect("builds");
            assert!(avatar.budget.tris <= triangle_ceiling(&record.archetype));
        }
    }
}
