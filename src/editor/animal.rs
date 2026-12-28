//! The panel of an animal: which species it is, how it differs from it, and
//! what it wears.
//!
//! **What does nothing on a species is not drawn.** The record has the same
//! fields for a horse, a heron and a bat, and the engine reads each as far as
//! the body has a use for it: a duck has no crest to lengthen, no bird grows a
//! second head, and a coat without a warm tone has nowhere to show one. What is
//! left out is read off the engine's own data, never off a list of names, and
//! `what_is_not_offered_does_nothing` builds the bodies to hold it to that. A
//! value that is stored and not drawn stays as it is.

use bevy::color::{LinearRgba, Srgba};
use bevy_egui::egui;
use symbios_avatar::AnimalParams;
use symbios_avatar::animal::coat::{Coat, Ink, Place};
use symbios_avatar::animal::species::{Born, Covering, Family, Species};
use symbios_avatar::animal::{HEADS, TAILS_MOST, coats};
use symbios_avatar::extras::{self, Extra, Slider};
use symbios_avatar::plan::{Cross, WingedFamily};

use super::{axis, free_colour, next_marks, signed};

/// Whether a family stands in a row.
type Holds = fn(Family) -> bool;

/// The rows the families stand in, by what the engine says of each: a family
/// more finds its row by itself.
const GROUPS: [(&str, Holds); 4] = [
    ("on four legs", |family| {
        !family.flies() && !family.is_scaled()
    }),
    ("with scales", Family::is_scaled),
    ("birds", Family::is_bird),
    ("bats and gliders", |family| family.webbed().is_some()),
];

/// What the panel calls the cover of an animal, which its section has for a name.
/// Said of the species ([`Species::covering`]), because a family may have a bare
/// one among furred ones.
fn word(cover: Covering) -> &'static str {
    match cover {
        // A hedgehog has hair where it has no spines, and those are a piece.
        Covering::Hair | Covering::Spines => "coat",
        Covering::Feathers => "plumage",
        Covering::Scales => "scales",
        Covering::Skin => "skin",
    }
}

/// What `fur` is called on it: how long its hair is, or how full its feathers.
/// Nothing on one that has neither, where nobody sees what it does.
pub(super) fn fullness(cover: Covering) -> Option<&'static str> {
    if cover == Covering::Feathers {
        Some("feathers")
    } else {
        cover.has_fur().then_some("fur")
    }
}

/// Where that section is, as the note on what an animal has not says it.
pub(super) fn elsewhere(cover: Covering) -> String {
    let word = word(cover);
    if cover == Covering::Scales {
        format!("Its {word} have a section of their own.")
    } else {
        format!("Its {word} has a section of its own.")
    }
}

/// The button that gives a colour back to the coat, the scales, the skin.
fn back_to(cover: Covering) -> String {
    let word = word(cover);
    if cover == Covering::Scales {
        format!("the {word}'")
    } else {
        format!("the {word}'s")
    }
}

/// The button that lays the marks as they are without a change.
fn as_shown(cover: Covering) -> String {
    let is = if cover == Covering::Scales {
        "are"
    } else {
        "is"
    };
    format!("as the {} {is} shown", word(cover))
}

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
    changed |= family_rows(ui, params);
    changed |= species_row(ui, params);
    changed |= cross(ui, params);

    changed |= axis(ui, "young", &mut params.traits.young, 0.0..=1.0);
    for (name, value) in sliders(params) {
        changed |= signed(ui, name, value);
    }
    // A bird is built with the one head and the one tail it has.
    let own = params.kind();
    if !own.family.is_bird() {
        changed |= count(ui, "heads", &mut params.heads, own.heads, HEADS);
        changed |= count(ui, "tails", &mut params.tails, own.tails, TAILS_MOST);
    }
    changed
}

/// The sliders that do something on this animal, each by what it does there.
///
/// On a bird `muzzle` is its beak and `ears` the feathers that stand off its
/// head, or off its neck where it has none on its head; a bird with neither has
/// no slider for them. What has scales or a salamander's skin has no ear that
/// stands off its head, and no hair.
fn sliders(params: &mut AnimalParams) -> Vec<(&'static str, &mut f32)> {
    let kind = params.kind();
    let bird = kind.bird.is_some();
    let fullness = fullness(kind.covering());
    let ears = if bird {
        crest(params)
    } else {
        kind.scaled.is_none().then_some("ears")
    };
    let traits = &mut params.traits;
    let mut all = vec![
        ("size", &mut traits.size),
        ("stout", &mut traits.heft),
        ("long", &mut traits.long),
        ("legs", &mut traits.legs),
        ("neck", &mut traits.neck),
        ("head", &mut traits.head),
        (if bird { "beak" } else { "muzzle" }, &mut traits.muzzle),
        ("eyes", &mut traits.eyes),
    ];
    if let Some(ears) = ears {
        all.push((ears, &mut traits.ears));
    }
    all.push(("tail", &mut traits.tail));
    if let Some(fullness) = fullness {
        all.push((fullness, &mut traits.fur));
    }
    all
}

/// What the feathers are called that `ears` lengthens on a bird, if it has any:
/// a crest from the back of the skull on, and hackles on the upper half of the
/// neck. What is rooted lower goes with the tail.
fn crest(params: &AnimalParams) -> Option<&'static str> {
    const NECK: f32 = 1.5;
    const SKULL: f32 = 2.0;
    // The animal's and not the species': a cross has the feathers of the nearer.
    let bird = params.animal().bird?;
    let highest = bird
        .sprays
        .iter()
        .map(|spray| spray.first.at[0])
        .fold(0.0, f32::max);
    if highest >= SKULL {
        Some("crest")
    } else {
        (highest > NECK).then_some("hackles")
    }
}

/// The families in their groups, a row each. A family picked is its first
/// species.
fn family_rows(ui: &mut egui::Ui, params: &mut AnimalParams) -> bool {
    let own = params.kind().family;
    let known = params.is_understood();
    let families = Family::all();
    let mut picked = None;
    for (group, holds) in GROUPS {
        ui.horizontal_wrapped(|ui| {
            ui.small(group);
            for &family in families.iter().filter(|family| holds(**family)) {
                let own = known && family == own;
                if ui.selectable_label(own, family.name()).clicked() && !own {
                    picked = Some(family);
                }
            }
        });
    }
    let Some(first) = picked.and_then(|family| family.species().next()) else {
        return false;
    };
    params.become_species(first);
    true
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

/// The wings a scaled body folds, which the engine tells by these styles too, and
/// those a furred one does.
const LEATHER: [&str; 3] = ["dragon", "demon", "bat"];
const FEATHERED: [&str; 4] = ["angel", "raven", "hawk", "phoenix"];

/// Whether a piece is one that only an animal grows: hair, a beak, a trunk.
fn is_beastly(kind: &str) -> bool {
    !extras::kinds().any(|known| known.name == kind)
}

/// Whether a piece of this kind grows on a species. Of those that only an animal
/// grows a scaled body has room for hair alone: the others are seated on the hide
/// it does not have.
pub(super) fn grows(on: &Species, kind: &extras::Kind) -> bool {
    on.scaled.is_none() || matches!(kind.name, "mane" | "brush") || !is_beastly(kind.name)
}

/// Whether a piece is of the animal's own skin, in its coat, and has no colour to
/// pick.
pub(super) fn is_skin(kind: &str, style: &str) -> bool {
    kind == "trunk" || (kind, style) == ("tail end", "paddle")
}

/// Whether a piece shines of itself on a species when it is told to. What is made
/// in colours alone, skin and hair and dust on a wing, has nothing to shine with.
pub(super) fn can_glow(on: &Species, kind: &str, style: &str) -> bool {
    let dull = match kind {
        "antennae" => matches!(style, "bug" | "moth"),
        "wings" if on.scaled.is_none() && FEATHERED.contains(&style) => true,
        "wings" => {
            LEATHER.contains(&style)
                || matches!(style, "hawk" | "butterfly" | "morpho" | "moth" | "skeletal")
        }
        _ => is_beastly(kind),
    };
    !dull
}

/// Whether a slider the catalogue lists for a style does nothing on a species.
///
/// Wings an animal folds open as wide as they are to fly on, with as many
/// fingers or feathers as they are folded with, whatever a person's do that stand
/// open; and a mane that stands neither falls nor waves.
pub(super) fn is_idle(on: &Species, kind: &str, style: &str, slider: Slider) -> bool {
    let idle: &[Slider] = match kind {
        "mane" if style == "standing" => &[Slider::Size, Slider::Curve],
        "wings" if on.scaled.is_some() && LEATHER.contains(&style) => {
            &[Slider::Spread, Slider::Detail]
        }
        "wings" if on.scaled.is_none() && FEATHERED.contains(&style) => {
            &[Slider::Spread, Slider::Detail, Slider::Twist]
        }
        _ => &[],
    };
    idle.contains(&slider)
}

/// An animal's coat: the ones its species wears, those of others that are drawn
/// for a body like it, where the patches, spots and stripes of it lie, and
/// colours of its own over any of them. The `pieces` put on it may take theirs
/// from its.
pub(super) fn coat(ui: &mut egui::Ui, params: &mut AnimalParams, pieces: &[Extra]) -> bool {
    let mut changed = false;
    let cover = params.kind().covering();
    // One section whatever it is called, so it stays open from a wolf to a hen.
    let header = egui::CollapsingHeader::new(word(cover)).id_salt("coat");
    header.show(ui, |ui| {
        let own = params.kind().coats;
        let worn = coats::named(&params.coat).unwrap_or(&own[0]);
        let fitting = coats::fitting(params.kind());
        let mut row = |ui: &mut egui::Ui, label: &str, names: &[&'static str]| {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                for &name in names {
                    if ui.selectable_label(name == worn.name, name).clicked() && name != worn.name {
                        params.coat = name.into();
                        changed = true;
                    }
                }
            });
        };
        let usual: Vec<_> = own.iter().map(|coat| coat.name).collect();
        // A wolf's coat has no word for a flight feather, so a bird is offered
        // the birds'. One that a record brings all the same is shown as worn.
        let mut others: Vec<_> = fitting
            .iter()
            .map(|coat| coat.name)
            .filter(|name| !usual.contains(name))
            .collect();
        if !usual.contains(&worn.name) && !others.contains(&worn.name) {
            others.insert(0, worn.name);
        }
        row(ui, "its own", &usual);
        row(ui, "of others", &others);
        if is_marked(&params.dressed()) {
            ui.horizontal(|ui| {
                ui.label("where its marks lie");
                if ui.button("lay them anew").clicked() {
                    params.marks = next_marks(params.marks);
                    changed = true;
                }
                if params.marks != 0 && ui.button(as_shown(cover)).clicked() {
                    params.marks = 0;
                    changed = true;
                }
            });
        }

        let back = back_to(cover);
        for (name, stored, shown) in colours(params, pieces) {
            changed |= colour(ui, name, &back, stored, shown);
        }
    });
    changed
}

/// A colour somebody may choose: what it is called on this animal, the one of
/// its own, and what it has without.
type Choice<'a> = (&'static str, &'a mut Option<[f32; 3]>, [f32; 3]);

/// The colours that show on this animal in the coat it wears.
fn colours<'a>(params: &'a mut AnimalParams, worn: &[Extra]) -> Vec<Choice<'a>> {
    let coat = params.dressed();
    let kind = params.kind();
    let (family, iris) = (kind.family, kind.iris[0]);
    let lent = lent(kind, worn);
    let [ground, warm, bare] = if family.is_bird() {
        ["most of it", "second colour", "legs and bare skin"]
    } else if kind.scaled.is_some() {
        ["most of it", "second colour", "lips and lids"]
    } else if family.flies() {
        ["ground", "warm", "nose, lips and wings"]
    } else {
        ["ground", "warm", "nose and lips"]
    };
    let own = &mut params.colours;
    [
        (ground, Ink::Ground, &mut own.ground),
        ("dark", Ink::Dark, &mut own.dark),
        ("light", Ink::Light, &mut own.light),
        (warm, Ink::Warm, &mut own.warm),
        (bare, Ink::Leather, &mut own.leather),
    ]
    .into_iter()
    .filter(|(_, ink, _)| shows(&coat, kind, *ink) || lent.contains(ink))
    .map(|(name, ink, stored)| (name, stored, painted(coat.inks[ink as usize])))
    .chain([("eyes", &mut own.iris, iris)])
    .collect()
}

/// The colours of its coat that something else on an animal is drawn in: its mane
/// and the tuft of its tail in the dark one, quills in that and the light one, and
/// the leather wings of a scaled body in the dark one and the second. Not a piece
/// with a colour of its own.
fn lent(kind: &Species, worn: &[Extra]) -> Vec<Ink> {
    // Nothing is put on a bird.
    if kind.bird.is_some() {
        return Vec::new();
    }
    let taken = |own: &Born| worn.iter().any(|piece| piece.kind == own.kind);
    let born = kind.born.iter().filter(|own| !taken(own));
    let born: Vec<Extra> = born.map(Born::extra).collect();
    let mut lent = Vec::new();
    for piece in worn.iter().chain(&born) {
        if piece.style == extras::NONE {
            continue;
        }
        let (first, second) = (piece.colour.is_none(), piece.tip.is_none());
        match piece.kind.as_str() {
            "mane" | "brush" if first => lent.push(Ink::Dark),
            "quills" if kind.scaled.is_none() => {
                lent.extend(first.then_some(Ink::Dark));
                lent.extend(second.then_some(Ink::Light));
            }
            "wings"
                if kind.scaled.is_some()
                    && LEATHER.contains(&piece.style.as_str())
                    && first
                    && second =>
            {
                lent.extend([Ink::Dark, Ink::Warm]);
            }
            _ => {}
        }
    }
    lent
}

/// Whether a coat has a place for one of its colours on an animal of this
/// species.
fn shows(coat: &Coat, kind: &Species, ink: Ink) -> bool {
    let family = kind.family;
    let always = match ink {
        // What there is where nothing else lies, and bare skin, which is on all.
        Ink::Ground | Ink::Leather => true,
        // In every mane and at the end of many a tail.
        Ink::Dark => kind.covering().has_fur(),
        // A glider's sheet is as pale below as its belly.
        Ink::Light => family.webbed() == Some(WingedFamily::Glider),
        Ink::Warm => false,
    };
    always
        || coat.strokes.iter().any(|stroke| {
            // A feather with a colour of its own takes none of the coat's.
            stroke.ink == ink && !matches!(stroke.place, Place::Plume(_, _, Some(_)))
        })
}

/// Whether a coat has marks that lie otherwise on another animal: patches,
/// spots, stripes and every feather's own shade.
///
/// What is listed is what follows the body and lies on all of them alike, so a
/// place the engine learns counts as a mark until it is listed here: a button
/// too many, and never one missing.
fn is_marked(coat: &Coat) -> bool {
    !coat.strokes.iter().all(|stroke| {
        matches!(
            stroke.place,
            Place::Back
                | Place::Saddle(_)
                | Place::Spine(_)
                | Place::Under
                | Place::Bib
                | Place::Collar
                | Place::Socks(_)
                | Place::Cheeks
                | Place::Mask
                | Place::Bridge
                | Place::Muzzle
                | Place::Blaze(_)
                | Place::Brows
                | Place::Rims
                | Place::Ears
                | Place::EarsWithin
                | Place::TailFrom(_)
                | Place::TailTop
                | Place::Ticks
                | Place::Mane
                | Place::Hood
                | Place::Plumes
                | Place::Scales
                | Place::Below
                | Place::Goggles
                | Place::Yoke
                | Place::Hindlegs(_)
                | Place::Rump(_)
                | Place::Cross(_)
                | Place::Crest(_)
                | Place::Neck
                | Place::Snout(_)
                | Place::Flank
                | Place::Belt(_)
                | Place::EarSpots
                | Place::Lines
                | Place::EarTips(_)
                | Place::EyeStripes
                | Place::Bandit
                | Place::Rings(_)
                | Place::Folds
                | Place::Mail
        )
    })
}

/// A colour of its own over the coat's, and the way `back` to the coat's.
fn colour(
    ui: &mut egui::Ui,
    name: &str,
    back: &str,
    stored: &mut Option<[f32; 3]>,
    follows: [f32; 3],
) -> bool {
    let mut changed = false;
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            let mut shown = stored.unwrap_or(follows);
            if free_colour(ui, &mut shown) {
                *stored = Some(shown);
                changed = true;
            }
            if stored.is_some() && ui.button(back).clicked() {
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
    use symbios_avatar::animal::Traits;
    use symbios_avatar::animal::species;
    use symbios_avatar::{Archetype, Avatar, AvatarConfig, AvatarRecord, LockSet};

    use super::super::tests::{centre, headless_frame, labels, offered, press};
    use super::super::{ANIMAL_TRIANGLE_TARGET, extra_axes, identity, triangle_ceiling};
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
                changed |= coat(ui, params, &[]);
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
        for coat in coats::fitting(&species::CORGI) {
            assert!(panel.shows(coat.name), "no {}", coat.name);
        }
    }

    /// The families stand in rows by what they are, each family in the one that is its by
    /// what the engine says of it, and none in two or in none.
    #[test]
    fn every_family_stands_in_one_row_and_is_picked_there() {
        for family in Family::all() {
            let rows = GROUPS.iter().filter(|(_, holds)| holds(family)).count();
            assert_eq!(rows, 1, "{}", family.name());
        }
        let mut panel = Panel::of(AnimalParams::default());
        for (group, _) in GROUPS {
            assert!(panel.shows(group), "no row {group}");
        }
        for family in Family::all().into_iter().rev() {
            assert!(panel.click(family.name()), "{}", family.name());
            assert_eq!(panel.params.kind().family, family);
        }
    }

    /// On a bird each slider says what it does there, and what no bird has is
    /// not asked for.
    #[test]
    fn a_bird_is_offered_a_bird_s_sliders() {
        let bird = |name: &str| {
            Panel::of(AnimalParams::of(
                species::named(name).expect("a species of this name"),
            ))
        };
        let mut owl = bird("eagle owl");
        for label in ["beak", "crest", "feathers", "plumage", "legs and bare skin"] {
            assert!(owl.shows(label), "no {label}");
        }
        for label in [
            "muzzle",
            "ears",
            "fur",
            "coat",
            "nose and lips",
            "heads",
            "tails",
        ] {
            assert!(!owl.shows(label), "{label}");
        }
        // What an eagle has stands off its neck, and a goose has none of it.
        assert!(bird("golden eagle").shows("hackles"));
        for label in ["crest", "hackles"] {
            assert!(!bird("goose").shows(label), "{label} on a goose");
        }
        // It is offered the birds' coats and nobody else's, and one it wears all
        // the same is shown.
        assert!(owl.shows(coats::fitting(owl.params.kind())[0].name));
        assert!(!owl.shows(coats::MERLE.name));
        owl.params.coat = coats::MERLE.name.into();
        assert!(owl.shows(coats::MERLE.name));
    }

    #[test]
    fn a_bat_is_offered_what_a_beast_is() {
        let bat = species::named("fruit bat").expect("a bat");
        let mut panel = Panel::of(AnimalParams::of(bat));
        for label in ["muzzle", "ears", "fur", "coat", "heads", "tails"] {
            assert!(panel.shows(label), "no {label}");
        }
        assert!(!panel.shows("beak"));
    }

    /// What has scales is said to, or to have a skin, and what does nothing on it
    /// is not asked for.
    #[test]
    fn a_scaled_animal_is_offered_what_it_has() {
        for species in species::scaled() {
            let mut panel = Panel::of(AnimalParams::of(species));
            let smooth = species.family == Family::Salamanders;
            let (word, not) = if smooth {
                ("skin", "scales")
            } else {
                ("scales", "skin")
            };
            for label in [word, "muzzle", "tail", "heads", "tails", "lips and lids"] {
                assert!(panel.shows(label), "no {label} on a {}", species.name);
            }
            for label in [not, "coat", "ears", "fur", "nose and lips"] {
                assert!(!panel.shows(label), "{label} on a {}", species.name);
            }
        }
    }

    /// A bare skin is called one and has no fur to make longer, in a family with
    /// furred ones too; a hedgehog keeps its fur beside its quills.
    #[test]
    fn a_bare_mammal_is_offered_a_skin() {
        for (name, word) in [
            ("elephant", "skin"),
            ("mammoth", "coat"),
            ("rhinoceros", "skin"),
            ("hippopotamus", "skin"),
            ("pig", "skin"),
            ("wild boar", "coat"),
            ("hedgehog", "coat"),
            ("qilin", "coat"),
        ] {
            let own = AnimalParams::of(species::named(name).expect("a species"));
            let mut panel = Panel::of(own);
            for label in ["coat", "skin", "plumage", "scales"] {
                assert_eq!(panel.shows(label), label == word, "{label} on a {name}");
            }
            assert_eq!(panel.shows("fur"), word == "coat", "fur on a {name}");
            assert!(
                panel.shows("ears") && panel.shows("nose and lips"),
                "{name}"
            );
        }
    }

    /// Leather wings, a mane, a tuft and quills take their colours from the coat, so
    /// those are offered with them, also on a body whose coat has no place for
    /// them, and not where the piece has a colour of its own.
    #[test]
    fn a_colour_is_offered_where_only_a_piece_shows_it() {
        const PINK: Option<[f32; 3]> = Some([0.9, 0.1, 0.9]);
        let mut all: Vec<(&str, Vec<Extra>)> = Vec::new();
        for name in ["crocodile", "axolotl", "dragon", "hippopotamus", "llama"] {
            all.push((name, Vec::new()));
            for kind in extras::animal_kinds() {
                // The others have colours of their own; horns stand for them.
                if !["mane", "brush", "wings", "horns", "quills"].contains(&kind.name) {
                    continue;
                }
                for style in kind.styles {
                    let plain = Extra::new(kind.name, style.name);
                    let mut dyed = plain.clone();
                    dyed.colour = PINK;
                    all.extend([(name, vec![plain]), (name, vec![dyed])]);
                }
            }
        }
        each(&all, |(name, worn)| {
            let own = AnimalParams::of(species::named(name).expect("a species"));
            let plain = dressed(&own, worn);
            let mut offered = own.clone();
            for (_, stored, _) in colours(&mut offered, worn) {
                *stored = PINK;
            }
            for (ink, stored) in &COLOURS[1..4] {
                let mut dyed = own.clone();
                *stored(&mut dyed) = PINK;
                let share = repainted(&plain, &dressed(&dyed, worn));
                let shown = stored(&mut offered).is_some();
                assert_eq!(
                    shown,
                    share >= 0.01,
                    "{ink} on a {name} with {worn:?}: {share}"
                );
            }
        });
    }

    /// The sliders of a record, by what the record calls them.
    type Trait = fn(&mut Traits) -> &mut f32;
    const SLIDERS: [(&str, Trait); 12] = [
        ("young", |traits| &mut traits.young),
        ("size", |traits| &mut traits.size),
        ("heft", |traits| &mut traits.heft),
        ("long", |traits| &mut traits.long),
        ("legs", |traits| &mut traits.legs),
        ("neck", |traits| &mut traits.neck),
        ("head", |traits| &mut traits.head),
        ("muzzle", |traits| &mut traits.muzzle),
        ("eyes", |traits| &mut traits.eyes),
        ("ears", |traits| &mut traits.ears),
        ("tail", |traits| &mut traits.tail),
        ("fur", |traits| &mut traits.fur),
    ];
    type Colour = fn(&mut AnimalParams) -> &mut Option<[f32; 3]>;
    const COLOURS: [(&str, Colour); 5] = [
        ("ground", |own| &mut own.colours.ground),
        ("dark", |own| &mut own.colours.dark),
        ("light", |own| &mut own.colours.light),
        ("warm", |own| &mut own.colours.warm),
        ("leather", |own| &mut own.colours.leather),
    ];

    fn built(params: &AnimalParams) -> Avatar {
        dressed(params, &[])
    }

    fn dressed(params: &AnimalParams, worn: &[Extra]) -> Avatar {
        let mut record = AvatarRecord::new("Built", Archetype::Animal(params.clone()));
        record.extras = worn.to_vec();
        let small = AvatarConfig {
            atlas: 64,
            ..Default::default()
        };
        Avatar::build_with(&record, &small).expect("an animal builds")
    }

    /// Whether two bodies are drawn in the same shape, their standing fur
    /// included. Hair too short for a layer of it is a pig's, and nobody sees it.
    fn same_shape(a: &Avatar, b: &Avatar) -> bool {
        let (ours, theirs) = (a.drawn(0.0), b.drawn(0.0));
        let fur = |own: &Avatar| {
            let skin = &own.meshes[0].mesh;
            let pelt = own.pelt.as_ref()?;
            let bare = crate::fur::Fur::of(skin, pelt).is_bare();
            (!bare).then(|| pelt.long.clone())
        };
        ours.len() == theirs.len()
            && ours
                .iter()
                .zip(&theirs)
                .all(|(a, b)| a.mesh.positions == b.mesh.positions)
            && fur(a) == fur(b)
    }

    /// How much of the sheet is painted otherwise, all of it if a mesh that
    /// carries its colour on its corners has another.
    fn repainted(a: &Avatar, b: &Avatar) -> f64 {
        let on_corners = a
            .drawn(0.0)
            .iter()
            .zip(&b.drawn(0.0))
            .any(|(a, b)| a.mesh.colours != b.mesh.colours);
        if on_corners {
            return 1.0;
        }
        // The sheet's largest size; the smaller ones lie behind it.
        let whole = a.skin.width * a.skin.height;
        let texels = |own: &Avatar| own.skin.albedo.as_chunks::<4>().0.to_vec();
        let other = (0..whole)
            .zip(texels(a).iter().zip(&texels(b)))
            .filter(|(_, (a, b))| a != b)
            .count();
        f64::from(u32::try_from(other).expect("few")) / f64::from(whole)
    }

    /// Runs `check` for every one of `all` on a few threads: a body takes a tenth
    /// of a second to build and there are hundreds here.
    fn each<T: Sync>(all: &[T], check: impl Fn(&T) + Sync) {
        std::thread::scope(|scope| {
            for part in all.chunks(all.len().div_ceil(8)) {
                scope.spawn(|| part.iter().for_each(&check));
            }
        });
    }

    /// A slider, a count or a colour the panel leaves out does nothing on that
    /// species, on every species there is. A colour may touch the rim of an eye.
    #[test]
    fn what_is_not_offered_does_nothing() {
        const PINK: Option<[f32; 3]> = Some([0.9, 0.1, 0.9]);
        each(&species::ALL, |species| {
            let own = AnimalParams::of(species);
            let plain = built(&own);
            let mut offered = own.clone();
            for (_, slider) in sliders(&mut offered) {
                *slider = 1.0;
            }
            for (_, stored, _) in colours(&mut offered, &[]) {
                *stored = PINK;
            }
            for (name, slider) in &SLIDERS[1..] {
                if *slider(&mut offered.traits) != 0.0 {
                    continue;
                }
                for end in [-1.0, 1.0] {
                    let mut moved = own.clone();
                    *slider(&mut moved.traits) = end;
                    assert!(
                        same_shape(&plain, &built(&moved)),
                        "{name} moves a {}",
                        species.name
                    );
                }
            }
            for (name, stored) in COLOURS {
                if stored(&mut offered).is_some() {
                    continue;
                }
                let mut dyed = own.clone();
                *stored(&mut dyed) = PINK;
                let share = repainted(&plain, &built(&dyed));
                assert!(share < 0.01, "{name} dyes {share} of a {}", species.name);
            }
            if species.family.is_bird() {
                let more = AnimalParams {
                    heads: HEADS,
                    tails: TAILS_MOST,
                    ..own
                };
                assert!(same_shape(&plain, &built(&more)), "{}", species.name);
            }
        });
    }

    /// And what is offered does something, on the first species of each family
    /// and on every bird with feathers standing off it.
    #[test]
    fn every_slider_offered_moves_the_animal() {
        let all: Vec<_> = species::ALL
            .iter()
            .filter(|species| {
                species.family.species().next().map(|first| first.name) == Some(species.name)
                    || crest(&AnimalParams::of(species)).is_some()
            })
            .collect();
        each(&all, |species| {
            let own = AnimalParams::of(species);
            let plain = built(&own);
            for at in 0..sliders(&mut own.clone()).len() {
                let mut moved = own.clone();
                let (name, slider) = sliders(&mut moved).swap_remove(at);
                *slider = 1.0;
                assert!(
                    !same_shape(&plain, &built(&moved)),
                    "{name} does nothing on a {}",
                    species.name
                );
            }
        });
    }

    /// Of the pieces an animal may put on, all that are offered are drawn, and a
    /// slider, a colour and the glow of one are shown where they do something and
    /// nowhere else.
    #[test]
    fn a_piece_is_offered_with_what_does_something() {
        let mut all = Vec::new();
        for name in ["wolf", "iguana"] {
            let on = species::named(name).expect("a species");
            for kind in extras::animal_kinds() {
                all.extend(kind.styles.iter().map(|style| (on, kind, style)));
            }
        }
        let shine = |own: &Avatar| own.finish.as_ref().map(|sheet| sheet.emissive.clone());
        let same = |a: &Avatar, b: &Avatar| {
            same_shape(a, b) && repainted(a, b) == 0.0 && shine(a) == shine(b)
        };
        each(&all, |&(on, kind, style)| {
            let own = AnimalParams::of(on);
            let what = format!("{}/{} on a {}", kind.name, style.name, on.name);
            let without = dressed(&own, &[Extra::new(kind.name, extras::NONE)]);
            let piece = Extra::new(kind.name, style.name);
            let worn = dressed(&own, std::slice::from_ref(&piece));
            assert_eq!(!same(&without, &worn), grows(on, kind), "{what}");
            if !grows(on, kind) {
                return;
            }
            let shows = |change: &dyn Fn(&mut Extra)| {
                let mut moved = piece.clone();
                change(&mut moved);
                !same(&worn, &dressed(&own, &[moved]))
            };
            for &(slider, name) in style.sliders {
                let moves = [extras::REACH.0, extras::REACH.1]
                    .iter()
                    .any(|&end| shows(&|piece| *piece.at_mut(slider) = end));
                let idle = is_idle(on, kind.name, style.name, slider);
                assert_eq!(moves, !idle, "{name} of {what}");
            }
            let pink = Some([0.9, 0.1, 0.9]);
            let dyed = !is_skin(kind.name, style.name);
            assert_eq!(
                shows(&|piece| piece.colour = pink),
                dyed,
                "colour of {what}"
            );
            assert_eq!(shows(&|piece| piece.tip = pink), dyed, "tip of {what}");
            let other = if style.glow > 0.0 { 0.0 } else { 1.0 };
            let glows = shows(&|piece| piece.glow = Some(other));
            assert_eq!(glows, can_glow(on, kind.name, style.name), "glow of {what}");
        });
    }

    /// A wolf's whiskers stay on the record of the gecko it became, and it is said
    /// that they do not grow there.
    #[test]
    fn a_piece_that_does_not_grow_there_is_kept_and_said() {
        let mut panel = Extras::of(AnimalParams::of(species::named("gecko").expect("a gecko")));
        assert!(!panel.labels().iter().any(|label| label == "+ Whiskers"));
        panel.record.extras = vec![Extra::new("whiskers", "fan")];
        let shown = panel.labels();
        let said = |label: &String| label.contains("does not grow on this animal");
        assert!(shown.iter().any(said), "{shown:?}");
        panel.click("take off");
        assert!(panel.record.extras.is_empty());
    }

    /// The button that lays marks anew is there where it does something, for
    /// every coat on an animal it is drawn for.
    #[test]
    fn a_coat_is_laid_anew_where_it_has_marks() {
        let all: Vec<_> = coats::ALL.iter().collect();
        each(&all, |coat| {
            let wearer = species::ALL.iter().find(|species| {
                let fits = coats::fitting(species);
                fits.iter().any(|other| other.name == coat.name)
            });
            let mut own = AnimalParams::of(wearer.expect("somebody it fits"));
            own.coat = coat.name.into();
            let plain = built(&own);
            own.marks = 777;
            let share = repainted(&plain, &built(&own));
            assert_eq!(is_marked(coat), share > 0.0, "{}: {share}", coat.name);
        });
    }

    /// Nothing is put on what flies, which is said, and what a record brings can
    /// be taken off.
    #[test]
    fn what_flies_is_offered_no_extras() {
        for name in ["raven", "fruit bat", "sugar glider"] {
            let own = AnimalParams::of(species::named(name).expect("a species"));
            let mut panel = Extras::of(own);
            let shown: Vec<String> = panel.labels();
            assert!(shown.iter().any(|label| label == "extras"), "{name}");
            assert!(
                shown
                    .iter()
                    .any(|label| label.contains("animal that flies")),
                "{name}: {shown:?}"
            );
            assert!(!shown.iter().any(|label| label.starts_with("+ ")), "{name}");
            assert!(!shown.iter().any(|label| label.starts_with("take off")));
            panel.record.extras = vec![Extra::new("horns", "ram")];
            panel.click("take off the 1 it carries");
            assert!(panel.record.extras.is_empty(), "{name}");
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
            species: "snark".into(),
            ..AnimalParams::default()
        };
        let mut panel = Panel::of(own);
        let (shown, changed) = panel.frame(Vec::new());
        assert!(!changed);
        assert!(shown.iter().any(|(text, _)| text.contains("snark")));
        assert_eq!(panel.params.species, "snark");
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

    /// Frames of an animal's extras with the section open.
    struct Extras {
        ctx: egui::Context,
        record: AvatarRecord,
    }

    impl Extras {
        fn of(own: AnimalParams) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
            let record = AvatarRecord::new("Worn", Archetype::Animal(own));
            Self { ctx, record }
        }

        /// One frame: what stands on it and where, and whether it says it changed
        /// anything.
        fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<(String, egui::Rect)>, bool) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 3000.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let (mut changed, record) = (false, &mut self.record);
            let output = headless_frame(&self.ctx, input, |ui| {
                changed |= extra_axes(ui, record);
            });
            let nodes = output.platform_output.accesskit_update.expect("on").nodes;
            let shown = nodes.iter().filter_map(|(_, node)| {
                let at = node.bounds()?;
                let text = node.label().or(node.value())?;
                let rect = egui::Rect::from_min_max(centre(at.x0, at.y0), centre(at.x1, at.y1));
                Some((text.to_owned(), rect))
            });
            (shown.collect(), changed)
        }

        fn labels(&mut self) -> Vec<String> {
            self.frame(Vec::new());
            let (shown, _) = self.frame(Vec::new());
            shown.into_iter().map(|(text, _)| text).collect()
        }

        /// Clicks the topmost thing of this name, which has to change the record.
        fn click(&mut self, label: &str) {
            self.frame(Vec::new());
            let (shown, _) = self.frame(Vec::new());
            let at = shown
                .iter()
                .filter(|(text, _)| text == label)
                .map(|(_, rect)| rect.center())
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .unwrap_or_else(|| panic!("no {label}: {shown:?}"));
            self.frame(vec![egui::Event::PointerMoved(at), press(at, true)]);
            assert!(self.frame(vec![press(at, false)]).1, "{label}");
        }
    }

    /// What a species is born with can be changed, taken away and given back;
    /// a record says nothing of it until then.
    #[test]
    fn what_it_is_born_with_is_changed_taken_away_and_given_back() {
        let mut panel = Extras::of(AnimalParams::of(&species::UNICORN));
        // The horn stands first of what a unicorn is born with.
        let horn = &species::UNICORN.born[0];
        panel.click("take away");
        assert_eq!(panel.record.extras, [Extra::new(horn.kind, extras::NONE)]);
        panel.click("give back");
        assert!(panel.record.extras.is_empty());
        panel.click("change");
        assert_eq!(panel.record.extras, [horn.extra()]);
        panel.click("take off");
        assert_eq!(panel.record.extras, [Extra::new(horn.kind, extras::NONE)]);
        panel.click("give back");
        panel.click("change");
        panel.click("as it was born");
        assert!(panel.record.extras.is_empty());
    }

    /// A body drawn for a species stays under the ceiling the readout names, on
    /// legs and in the air.
    #[test]
    fn a_rolled_animal_stays_under_its_ceiling() {
        let starts = [
            &species::GREY_WOLF,
            species::birds().next().expect("a bird"),
            species::scaled().next().expect("a lizard"),
            species::named("eastern dragon").expect("the longest dragon"),
        ];
        for (seed, start) in (0..12).flat_map(|seed| starts.map(|start| (seed, start))) {
            let own = Archetype::Animal(AnimalParams::of(start));
            let mut record = AvatarRecord::new("Rover", own);
            record.locks = LockSet::NONE;
            record.reroll(seed);
            let config = AvatarConfig {
                atlas: 64,
                ..Default::default()
            };
            let avatar = Avatar::build_with(&record, &config).expect("builds");
            assert!(avatar.budget.tris <= triangle_ceiling(&record.archetype));
        }
    }

    /// Every species as it is stands under its ceiling, and a bird under the one
    /// for a single head whatever its record counts.
    #[test]
    fn every_species_stands_under_its_ceiling() {
        each(&species::ALL, |species| {
            let own = AnimalParams::of(species);
            let tris = built(&own).budget.tris;
            let ceiling = triangle_ceiling(&Archetype::Animal(own));
            assert!(tris <= ceiling, "{}: {tris} of {ceiling}", species.name);
        });
        let raven = AnimalParams {
            heads: 3,
            ..AnimalParams::of(species::named("raven").expect("a raven"))
        };
        assert_eq!(
            triangle_ceiling(&Archetype::Animal(raven)),
            ANIMAL_TRIANGLE_TARGET
        );
    }
}
