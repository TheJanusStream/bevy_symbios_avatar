//! A panel for every axis a record can hold, and nothing else.
//!
//! The viewer's own doc argues against a panel — "a body, a light, and a camera
//! you can walk round it with. Nothing else, on purpose" — and that argument is
//! right. This does not break it, and the two rules that keep it from breaking
//! it are the whole design:
//!
//! **The record, and only the record.** Every control here writes a field of an
//! [`AvatarRecord`]. There is no slider for a weight, a lock of a haircut or a
//! relief coefficient, because none of those is in a record: a body tuned
//! against them cannot be saved, shared, or rebuilt by anyone else, and an
//! afternoon spent perfecting one would produce nothing anybody could hold. If
//! an engine constant deserves an axis, the answer is to give it one in the
//! engine.
//!
//! **A judgement image is never a screenshot of a UI.** The panel hides on a
//! key, and it never draws at all under the viewer's `--shot`. What is
//! photographed is a body, a light and a camera, and nothing else.
//!
//! ## What it costs, measured rather than assumed
//!
//! A rebuild is not free and cannot be hidden. The best of nine builds each, in
//! release on one core of a desktop, of the default person and of the dearest of
//! three rolled ones:
//!
//! ```text
//!                 default   seed 23
//!   atlas 1024     212 ms    337 ms
//!   atlas  512      96 ms    132 ms
//!   atlas  256      64 ms     78 ms
//!   atlas   32      50 ms     53 ms
//! ```
//!
//! So an axis cannot drive a rebuild per frame, and skipping the atlas is not
//! enough on its own: the body, its hair and its clothes are some 50 ms of it.
//!
//! What follows is [`DRAFT_ATLAS`]: while an axis is moving, rebuild at 256 as
//! often as frames allow, which is about fourteen a second; once nothing has
//! changed for [`SETTLE`], rebuild once at the full atlas so the complexion is
//! the one that ships. The atlas is not held across the draft, because it
//! cannot be — the charts are derived from the body that changed.
//!
//! ## Emitting the record
//!
//! The button that makes the panel worth more than a set of sliders. "The chin
//! looks wrong on the one I was fiddling with" becomes a record anybody can
//! rebuild. Values are quantised by [`AvatarRecord::sanitize`] on every edit —
//! not by arithmetic repeated here — because the wire format is scaled integers
//! in thousandths and has no floats at all, so a slider reading 0.4567 would be
//! showing a number no record can hold.
//!
//! ## Hosting the sections in another app
//!
//! The panel is composed from public per-section functions, and those — not
//! the panel — are the reuse surface. A host with its own window, theme, undo
//! and rebuild pipeline calls the sections against its own record and owes
//! this module nothing else: no [`RecordEditor`] resource, no
//! [`RecordEditorPlugin`], no [`EditedAvatar`] entity. Every section takes
//! `&mut egui::Ui` and writes one [`AvatarRecord`] (or its archetype), and
//! returns whether it changed something that changes the *body* — the host's
//! cue to sanitise and rebuild on whatever schedule it owns. That split is the
//! contract: **the sections write the record and say so; what a change costs
//! is the host's business.** This keeps one source of truth for axis widgets
//! across every host, which is the standing rule that each engine schema
//! change carries an editor slice — there is exactly one place a new axis has
//! to learn to draw itself.
//!
//! ```no_run
//! use bevy_egui::egui;
//! use bevy_symbios_avatar::editor;
//! use symbios_avatar::AvatarRecord;
//!
//! /// A host's own panel: same sections, its own chrome and rebuild.
//! fn body_sections(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
//!     let mut changed = editor::composite_axes(ui, record);
//!     changed |= editor::body_axes(ui, record);
//!     changed |= editor::skin_axes(ui, record);
//!     changed |= editor::coat_axes(ui, record);
//!     changed |= editor::eye_axes(ui, record);
//!     changed |= editor::face_axes(ui, record);
//!     changed |= editor::hair_axes(ui, record);
//!     changed |= editor::outfit_axes(ui, record);
//!     changed |= editor::extra_axes(ui, record);
//!     if changed {
//!         // Snaps every axis to the thousandth the wire format stores; the
//!         // host decides when a rebuild of 60 to 340 ms is paid for.
//!         record.sanitize();
//!     }
//!     changed
//! }
//! ```

use std::time::Duration;

use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use symbios_avatar::animal::species::{Born, Species};
use symbios_avatar::dress::{self, GarmentParams, GarmentTexture, SurfaceConfig};
use symbios_avatar::extras::{self, Extra};
use symbios_avatar::{
    AnimalParams, Archetype, Avatar, AvatarConfig, AvatarRecord, Category, GENERATOR_VERSION,
    HumanoidParams, Limb, Rig, Zone,
};

use crate::spawn::{AvatarBody, spawn_avatar};

mod animal;
mod choice;

use choice::{Group, Ramp, choice, presets};

/// Atlas side used while an axis is moving.
///
/// 64 ms a rebuild against 212 at the full size. Below this the saving is 14 ms
/// and the complexion stops being a complexion, so this is where the ladder
/// bottoms out usefully.
pub const DRAFT_ATLAS: u32 = 256;

/// How long an axis must be still before the body is rebuilt at full size.
pub const SETTLE: Duration = Duration::from_millis(250);

/// The avatar the panel edits.
///
/// Rebuilding despawns the entity and asks for a new one, exactly as a re-roll
/// does, because every mesh, chart and weight belongs to the body that changed.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct EditedAvatar;

/// Where the panel's JSON box stands relative to the record.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Json {
    /// Showing the record, and following it as it changes.
    #[default]
    Following,
    /// Somebody has typed in it, so it is theirs until they load or discard it.
    Edited,
}

/// The aperture measurement, which takes about two seconds and blocks.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum Measuring {
    /// Nothing asked for.
    #[default]
    Idle,
    /// Asked for, and waiting a frame so the panel can say so before it blocks.
    Asked,
    /// The last reading, as lines to show.
    Done(Vec<String>),
}

/// The record being edited, and everything the panel needs to edit it.
#[derive(Resource)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "three of them are independent facts about one pipeline — an edit \
              outstanding, a build on the pool, a draft standing in — and all \
              four combinations of the first two occur; an enum would have to \
              pretend they exclude each other, and `open` is unrelated chrome"
)]
pub struct RecordEditor {
    /// The record. Every control writes here and nowhere else.
    pub record: AvatarRecord,
    /// Whether the panel draws at all.
    pub open: bool,
    /// Set when a control changed the record and the body has not caught up.
    dirty: bool,
    /// Whether the body on screen was built at [`DRAFT_ATLAS`].
    draft: bool,
    /// Whether a build is on the pool right now.
    ///
    /// Mirrors the system's own in-flight job, which lives in a `Local` and so
    /// cannot be seen from outside. Held here because [`Self::settled`] would
    /// otherwise lie for the whole length of a build: between the frame an edit
    /// spawns one and the frame it lands, `dirty` is already false and `draft`
    /// still describes the *previous* body.
    building: bool,
    /// How long since the last edit, for [`SETTLE`].
    still: Duration,
    /// How long the last build took, and at what atlas.
    last_build: Option<(Duration, u32)>,
    /// How long the panel itself took last frame.
    ///
    /// The viewer presents on vsync, so a frame delta cannot show what a panel
    /// costs — it would read 16.7 ms whether the panel cost 0.2 ms or 10. This
    /// times only the panel.
    last_panel: Duration,
    /// The JSON box's contents.
    json: String,
    /// Whether that box is following the record or has been typed in.
    json_state: Json,
    /// The share-code box's contents.
    ///
    /// Held rather than derived, because this box is two things at once: what
    /// this record's look renders to, and somewhere to paste one from a friend.
    /// A field that recomputed itself every frame could not be typed into.
    code: String,
    /// Whether that box is showing this record's code or one somebody pasted.
    code_state: Json,
    /// What the last load or copy did.
    status: String,
    /// The aperture reading.
    measuring: Measuring,
}

impl RecordEditor {
    /// An editor holding `record`, with the panel open.
    #[must_use]
    pub fn new(record: AvatarRecord) -> Self {
        let json = to_json(&record);
        let code = record.share_code();
        Self {
            record,
            open: true,
            // The first body is this system's too, so it is timed like every
            // other and the panel and the body cannot start out of step.
            dirty: true,
            draft: false,
            building: false,
            still: Duration::ZERO,
            last_build: None,
            last_panel: Duration::ZERO,
            json,
            json_state: Json::Following,
            code,
            code_state: Json::Following,
            status: String::new(),
            measuring: Measuring::Idle,
        }
    }

    /// Marks the record as changed, so the body is rebuilt.
    ///
    /// Sanitises first, which is what snaps every axis to the thousandth the
    /// wire format stores. Calling it is how a caller outside the panel — a key
    /// binding, a test — edits the record without knowing any of that.
    pub fn touched(&mut self) {
        self.record.sanitize();
        self.dirty = true;
        self.still = Duration::ZERO;
        self.restate();
    }

    /// Refreshes the emitted JSON for a change that is not a change of body.
    ///
    /// A name, a seed and a lock are all in the record and none of them alters
    /// a vertex. Rebuilding for them would spend 68 ms per keystroke typing a
    /// name, and not refreshing the JSON would emit a record that is not the
    /// one on screen.
    pub fn restate(&mut self) {
        if self.json_state == Json::Following {
            self.json = to_json(&self.record);
        }
        // The share code follows the record on exactly the same terms, and for
        // the same reason: a code shown beside a body that is no longer the one
        // it names is worse than no code at all, because somebody will read it
        // out. Both boxes stop following the moment they are typed in.
        if self.code_state == Json::Following {
            self.code = self.record.share_code();
        }
    }

    /// Draws new values for every unlocked category and rebuilds.
    pub fn reroll(&mut self, seed: i64) {
        self.record.reroll(seed);
        self.touched();
    }

    /// How long the last build took, and the atlas it was built at.
    #[must_use]
    pub fn last_build(&self) -> Option<(Duration, u32)> {
        self.last_build
    }

    /// Whether the body on screen is the finished one this record describes.
    ///
    /// **What a host must wait for before photographing anything.** A body
    /// arrives in stages — nothing at all, then a [`DRAFT_ATLAS`]
    /// stand-in, then the full build — and every stage before the last is a
    /// body somebody would draw the wrong conclusion from: the draft's
    /// complexion is not the complexion that ships, and an empty frame looks
    /// exactly like a record that failed to build. A capture fired on a frame
    /// count alone will photograph a scene with no hair, eyes or cloth in it.
    ///
    /// False while an edit is outstanding, while a build is on the pool, while
    /// a draft stands in, and before the first body has ever landed. Note that
    /// a record describing no body never settles — there is no body to settle
    /// on — so a caller that blocks on this needs a way out of the wait.
    #[must_use]
    pub fn settled(&self) -> bool {
        !self.dirty && !self.building && !self.draft && self.last_build.is_some()
    }

    /// How long the panel itself took to draw last frame.
    #[must_use]
    pub fn last_panel(&self) -> Duration {
        self.last_panel
    }
}

impl Default for RecordEditor {
    fn default() -> Self {
        Self::new(AvatarRecord::new("Viewed", Archetype::default()))
    }
}

/// The panel, and the rebuild it drives.
///
/// Insert a [`RecordEditor`] to choose the record it starts from; the default
/// is an unrolled humanoid. Spawn nothing: this plugin asks for the first body
/// itself, so the record the panel shows and the body on screen are the same
/// thing from the first frame.
#[derive(Debug, Default, Clone, Copy)]
pub struct RecordEditorPlugin;

impl Plugin for RecordEditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RecordEditor>()
            // A rebuild destroys a body and makes another, which is exactly
            // what [`crate::AvatarSystems::Build`] is for: nothing downstream
            // should ever hold the entity this despawned.
            .add_systems(
                Update,
                rebuild_edited_avatar.in_set(crate::AvatarSystems::Build),
            )
            .add_systems(EguiPrimaryContextPass, record_editor_panel);
    }
}

/// A build in flight on the compute pool.
///
/// At most one exists at a time: a second build of a record that is still
/// moving would only be stale sooner. Edits made while it runs mark the editor
/// dirty again, and the *next* spawn takes the record as it is then — the
/// latest description always wins.
pub struct BuildJob {
    task: bevy::tasks::Task<Option<(Avatar, Duration)>>,
    atlas: u32,
    full: bool,
}

/// Rebuilds the edited body when the record has changed.
///
/// Two rebuilds, not one. A draft goes up as fast as builds complete so an
/// axis can be watched across its range; the full one lands once the axis has
/// been still for [`SETTLE`], because the complexion at [`DRAFT_ATLAS`] is not
/// the complexion that ships and a judgement made on it would be a judgement
/// about a texture nobody will see.
///
/// **The build itself runs on the compute pool, and the frame never waits for
/// it.** The panel writes the record, and the expensive consequence lands when
/// it lands: on the main thread a draft would be 68 ms of stall per edit and the
/// settle build 277 ms. The system spawns the build, polls, and swaps the body
/// in on the frame the task finishes. Timing is measured *inside* the task so
/// the readout reports the build, not the queue.
///
/// It builds and draws the body itself rather than asking [`SpawnAvatar`] for
/// one, so the timing instrument stays honest for the same reason it always
/// did.
///
/// [`SpawnAvatar`]: crate::spawn::SpawnAvatar
#[expect(
    clippy::too_many_arguments,
    reason = "four asset stores and a body; the same argument as spawn_avatar"
)]
pub fn rebuild_edited_avatar(
    mut commands: Commands,
    mut editor: ResMut<RecordEditor>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    edited: Query<Entity, With<EditedAvatar>>,
    mut building: Local<Option<BuildJob>>,
) {
    use bevy::tasks::{AsyncComputeTaskPool, block_on, futures_lite::future};

    // Land a finished build first, so the swap happens the frame it is ready.
    let finished = building.as_mut().and_then(|job| {
        block_on(future::poll_once(&mut job.task)).map(|built| (built, job.atlas, job.full))
    });
    if let Some((built, atlas, full)) = finished {
        *building = None;
        editor.building = false;
        if let Some((avatar, took)) = built {
            for entity in &edited {
                // Despawned and rebuilt rather than patched, exactly as a
                // re-roll is: every mesh, chart and weight belongs to the
                // body that changed.
                commands.entity(entity).despawn();
            }
            let root = commands.spawn((EditedAvatar, Transform::default())).id();
            spawn_avatar(
                &mut commands,
                root,
                avatar,
                0.0,
                &mut meshes,
                &mut materials,
                &mut images,
                &mut bindposes,
            );
            editor.draft = !full;
            editor.last_build = Some((took, atlas));
        } else {
            // A record that describes no body is a record, not a crash — and
            // a panel is exactly where one gets made, by driving two limbs
            // into each other. Say so, keep the body that is up, and owe
            // nothing until the record changes again — a draft flag left
            // standing here would respawn the same doomed build every settle.
            editor.draft = false;
            editor.status =
                String::from("that record describes no body; showing the last one that did");
        }
    }

    // The settle clock runs whenever nothing is dirty, in-flight build or not:
    // stillness is a fact about the user's hands, not about the pool.
    if !editor.dirty {
        editor.still += time.delta();
    }
    if building.is_some() {
        return;
    }
    let full = if editor.dirty {
        false
    } else if editor.draft && editor.still >= SETTLE {
        // A draft is a stand-in, so the full build is owed even though nothing
        // has been touched since it went up.
        true
    } else {
        return;
    };

    let config = AvatarConfig {
        atlas: if full {
            AvatarConfig::default().atlas
        } else {
            DRAFT_ATLAS
        },
        // The far hair tier as well (#48), so the body on screen is the one a
        // peer sees from across a room when the camera is pulled back past
        // `HairLod::switch`.
        far_hair: true,
        ..AvatarConfig::default()
    };
    let atlas = config.atlas;
    let record = editor.record.clone();
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let at = Instant::now();
        Avatar::build_with(&record, &config).map(|avatar| (avatar, at.elapsed()))
    });
    *building = Some(BuildJob { task, atlas, full });
    editor.building = true;
    editor.dirty = false;
    editor.still = Duration::ZERO;
}

/// Draws the panel.
///
/// Times itself, because nothing else can: the viewer presents on vsync and a
/// frame delta would read the same whatever this costs.
pub fn record_editor_panel(
    mut contexts: EguiContexts,
    mut editor: ResMut<RecordEditor>,
    bodies: Query<&AvatarBody>,
) {
    if !editor.open {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let at = Instant::now();

    // Asked for last frame, drawn once with "measuring" on screen, and now paid
    // for. Two seconds is too long to spend without having said so first.
    if editor.measuring == Measuring::Asked {
        editor.measuring = Measuring::Done(measure_aperture(bodies.iter().next()));
    }

    // Two kinds of change, because they cost three orders of magnitude apart.
    // A body change is 68 ms; a name, a seed or a lock changes the record and
    // not one vertex, and rebuilding for it would spend 68 ms per keystroke.
    let mut rebuild = false;
    let mut restate = false;
    // egui 0.35 unified SidePanel/TopBottomPanel into `Panel`, and panels now
    // show into a `Ui` rather than a `Context`. A top-level panel gets its Ui
    // from a screen-sized background layer, per bevy_egui 0.41's side_panel
    // example. `default_size` is the OUTER width (frame margin included) where
    // `default_width` was inner — 320 is kept; the few pixels of drift are
    // invisible in a resizable panel.
    let mut viewport_ui = egui::Ui::new(
        ctx.clone(),
        "record_viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::Panel::left("record")
        .default_size(320.0)
        .show(&mut viewport_ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let (built, noted) = identity(ui, &mut editor.record);
                rebuild |= built;
                restate |= noted;
                ui.separator();
                // The high tier first and open, the low tier below and shut.
                // That order is the parameterisation's, not a layout
                // preference: a composite says something about the person and
                // fans out to a dozen quantities, and the axes under it are
                // corrections to what it derived. Showing them the other way
                // round invites somebody to hand-build from the offsets a body
                // one slider up would have given them.
                rebuild |= composite_axes(ui, &mut editor.record);
                ui.separator();
                rebuild |= body_axes(ui, &mut editor.record);
                rebuild |= skin_axes(ui, &mut editor.record);
                rebuild |= coat_axes(ui, &mut editor.record);
                rebuild |= eye_axes(ui, &mut editor.record);
                rebuild |= face_axes(ui, &mut editor.record);
                rebuild |= hair_axes(ui, &mut editor.record);
                rebuild |= outfit_axes(ui, &mut editor.record);
                rebuild |= extra_axes(ui, &mut editor.record);
                ui.separator();
                derived(ui, &editor.record);
                ui.separator();
                share(ui, &mut editor);
                wire(ui, &mut editor);
                ui.separator();
                readout(ui, &mut editor, &bodies);
            });
        });

    if rebuild {
        editor.touched();
    } else if restate {
        editor.record.sanitize();
        editor.restate();
    }
    editor.last_panel = at.elapsed();
}

/// A whole `i64` seed in a text field as wide as any `i64` (overlands
/// #1569). What is typed is written when the field lets go of the keyboard -
/// Enter, Tab or a click elsewhere - if it reads as an `i64` other than
/// `value`; a text that does not read is shown in the error colour while it
/// is typed and written nowhere. Whether it wrote `value`.
///
/// Not a drag number: egui's `DragValue` carries its value as an `f64`, so a
/// seed past 2^53 showed rounded, could not be dragged one step, and a click
/// in and out wrote it back rounded while reporting no change - so a host
/// marked nothing dirty and recorded no undo. A seed rolled from a hash spans
/// the whole range, so nearly every body met it. The text is the value's
/// whenever the field is not being typed into: a draft left unapplied is
/// dropped, not shown again later as if it were the value, and a value
/// changed underneath it (an undo, a re-roll) replaces it.
///
/// A draft is applied when focus leaves the field - Enter, Tab, a click
/// anywhere else - and dropped on Escape. A click on a widget drawn ABOVE
/// the field (the name box) moves focus before the field is drawn, so the
/// field cannot see itself lose it with the draft still in its text; it
/// remembers the pass it last held focus in and applies the draft then.
fn seed_field(ui: &mut egui::Ui, value: &mut i64) -> bool {
    /// The field's text while it is typed into, the value it was last read
    /// from, and the pass it last ended holding focus, if it did.
    #[derive(Clone)]
    struct SeedText {
        text: String,
        synced_to: i64,
        focused_in_pass: Option<u64>,
    }
    /// Write the draft, if it parses and differs; true when it did.
    fn apply(state: &mut SeedText, value: &mut i64) -> bool {
        match state.text.trim().parse::<i64>() {
            Ok(typed) if typed != *value => {
                *value = typed;
                state.synced_to = typed;
                true
            }
            _ => false,
        }
    }
    let id = ui.id().with("identity_seed");
    let edit_id = id.with("edit");
    let pass = ui.ctx().cumulative_pass_nr();
    let mut state = ui
        .data_mut(|d| d.get_temp::<SeedText>(id))
        .unwrap_or(SeedText {
            text: value.to_string(),
            synced_to: *value,
            focused_in_pass: None,
        });
    let focused = ui.memory(|m| m.has_focus(edit_id));
    // Focus left between the last pass and this one, before the field was
    // drawn - to a widget above it, or by Escape. Only the last pass counts:
    // a field hidden mid-draft and shown again later drops the draft.
    let left = !focused && state.focused_in_pass.is_some_and(|p| p + 1 == pass);
    let mut wrote =
        left && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && apply(&mut state, value);
    if state.synced_to != *value || !focused {
        state.text = value.to_string();
        state.synced_to = *value;
    }
    let refused = state
        .text
        .trim()
        .parse::<i64>()
        .is_err()
        .then(|| ui.visuals().error_fg_color);
    let width = seed_field_width(ui);
    let response = ui
        .add(
            egui::TextEdit::singleline(&mut state.text)
                .id(edit_id)
                .desired_width(width)
                .text_color_opt(refused),
        )
        .on_hover_text("A whole number. Type one and press Enter to apply it.");
    if response.lost_focus() {
        wrote |= apply(&mut state, value);
    }
    state.focused_in_pass = response.has_focus().then_some(pass);
    ui.data_mut(|d| d.insert_temp(id, state));
    wrote
}

/// Wide enough for the longest `i64`, `i64::MIN`, in the field's own font:
/// its text, a `TextEdit`'s margin either side (its default,
/// `Margin::symmetric(4, 2)`), and room past the end for the cursor.
fn seed_field_width(ui: &egui::Ui) -> f32 {
    const MARGIN: f32 = 4.0;
    const CURSOR: f32 = 2.0;
    let font = egui::FontSelection::default().resolve(ui.style());
    let text = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(i64::MIN.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    });
    text + 2.0 * MARGIN + CURSOR
}

/// Name, seed, archetype and the locks a re-roll honours.
///
/// Returns whether the body changed, and whether the record changed without
/// the body changing — two answers because they cost three orders of
/// magnitude apart, and a host that rebuilt for a keystroke in the name box
/// would pay a draft build per letter.
pub fn identity(ui: &mut egui::Ui, record: &mut AvatarRecord) -> (bool, bool) {
    let mut changed = false;
    let mut noted = false;
    ui.horizontal(|ui| {
        ui.label("name");
        noted |= ui
            .add(egui::TextEdit::singleline(&mut record.name).desired_width(200.0))
            .changed();
    });

    ui.horizontal(|ui| {
        ui.label("body");
        let humanoid = matches!(record.archetype, Archetype::Humanoid(_));
        if ui.selectable_label(humanoid, "humanoid").clicked() && !humanoid {
            record.archetype = Archetype::Humanoid(HumanoidParams::default());
            changed = true;
        }
        // Whatever walks on four legs, flies or glides (symbios-avatar milestone
        // #30): a species, picked further down with what it is made of.
        let animal = matches!(record.archetype, Archetype::Animal(_));
        if ui.selectable_label(animal, "animal").clicked() && !animal {
            record.archetype = Archetype::Animal(AnimalParams::default());
            changed = true;
        }
    });
    // Said where the body is chosen, because the sections it hides are
    // further down and their absence is otherwise a puzzle (#365) - naming
    // only the ones this body lacks.
    let anatomy = record.archetype.anatomy();
    let absent: Vec<&str> = [
        (!anatomy.human_head()).then_some("face"),
        (!anatomy.human_head()).then_some("hair"),
        (!anatomy.human_trunk()).then_some("outfit"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if let Some((last, rest)) = absent.split_last() {
        let named = if rest.is_empty() {
            (*last).to_string()
        } else {
            format!("{} or {last}", rest.join(", "))
        };
        // What an animal wears instead is set further down and not under any
        // of those names: said here, or the note reads as if it had nothing.
        let worn = match &record.archetype {
            Archetype::Animal(params) => {
                format!(" {}", animal::elsewhere(params.kind().covering()))
            }
            _ => String::new(),
        };
        ui.small(format!(
            "This body has no {named} yet: those are a person's.{worn}"
        ));
    }

    ui.horizontal(|ui| {
        ui.label("seed");
        // Typing a seed records which draw a body came from; it does not
        // re-draw one. That is the button beside it.
        noted |= seed_field(ui, &mut record.seed);
        // **A hunt, not a shuffle** (#122). Deliberately the neighbouring seed
        // rather than one off the clock: this is an instrument, and a seed you
        // cannot go back to is a body you cannot show anybody — the viewer's
        // first re-roll button drew off the clock precisely because it had
        // nowhere to put the number, and every body it made was unreachable the
        // moment it left the screen.
        //
        // Both directions for the same reason. The interaction is walking seed
        // space with what you have already found pinned, and a walk that only
        // goes forward makes the body you just passed unrecoverable.
        if ui
            .button("◀")
            .on_hover_text("the seed before this")
            .clicked()
        {
            record.reroll(record.seed.wrapping_sub(1));
            changed = true;
        }
        if ui
            .button("▶")
            .on_hover_text("the seed after this")
            .clicked()
        {
            record.reroll(record.seed.wrapping_add(1));
            changed = true;
        }
    });

    // **What generation drew this body, and whether this build agrees**
    // (symbios-avatar #103, #169). A seed is stored so a look can be
    // reproduced, and that promise holds only against the generator that drew
    // it — the engine says so on `GENERATOR_VERSION` and then has no way to
    // tell anybody. This is the reader that should: a record rolled by an
    // older generation still LOADS, and every axis it stores is honoured
    // exactly, but pressing either seed arrow redraws it under today's rules.
    //
    // **"May", because a generation does not move every seed** (#48). Engine
    // generation 6 added a helmet coin that lands on one seed in ten and left
    // the other nine drawing what they drew under 5, so "will not reproduce"
    // was false nine times in ten - and this build cannot tell which seed is
    // which without re-rolling it.
    if record.generator != GENERATOR_VERSION {
        ui.horizontal_wrapped(|ui| {
            ui.small(format!(
                "⚠ rolled by generator {}, this build draws {} - the stored axes are \
                 exact, but re-rolling this seed may draw it differently",
                record.generator, GENERATOR_VERSION
            ));
        });
    }

    noted |= lock_row(ui, record);
    (changed, noted)
}

/// The lock toggles of [`identity`] and what the hunt is holding, returning
/// whether any lock was toggled. Its own function since the frame lock took a
/// name per plan (symbios-avatar #366), which took `identity` past its length.
fn lock_row(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    let anatomy = record.archetype.anatomy();
    let frame = record.archetype.composite_priors().frame;
    // What an animal has for hair is rolled under the hair lock
    // (symbios-avatar #369), and on a bird that is how full its feathers are.
    // Scales and bare skin have none, and no lock on it.
    let fur = match &record.archetype {
        Archetype::Animal(params) => animal::fullness(params.kind().covering()),
        _ => None,
    };
    let mut noted = false;
    ui.horizontal_wrapped(|ui| {
        ui.label("locked");
        for category in Category::ALL {
            // A lock on what this body never rolls holds nothing (#365).
            let rolled = match category {
                Category::Hair => anatomy.human_head() || fur.is_some(),
                Category::Outfit | Category::Extras => anatomy.human_trunk(),
                _ => true,
            };
            if !rolled {
                continue;
            }
            let mut locked = record.locks.is_locked(category);
            if ui
                .toggle_value(&mut locked, lock_name(category, frame, fur))
                .changed()
            {
                // A lock changes nothing about the body until the next
                // re-roll, so it is not a reason to rebuild one.
                record.locks.toggle(category);
                noted = true;
            }
        }
    });
    if record.locks.is_everything() {
        ui.small("every category locked: a re-roll would do nothing");
    } else {
        // What the hunt is actually searching, said plainly. Locking IS the
        // technique — keep what you have found, step the seed, judge only what
        // is still moving — and it stays invisible unless the panel says which
        // part of the body the next step is allowed to touch.
        let held = record.locks.locked();
        if !held.is_empty() {
            let names: Vec<&str> = held
                .into_iter()
                .map(|category| lock_name(category, frame, fur))
                .collect();
            ui.small(format!("hunting, holding {}", names.join(", ")));
        }
    }
    noted
}

/// The name to show a category by.
///
/// Ten of them, and head shape, complexion and hair are three rather than one
/// because they are what a creator most often wants to hold apart — a face kept
/// while its colouring is rolled.
#[must_use]
pub fn category_name(category: Category) -> &'static str {
    match category {
        Category::Stature => "stature",
        Category::Build => "build",
        Category::Frame => "frame",
        Category::Proportions => "proportions",
        Category::Head => "head",
        Category::Colouring => "colouring",
        Category::Hair => "hair",
        Category::Age => "age",
        Category::Outfit => "outfit",
        Category::Extras => "extras",
    }
}

/// The name to show a lock by: its category's, except that on a body with no
/// frame axis the frame lock is "family", because what it keeps there is the
/// kind of animal the body is - its species and its cross (symbios-avatar
/// #366); and on a body with `fur`, or feathers, the hair lock has that name,
/// which is what a re-roll draws under it there (symbios-avatar #369).
fn lock_name(category: Category, frame: bool, fur: Option<&'static str>) -> &'static str {
    match (category, fur) {
        (Category::Frame, _) if !frame => "family",
        (Category::Hair, Some(fur)) => fur,
        _ => category_name(category),
    }
}

/// The high tier: what the body is, said at the level a person is described at.
///
/// Four axes that each reach many quantities, against the dozens below that
/// each reach one. They sit at the top and open by default because that is the
/// order somebody should meet them in — decide who this is, then correct what
/// the formulas got wrong about them.
///
/// **Two of these are not exploration axes and must not get an envelope
/// slider.** `femininity` and `mass` are shape axes and carry the usual widened
/// range; `bodyFat` is a real fraction of body mass over its own bounds and
/// `age` is a count of whole years. Handing either the ±3 treatment would offer
/// a negative body-fat fraction and a two-hundred-year-old, which is why the
/// engine does not stretch them.
pub fn composite_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    use symbios_avatar::plan::{AGE_RANGE, BODY_FAT_RANGE};

    // An animal reads none of them: its own sliders say it.
    if matches!(record.archetype, Archetype::Animal(_)) {
        return false;
    }
    let mut changed = false;
    egui::CollapsingHeader::new("composites")
        .default_open(true)
        .show(ui, |ui| {
            // A person's axis (symbios-avatar #178): a body whose plan does not
            // read it is not offered it, and is told why where it would be.
            let frame = record.archetype.composite_priors().frame;
            let composites = &mut record.composites;
            if frame {
                changed |= explored(
                    ui,
                    "femininity",
                    &mut composites.femininity,
                    0.0,
                    (-1.0, 1.0),
                );
            } else {
                ui.small("This body has no frame axis: femininity is a person's.");
            }
            changed |= explored(ui, "mass", &mut composites.mass, 0.0, (-1.0, 1.0));
            changed |= axis(
                ui,
                "body fat",
                &mut composites.body_fat,
                BODY_FAT_RANGE.0..=BODY_FAT_RANGE.1,
            );
            // Whole years, so a slider that steps in thousandths would be
            // showing a record no reader can hold — the same argument the hair
            // lock count is on a plain integer slider for.
            changed |= ui
                .add(
                    egui::Slider::new(&mut composites.age, AGE_RANGE.0..=AGE_RANGE.1)
                        .text("age")
                        .suffix(" yr"),
                )
                .changed();
        });
    changed
}

/// The archetype's own axes, whichever archetype it is.
///
/// A person's are offsets to what the composites derived. An animal's are its
/// species, what it is crossed with, and how it differs from it.
///
/// Takes the whole record, as every section does, so that a host calls them
/// all alike.
pub fn body_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    let mut changed = false;
    egui::CollapsingHeader::new("body")
        .default_open(true)
        .show(ui, |ui| match &mut record.archetype {
            Archetype::Humanoid(params) => {
                // Envelope ranges (symbios-avatar #160), and the head's two
                // skull axes join the panel: an exploration editor that
                // cannot reach `head_breadth` is missing the loudest axis a
                // skull has.
                let stature = symbios_avatar::HumanoidParams::height_envelope();
                changed |= axis(ui, "height", &mut params.height, stature.0..=stature.1);
                // `build` and `muscle` used to sit here and are gone
                // (symbios-avatar #164): they retired into the `mass` and
                // `bodyFat` composites above, which reach the same radii
                // allometrically rather than by one factor on all of them. The
                // panel keeps them in the composites section and not here,
                // which is the whole point of the two tiers — this block is the
                // per-region OFFSETS, and how heavy a body is was never one.
                changed |= explored(
                    ui,
                    "shoulder width",
                    &mut params.shoulder_width,
                    0.0,
                    (-1.0, 1.0),
                );
                changed |= explored(ui, "hip width", &mut params.hip_width, 0.0, (-1.0, 1.0));
                changed |= explored(ui, "limb length", &mut params.limb_length, 0.0, (-1.0, 1.0));
                changed |= explored(ui, "neck length", &mut params.neck_length, 0.0, (-1.0, 1.0));
                changed |= explored(ui, "head size", &mut params.head_size, 0.0, (-1.0, 1.0));
                changed |= explored(
                    ui,
                    "head breadth",
                    &mut params.head_breadth,
                    0.0,
                    (-1.0, 1.0),
                );
                changed |= explored(ui, "face length", &mut params.face_length, 0.0, (-1.0, 1.0));
                changed |= explored(
                    ui,
                    "extremity size",
                    &mut params.extremity_size,
                    0.0,
                    (-1.0, 1.0),
                );
                // The chest's five (symbios-avatar #273 and #289), and they are here
                // rather than with the composites for `head_breadth`'s reason:
                // this block is the per-region OFFSETS, and how much chest a
                // body has by default is `femininity`, `mass` and `bodyFat`'s
                // to say. **A chest is invisible on a dressed body** — the skin
                // under the clothes is not emitted — so a creator dragging
                // these with an outfit on sees nothing until the garment
                // catches up, which is worth knowing before it is reported as
                // a bug.
                changed |= explored(
                    ui,
                    "chest volume",
                    &mut params.chest_volume,
                    0.0,
                    (-1.0, 1.0),
                );
                changed |= explored(
                    ui,
                    "chest projection",
                    &mut params.chest_projection,
                    0.0,
                    (-1.0, 1.0),
                );
                changed |= explored(ui, "chest lift", &mut params.chest_lift, 0.0, (-1.0, 1.0));
                // The two milestone #9 added (symbios-avatar #289): where the
                // chest's volume sits rather than how much of it there is.
                // **Both are placements, so both are invisible on a flat
                // chest** — the engine scales the pair by the projection it
                // has, which is `femininity`, `mass` and `bodyFat`'s to say —
                // and `spacing` has a rail that moves with the body: a lobe may
                // come no closer to the sternum than 1.5 of its own spread, so
                // on a soft body the slider stops delivering before it stops
                // moving. That is the engine's `SPACING_FLOOR` and not a
                // clamp this panel can show.
                changed |= explored(
                    ui,
                    "chest spacing",
                    &mut params.chest_spacing,
                    0.0,
                    (-1.0, 1.0),
                );
                changed |= explored(
                    ui,
                    "chest fullness",
                    &mut params.chest_fullness,
                    0.0,
                    (-1.0, 1.0),
                );
            }
            Archetype::Animal(params) => changed |= animal::body(ui, params),
            // An archetype this build does not know about is kept verbatim
            // rather than edited into something else — a panel that offered
            // sliders for it would write a body over one it cannot read.
            unknown @ Archetype::Unknown { .. } => {
                let name = unknown.name();
                ui.small(format!("{name} is not an archetype this panel knows"));
            }
        });
    changed
}

/// One complexion swatch's colour, as egui wants it.
///
/// `#[allow]`ed rather than worked around: the input is clamped to `0..=1` and
/// multiplied by 255 before rounding, so there is no truncation to lose and no
/// sign to lose either. Written once, here, so the exception is one line rather
/// than three at each channel.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clamped unit float scaled to 0..=255 fits a byte by construction"
)]
fn swatch(tone: symbios_avatar::Vec3) -> egui::Color32 {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgb(byte(tone.x), byte(tone.y), byte(tone.z))
}

/// Whether a complexion is what this body is painted from: a person, and the
/// default person the engine builds for a body it does not know.
fn painted_as_a_person(archetype: &Archetype) -> bool {
    matches!(
        archetype,
        Archetype::Humanoid(_) | Archetype::Unknown { .. }
    )
}

/// Complexion.
///
/// Drawn for every body painted from one, which an animal is not
/// (symbios-avatar #368): it wears a coat, [`coat_axes`], and its stored
/// complexion moves nothing on it.
pub fn skin_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if !painted_as_a_person(&record.archetype) {
        return false;
    }
    let mut changed = false;
    egui::CollapsingHeader::new("skin").show(ui, |ui| {
        // **The ramp the engine already has, drawn** (#122). A melanin slider
        // is a number between two ends nobody can see, and a complexion is the
        // one axis on this record somebody arrives with an opinion about
        // already. The stops are sampled from `SkinParams::base_tone`, so these
        // are the engine's own curve rather than a palette invented here — a
        // swatch cannot drift from the tone it paints.
        //
        // They follow `undertone` too, which is the point of sampling rather
        // than hard-coding: the menu restates itself as that slider moves, so
        // the interaction between the two axes is visible instead of guessed.
        ui.horizontal_wrapped(|ui| {
            ui.label("complexion");
            let skin = record.skin;
            let tone = |melanin: f32| {
                let probe = symbios_avatar::SkinParams { melanin, ..skin };
                probe.base_tone().to_array()
            };
            let own = egui::Button::new(" ")
                .fill(swatch(skin.base_tone()))
                .min_size(egui::vec2(20.0, 20.0))
                .sense(egui::Sense::hover());
            ui.add(own).on_hover_text("as it is now");
            let ramp = Ramp {
                word: "melanin",
                stops: 11,
                paint: &tone,
            };
            let own = |_: [f32; 3], at: f32| (skin.melanin - at).abs() < 0.05;
            if let Some((_, melanin)) = presets(ui, "complexion", &[ramp], own) {
                record.skin.melanin = melanin;
                changed = true;
            }
        });
        changed |= axis(ui, "melanin", &mut record.skin.melanin, 0.0..=1.0);
        changed |= signed(ui, "undertone", &mut record.skin.undertone);
        changed |= axis(ui, "blush", &mut record.skin.blush, 0.0..=1.0);
        changed |= axis(ui, "freckles", &mut record.skin.freckles, 0.0..=1.0);
        // **Stubble was the fifth slider here and is not a complexion axis any
        // more** (symbios-avatar #212). The painted hair layer replaced what it
        // drew, and it is asked for per region now — the `painted` slider and
        // its colour inside each of the five hair zones. The axis it moved had
        // been read by nothing since that landed, so this slider did nothing and
        // there was no way to tell from the panel that it would not.
    });
    changed
}

/// What an animal wears (symbios-avatar #368): one of the coats its species is
/// seen in or another's, where the marks of it lie, and any colour of its own
/// over the coat's (symbios-avatar #401). The section is called by what the
/// species is clad in, a coat, a plumage, scales or skin, and its colours are
/// named to go with it.
///
/// The marks are a seed, thrown again rather than slid, because neighbouring
/// seeds lay out unrelated marks and a slider over them would promise a
/// nearness that is not there.
pub fn coat_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    match &mut record.archetype {
        Archetype::Animal(params) => animal::coat(ui, params, &record.extras),
        _ => false,
    }
}

/// The marks seed thrown after `marks`: a step through all 65 536 that
/// visits every layout before it repeats one.
fn next_marks(marks: u16) -> u16 {
    // Full period modulo 2^16: the increment is odd and the multiplier one
    // more than a multiple of four.
    marks.wrapping_mul(0x9e35).wrapping_add(0x79b9)
}

/// How the eyes are shaped and set. An animal has a slider for
/// its eyes among its own and their colour in its coat.
pub fn eye_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if matches!(record.archetype, Archetype::Animal(_)) {
        return false;
    }
    let mut changed = false;
    egui::CollapsingHeader::new("eyes").show(ui, |ui| {
        changed |= explored(ui, "size", &mut record.eyes.size, 0.5, (0.0, 1.0));
        changed |= explored(ui, "spacing", &mut record.eyes.spacing, 0.0, (-1.0, 1.0));
        changed |= explored(ui, "depth", &mut record.eyes.depth, 0.0, (-1.0, 1.0));
        changed |= explored(ui, "aperture", &mut record.eyes.aperture, 0.8, (0.0, 1.0));
        changed |= explored(ui, "tilt", &mut record.eyes.tilt, 0.0, (-1.0, 1.0));
        // The iris fades inner to outer across the disc; the ring is the
        // circle around it (symbios-avatar #229).
        changed |= eye_colour(ui, "iris inner", &mut record.eyes.inner);
        changed |= eye_colour(ui, "iris outer", &mut record.eyes.outer);
        changed |= eye_colour(ui, "limbal ring", &mut record.eyes.ring);
    });
    changed
}

/// The face: how it is drawn, whose it is, and every feature on it (#68).
///
/// **The two at the top are about the whole face.** `style` runs from a face
/// as real as the scans it comes from, through this family's own look, to a
/// cartoon; `likeness` is how much of the seed's own person shows, from
/// nobody in particular to a character.
///
/// Drawn only for a body whose head is a human skull (symbios-avatar #365):
/// on any other head nothing reads these axes, and a slider that moves
/// nothing is worse than none.
pub fn face_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if !record.archetype.anatomy().human_head() {
        return false;
    }
    let face = &mut record.face;
    let mut changed = false;
    egui::CollapsingHeader::new("face").show(ui, |ui| {
        let (real, drawn) = symbios_avatar::face::STYLE_RANGE;
        changed |= axis(ui, "style: real to drawn", &mut face.style, real..=drawn);
        let (nobody, character) = symbios_avatar::face::LIKENESS_RANGE;
        changed |= axis(ui, "likeness", &mut face.likeness, nobody..=character);
        ui.separator();
        for (name, value, middle) in [
            ("nose", &mut face.nose, 0.5),
            ("nose width", &mut face.nose_width, 0.5),
            ("nose length", &mut face.nose_length, 0.0),
            ("brow", &mut face.brow, 0.5),
            ("brow height", &mut face.brow_height, 0.0),
            ("cheekbones", &mut face.cheekbones, 0.0),
            ("cheeks", &mut face.cheeks, 0.0),
            ("mouth", &mut face.mouth, 0.5),
            ("mouth width", &mut face.mouth_width, 0.5),
            ("jaw", &mut face.jaw, 0.0),
            ("chin", &mut face.chin, 0.0),
            ("chin length", &mut face.chin_length, 0.0),
            ("ears", &mut face.ears, 0.5),
        ] {
            // The older six run from nothing to all of it, the newer seven to
            // either side of the body's own.
            let ordinary = if middle > 0.0 {
                (0.0, 1.0)
            } else {
                (-1.0, 1.0)
            };
            changed |= explored(ui, name, value, middle, ordinary);
        }
    });
    changed
}

/// What nobody is born with: horns and halos, wings and tails, scales and cat's
/// eyes (#68, symbios-avatar #573).
///
/// **Built from the engine's catalogue and naming nothing itself**
/// ([`extras::kinds`], [`extras::animal_kinds`]): a kind the engine learns is offered
/// here the day it does, with its own styles, its own sliders and its own word
/// for what each slider does to it.
///
/// Drawn for a person, and for an animal with what fits one: there what its
/// species is born with stands first, to be changed or taken away. **An animal
/// that flies by birth is offered none** (`Family::flies`): the engine grows
/// nothing on a bird, and a bat's own wings are where the others would go. Nor is
/// an insect or a spider (`Family::is_shelled`), on whose shell nothing grows. Their
/// section says so in one line, with the way to be rid of pieces the record
/// brings from a body that wore some.
pub fn extra_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if let Archetype::Animal(params) = &record.archetype {
        let family = params.kind().family;
        if family.flies() {
            let why = "Nothing is put on an animal that flies: it has what it was born with.";
            return no_extras(ui, why, &mut record.extras);
        }
        if family.is_shelled() {
            let why = "Nothing is put on an insect or a spider: it has what it was born with.";
            return no_extras(ui, why, &mut record.extras);
        }
    }
    // Whose they are, for what grows on one animal and not on another.
    let on = match &record.archetype {
        Archetype::Animal(params) => Some(params.kind()),
        other if other.anatomy().human_trunk() => None,
        _ => return false,
    };
    let offered: Vec<&'static extras::Kind> = match on {
        Some(on) => extras::animal_kinds()
            .filter(|kind| animal::grows(on, kind))
            .collect(),
        None => extras::kinds().collect(),
    };
    let own: &[Born] = on.map_or(&[], |on| on.born);
    let mut changed = false;
    egui::CollapsingHeader::new("extras").show(ui, |ui| {
        changed |= animal::born(ui, &offered, own, &mut record.extras);
        changed |= add_extra(ui, &offered, &mut record.extras);
        let mut dropped = None;
        for (at, piece) in record.extras.iter_mut().enumerate() {
            let own = own.iter().any(|own| own.kind == piece.kind);
            // Said by the row above.
            if own && piece.style == extras::NONE {
                continue;
            }
            ui.push_id(("extra", at), |ui| {
                let (moved, drop) = extra_piece(ui, &offered, piece, own, on);
                changed |= moved;
                if drop {
                    dropped = Some(at);
                }
            });
        }
        if let Some(at) = dropped {
            record.extras.remove(at);
            changed = true;
        }
    });
    changed
}

/// What stands in the catalogue's place on an animal that nothing is put on, and
/// `why`. Whether what it carried was taken off.
fn no_extras(ui: &mut egui::Ui, why: &str, worn: &mut Vec<Extra>) -> bool {
    let mut changed = false;
    egui::CollapsingHeader::new("extras").show(ui, |ui| {
        ui.small(why);
        // A person's horns stay on the record of the bat it became, and the
        // engine draws them there.
        let carried = worn.iter().filter(|piece| piece.style != extras::NONE);
        let carried = carried.count();
        if carried > 0
            && ui
                .button(format!("take off the {carried} it carries"))
                .clicked()
        {
            worn.retain(|piece| piece.style == extras::NONE);
            changed = true;
        }
    });
    changed
}

/// The catalogue in a menu, by its groups. Whether a piece was put on.
fn add_extra(ui: &mut egui::Ui, offered: &[&'static extras::Kind], worn: &mut Vec<Extra>) -> bool {
    // Painted rather than hovered, since a greyed button shows no hover text.
    if worn.len() >= extras::MOST {
        ui.weak(format!("{} pieces is the most a body wears", extras::MOST));
        return false;
    }
    let mut groups: Vec<Group<&'static extras::Kind>> = Vec::new();
    for &kind in offered {
        let line = (kind.label, kind);
        match groups.iter_mut().find(|(group, _)| *group == kind.group) {
            Some((_, lines)) => lines.push(line),
            None => groups.push((kind.group, vec![line])),
        }
    }
    let Some(kind) = choice(ui, "put on", "pick a piece", groups, |_| false) else {
        return false;
    };
    // One that an animal has none of any more is given back that way.
    worn.retain(|piece| piece.kind != kind.name || piece.style != extras::NONE);
    let style = kind.styles.first().map_or("", |style| style.name);
    worn.push(Extra::new(kind.name, style));
    true
}

/// One piece a body wears: its style, its sliders and its colours. Whether it
/// changed, and whether its entry is to go. `own` is one of a kind the animal
/// is born with, and there it can be taken off or be as it was born. `on` is the
/// animal's species, for the sliders that do something there.
fn extra_piece(
    ui: &mut egui::Ui,
    offered: &[&'static extras::Kind],
    piece: &mut Extra,
    own: bool,
    on: Option<&Species>,
) -> (bool, bool) {
    let known = offered.iter().find(|kind| kind.name == piece.kind);
    let style = known.and_then(|kind| kind.style(&piece.style).or(kind.styles.first()));
    let title = match (known, style) {
        (Some(kind), Some(style)) => format!("{}: {}", kind.label, style.label),
        _ => format!("{} {}", piece.kind, piece.style),
    };
    let mut changed = false;
    let mut drop = false;
    // Its own id, or picking another style would rename the header and shut it.
    egui::CollapsingHeader::new(title)
        .id_salt("piece")
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let off = ui.small_button("take off").clicked();
                if own {
                    drop = ui.small_button("as it was born").clicked();
                    if off {
                        *piece = Extra::new(&piece.kind, extras::NONE);
                        changed = true;
                    }
                } else {
                    drop = off;
                }
            });
            let (Some(kind), Some(style)) = (known, style) else {
                // Painted, not hovered, for the reason `kept_unknown` gives.
                let elsewhere = extras::animal_kinds().any(|kind| kind.name == piece.kind);
                let why = if on.is_some() && elsewhere {
                    "this does not grow on this animal"
                } else {
                    "this build cannot draw this piece"
                };
                ui.small(format!("{why}; it is kept as it is unless you take it off"));
                return;
            };
            let styles = kind.styles.iter().map(|one| (one.label, one.name));
            let own = |name: &&str| *name == style.name;
            if let Some(name) = choice(ui, "style", "", vec![("", styles.collect())], own) {
                name.clone_into(&mut piece.style);
                changed = true;
            }
            for &(slider, name) in style.sliders {
                if on.is_some_and(|on| animal::is_idle(on, kind.name, style.name, slider)) {
                    continue;
                }
                let (low, high) = extras::REACH;
                changed |= axis(ui, name, piece.at_mut(slider), low..=high);
            }
            if on.is_none() || !animal::is_skin(kind.name, style.name) {
                changed |= own_colour(ui, "colour", &mut piece.colour, style.colour);
                changed |= own_colour(ui, "second colour", &mut piece.tip, style.tip);
            }
            if on.is_none_or(|on| animal::can_glow(on, kind.name, style.name)) {
                changed |= own_glow(ui, &mut piece.glow, style.glow);
            }
        });
    (changed, drop)
}

/// A colour a piece may have of its own: the style's until one is picked, and a
/// way back to it.
fn own_colour(
    ui: &mut egui::Ui,
    name: &str,
    colour: &mut Option<[f32; 3]>,
    designed: [f32; 3],
) -> bool {
    let mut changed = false;
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            let mut shown = colour.unwrap_or(designed);
            if free_colour(ui, &mut shown) {
                *colour = Some(shown);
                changed = true;
            }
            if colour.is_some() && ui.small_button("as designed").clicked() {
                *colour = None;
                changed = true;
            }
        });
    });
    changed
}

/// How brightly a piece shines of itself, likewise.
fn own_glow(ui: &mut egui::Ui, glow: &mut Option<f32>, designed: f32) -> bool {
    let mut shown = glow.unwrap_or(designed);
    let mut changed = axis(ui, "glow", &mut shown, 0.0..=1.0);
    if changed {
        *glow = Some(shown);
    }
    if glow.is_some() && ui.small_button("glow as designed").clicked() {
        *glow = None;
        changed = true;
    }
    changed
}

/// Hair, which is five follicle regions rather than one head.
///
/// **One section per follicle region, each carrying both layers**, because that
/// is what the record now says: a region has a base style out of its own
/// catalogue, a cut, two colours to fade between, the hair painted into the skin
/// under it, and the shape parameters that say where on the head it grows at
/// all. The eight scalars this replaced described one sculpted shell and could
/// not say that a face has eyebrows.
///
/// The five are nested one level down rather than laid out flat: fifty-odd
/// controls in one open header is a wall, and a person editing a beard is not
/// editing a hairline. egui only runs the body of an OPEN header, so the four
/// nobody has opened cost nothing to draw.
///
/// Drawn only for a body whose head is a human skull, where every follicle
/// region is (symbios-avatar #365).
pub fn hair_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if !record.archetype.anatomy().human_head() {
        return false;
    }
    let mut changed = false;
    egui::CollapsingHeader::new("hair").show(ui, |ui| {
        changed |= zone(ui, "scalp", |ui| {
            kept_unknown(
                ui,
                record.hair.scalp.style == symbios_avatar::ScalpStyle::None,
                record.hair.unrecognised.scalp.as_ref(),
            );
            let mut changed = scalp_style(ui, &mut record.hair.scalp.style);
            changed |= tress(ui, &mut record.hair.scalp);
            ui.separator();
            changed |= signed(ui, "hairline", &mut record.hair.regions.scalp.line);
            changed |= axis(
                ui,
                "temples",
                &mut record.hair.regions.scalp.temples,
                0.0..=1.0,
            );
            changed |= signed(ui, "nape", &mut record.hair.regions.scalp.nape);
            changed
        });
        changed |= zone(ui, "brows", |ui| {
            kept_unknown(
                ui,
                record.hair.brows.style == symbios_avatar::BrowStyle::None,
                record.hair.unrecognised.brows.as_ref(),
            );
            let mut changed = brow_style(ui, &mut record.hair.brows.style);
            changed |= tress(ui, &mut record.hair.brows);
            ui.separator();
            changed |= signed(ui, "rise", &mut record.hair.regions.brows.rise);
            changed |= signed(ui, "apart", &mut record.hair.regions.brows.apart);
            changed |= signed(ui, "reach", &mut record.hair.regions.brows.reach);
            changed |= signed(ui, "arch", &mut record.hair.regions.brows.arch);
            changed
        });
        changed |= zone(ui, "moustache", |ui| {
            kept_unknown(
                ui,
                record.hair.moustache.style == symbios_avatar::MoustacheStyle::None,
                record.hair.unrecognised.moustache.as_ref(),
            );
            let mut changed = moustache_style(ui, &mut record.hair.moustache.style);
            changed |= tress(ui, &mut record.hair.moustache);
            ui.separator();
            changed |= signed(ui, "width", &mut record.hair.regions.moustache.width);
            changed |= signed(ui, "drop", &mut record.hair.regions.moustache.drop);
            changed
        });
        changed |= zone(ui, "chin", |ui| {
            kept_unknown(
                ui,
                record.hair.chin.style == symbios_avatar::ChinStyle::None,
                record.hair.unrecognised.chin.as_ref(),
            );
            let mut changed = chin_style(ui, &mut record.hair.chin.style);
            changed |= tress(ui, &mut record.hair.chin);
            ui.separator();
            changed |= signed(ui, "width", &mut record.hair.regions.chin.width);
            changed |= signed(ui, "under", &mut record.hair.regions.chin.under);
            changed |= signed(ui, "rise", &mut record.hair.regions.chin.rise);
            changed
        });
        changed |= zone(ui, "flanks", |ui| {
            kept_unknown(
                ui,
                record.hair.flanks.style == symbios_avatar::FlankStyle::None,
                record.hair.unrecognised.flanks.as_ref(),
            );
            let mut changed = flank_style(ui, &mut record.hair.flanks.style);
            changed |= tress(ui, &mut record.hair.flanks);
            ui.separator();
            changed |= signed(ui, "cheek", &mut record.hair.regions.flanks.cheek);
            changed |= signed(ui, "under", &mut record.hair.regions.flanks.under);
            changed |= signed(ui, "sideburn", &mut record.hair.regions.flanks.sideburn);
            changed
        });
    });
    changed
}

/// One region's header, whose body only runs when it is open.
fn zone(ui: &mut egui::Ui, name: &str, body: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    egui::CollapsingHeader::new(name)
        .show(ui, body)
        .body_returned
        .unwrap_or(false)
}

/// The half of a region that is the same whatever grows there: how it is cut,
/// the two colours it fades between, and the hair painted into the skin.
///
/// Generic over the region's style for the same reason `Tress` is: a bob is not
/// a thing a chin can have, so the styles are five types — but everything else
/// about a region is one type with five parameters, and writing this out five
/// times is five chances for one of them to drift.
fn tress<S: symbios_avatar::hair::Style>(
    ui: &mut egui::Ui,
    tress: &mut symbios_avatar::hair::Tress<S>,
) -> bool {
    let mut changed = axis(ui, "length", &mut tress.cut.length, 0.0..=1.0);
    changed |= axis(ui, "thickness", &mut tress.cut.thickness, 0.0..=1.0);
    changed |= axis(ui, "density", &mut tress.cut.density, 0.0..=1.0);
    changed |= axis(ui, "droop", &mut tress.cut.droop, 0.0..=1.0);
    changed |= hair_colour(ui, "roots", &mut tress.roots);
    changed |= hair_colour(ui, "tips", &mut tress.tips);
    changed |= axis(ui, "painted", &mut tress.skin.density, 0.0..=1.0);
    changed |= hair_colour(ui, "paint", &mut tress.skin.colour);
    changed
}

/// One hair colour: the engine's own natural ramp, and a free picker beside it.
///
/// **Both, and the pair is the point.** The melanin ramp
/// is what a natural head of hair sits on and it is drawn here from the engine's
/// own function rather than from a palette invented in this crate, so a swatch
/// cannot drift from the hair it paints — the same argument the complexion menu
/// makes. But the ramp's light end is a warm blonde, so it cannot say grey, and
/// it cannot say green either; the record stores free sRGB precisely so that it
/// can, and a panel offering only the ramp would put half the record out of
/// reach the way a `0..=1` slider puts an axis with a wider range out of reach.
///
/// **The picker is sRGB on both sides.** `Color32` is sRGB bytes and the record
/// is sRGB thousandths, so nothing here converts — which is the whole trap this
/// crate has already paid for once in the other direction, where copying the
/// engine's sRGB vertex colours into a linear channel drew dark hair as milk
/// chocolate. The one loss is precision: a byte is coarser than a thousandth,
/// so a colour that has been through the picker lands on a 1/255 step. It is
/// only written back when the picker actually changed, so a colour nobody
/// touches keeps the value the record was loaded with.
fn hair_colour(ui: &mut egui::Ui, name: &str, colour: &mut [f32; 3]) -> bool {
    ramped_colour(
        ui,
        name,
        colour,
        symbios_avatar::hair::style::melanin,
        "melanin",
    )
}

/// One iris colour: the engine's pigment ramp, and a free picker beside it.
///
/// The same pair [`hair_colour`] offers, for the same two reasons: the ramp is
/// drawn from the engine's own
/// `iris_pigment` so a swatch cannot drift from the iris a roll paints, and the
/// free picker reaches the fantasy colours the record's channels deliberately
/// leave open.
fn eye_colour(ui: &mut egui::Ui, name: &str, colour: &mut [f32; 3]) -> bool {
    ramped_colour(
        ui,
        name,
        colour,
        symbios_avatar::face::eye::iris_pigment,
        "pigment",
    )
}

/// The widget both of the above are: a free picker, and swatches of the engine's
/// ramp in a menu beside it.
fn ramped_colour(
    ui: &mut egui::Ui,
    name: &str,
    colour: &mut [f32; 3],
    ramp: impl Fn(f32) -> [f32; 3],
    word: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(name);
        changed |= free_colour(ui, colour);
        let ramp = Ramp {
            word,
            stops: 9,
            paint: &ramp,
        };
        changed |= preset_colour(ui, name, &[ramp], colour);
    });
    changed
}

/// The menu of quick picks beside a free picker. Whether one was picked.
///
/// The swatch a colour sits on is marked, within a quarter of a byte, which is
/// the picker's own precision.
fn preset_colour(ui: &mut egui::Ui, name: &str, ramps: &[Ramp], colour: &mut [f32; 3]) -> bool {
    let own = *colour;
    let worn = |tone: [f32; 3], _: f32| tone.iter().zip(own).all(|(a, b)| (a - b).abs() < 0.004);
    let picked = presets(ui, name, ramps, worn);
    if let Some((tone, _)) = picked {
        *colour = tone;
    }
    picked.is_some()
}

/// The free sRGB picker beside a menu of swatches.
///
/// Written back only when the picker changed, so a colour nobody touches keeps
/// the value the record was loaded with rather than the byte the picker holds.
///
/// **And only when the bytes moved** (symbios-avatar #423): with its popup
/// open and nothing touched, egui's button can report a change while handing
/// back the very bytes it was shown, from its own HSV round trip. Taken at its
/// word, that stored a coat channel that was only following the coat, and
/// with it the whole coat of a bat that stored none, merely by being looked
/// at. The same bytes are the same colour, so nothing is written.
fn free_colour(ui: &mut egui::Ui, colour: &mut [f32; 3]) -> bool {
    let shown = swatch(symbios_avatar::Vec3::from_array(*colour));
    let mut free = shown;
    let changed = ui
        .color_edit_button_srgba(&mut free)
        .on_hover_text("any colour, sRGB")
        .changed()
        && free != shown;
    if changed {
        *colour = [
            f32::from(free.r()) / 255.0,
            f32::from(free.g()) / 255.0,
            f32::from(free.b()) / 255.0,
        ];
    }
    changed
}

/// Styles that stand together in a menu, under their small word.
type Row<S> = (&'static str, &'static [(&'static str, S)]);

/// A region's styles in a menu, those of a kind together.
///
/// Picking a style hands back a fresh instance of it rather than trying to carry
/// an axis across: a bob's fringe and a tail's height are different quantities
/// that happen to be spelled the same way, and carrying one into the other is
/// how a panel writes a haircut nobody asked for.
fn styles<S: Copy>(ui: &mut egui::Ui, current: &mut S, rows: &[Row<S>]) -> bool {
    let groups = rows.iter().map(|&(kind, all)| (kind, all.to_vec()));
    // By variant, not by value: a bob at fringe 0.8 is still the bob, and
    // comparing whole values left it unmarked and let a click on it reset the
    // fringe to the middle.
    let own = std::mem::discriminant(current);
    let own = |style: &S| std::mem::discriminant(style) == own;
    let picked = choice(ui, "style", "", groups.collect(), own);
    if let Some(style) = picked {
        *current = style;
    }
    picked.is_some()
}

/// A line saying a region's record names a style this build cannot draw.
///
/// **Painted, not hovered** (#48). Since engine 0.9 a record from a newer build
/// that names a style this one does not know still loads: the region reads as
/// `none` - which is what the menu below shows as picked - and the style object
/// is kept and written back unchanged for as long as the region stays `none`,
/// so saving the record does not delete somebody's haircut. Without this line
/// the panel would show a bald region and say nothing, and picking any style
/// replaces what was kept, so the person about to do that is the one who needs
/// telling. Shown only while the region is `none`, because that is the only
/// time the kept style is written.
fn kept_unknown(
    ui: &mut egui::Ui,
    none: bool,
    kept: Option<&serde_json::Map<String, serde_json::Value>>,
) {
    if let Some(kept) = kept.filter(|_| none) {
        let name = kept
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unnamed");
        ui.small(format!(
            "this record wears a style this build cannot draw ({name}); it is kept as it is \
             unless you pick another here"
        ));
    }
}

/// The scalp's styles by how long they are, which is how a person looks for a
/// haircut, each at the middle of its own axis.
const SCALP_STYLES: [Row<symbios_avatar::ScalpStyle>; 4] = {
    use symbios_avatar::ScalpStyle as S;
    [
        (
            "short",
            &[
                ("none", S::None),
                ("crop", S::Crop),
                ("pixie", S::Pixie),
                ("side part", S::SidePart),
                ("undercut", S::Undercut),
                ("slick back", S::SlickBack { volume: 0.5 }),
                ("cap", S::Cap { fringe: 0.5 }),
                ("crest", S::Crest { height: 0.5 }),
                ("coily", S::Coily),
                ("cornrows", S::Braids { rows: 0.5 }),
            ],
        ),
        (
            "middling",
            &[
                ("tousled", S::Tousled),
                ("bob", S::Bob { fringe: 0.5 }),
                ("bell", S::Bell { length: 0.5 }),
                ("curly", S::Curly { curl: 0.5 }),
                ("afro", S::Afro { size: 0.5 }),
                ("tucked", S::Tucked),
            ],
        ),
        (
            "long",
            &[
                ("long", S::Long { weight: 0.5 }),
                ("full fringe", S::Fringe),
                ("locs", S::Locs),
            ],
        ),
        (
            "tied",
            &[
                ("tail", S::TiedBack { tail: 0.5 }),
                ("bun", S::Bun { height: 0.5 }),
                ("top knot", S::TopKnot),
            ],
        ),
    ]
};

/// The brows' styles.
const BROW_STYLES: [Row<symbios_avatar::BrowStyle>; 1] = {
    use symbios_avatar::BrowStyle as S;
    [(
        "style",
        &[
            ("none", S::None),
            ("natural", S::Natural),
            ("thick", S::Thick),
            ("sculpted", S::Sculpted),
        ],
    )]
};

/// The upper lip's styles.
const MOUSTACHE_STYLES: [Row<symbios_avatar::MoustacheStyle>; 1] = {
    use symbios_avatar::MoustacheStyle as S;
    [(
        "style",
        &[
            ("none", S::None),
            ("chevron", S::Chevron),
            ("handlebar", S::Handlebar { sweep: 0.5 }),
            ("pencil", S::Pencil { ride: 0.5 }),
            ("sculpted", S::Sculpted { flare: 0.5 }),
        ],
    )]
};

/// The chin's styles.
const CHIN_STYLES: [Row<symbios_avatar::ChinStyle>; 1] = {
    use symbios_avatar::ChinStyle as S;
    [(
        "style",
        &[
            ("none", S::None),
            ("goatee", S::Goatee { point: 0.5 }),
            ("full", S::Full),
            ("braided", S::Braided { twist: 0.5 }),
            ("sculpted", S::Sculpted { length: 0.5 }),
        ],
    )]
};

/// The jaw flanks' styles.
const FLANK_STYLES: [Row<symbios_avatar::FlankStyle>; 1] = {
    use symbios_avatar::FlankStyle as S;
    [(
        "style",
        &[
            ("none", S::None),
            ("sideburns", S::Sideburns { drop: 0.5 }),
            ("full connect", S::FullConnect { reach: 0.5 }),
            ("sculpted", S::Sculpted),
        ],
    )]
};

/// The scalp's catalogue, and whichever axis the picked style carries.
fn scalp_style(ui: &mut egui::Ui, style: &mut symbios_avatar::ScalpStyle) -> bool {
    use symbios_avatar::ScalpStyle as S;
    let mut changed = styles(ui, style, &SCALP_STYLES);
    // Matched rather than looked up, because the axis's NAME is part of the
    // style: "fringe" and "tail" mean different things and a panel that called
    // both of them "axis" would be a panel nobody can use.
    changed |= match style {
        S::None
        | S::Crop
        | S::Tucked
        | S::Tousled
        | S::SidePart
        | S::Locs
        | S::Pixie
        | S::Undercut
        | S::Coily
        | S::Fringe
        | S::TopKnot => false,
        S::Bob { fringe } => axis(ui, "fringe", fringe, 0.0..=1.0),
        S::Long { weight } => axis(ui, "back weight", weight, 0.0..=1.0),
        S::TiedBack { tail } => axis(ui, "tail height", tail, 0.0..=1.0),
        S::Curly { curl } => axis(ui, "curl", curl, 0.0..=1.0),
        // Each named for what it moves rather than for its field: "length" is
        // already the cut's slider just below, and a bell's is where the hem
        // falls.
        S::Cap { fringe } => axis(ui, "fringe notch", fringe, 0.0..=1.0),
        S::SlickBack { volume } => axis(ui, "volume", volume, 0.0..=1.0),
        S::Bell { length } => axis(ui, "hem length", length, 0.0..=1.0),
        S::Bun { height } => axis(ui, "bun height", height, 0.0..=1.0),
        S::Crest { height } => axis(ui, "crest height", height, 0.0..=1.0),
        S::Afro { size } => axis(ui, "size", size, 0.0..=1.0),
        S::Braids { rows } => axis(ui, "rows", rows, 0.0..=1.0),
    };
    changed
}

/// The brows' catalogue, which carries no axis of its own.
fn brow_style(ui: &mut egui::Ui, style: &mut symbios_avatar::BrowStyle) -> bool {
    styles(ui, style, &BROW_STYLES)
}

/// The upper lip's catalogue.
fn moustache_style(ui: &mut egui::Ui, style: &mut symbios_avatar::MoustacheStyle) -> bool {
    use symbios_avatar::MoustacheStyle as S;
    let mut changed = styles(ui, style, &MOUSTACHE_STYLES);
    changed |= match style {
        S::None | S::Chevron => false,
        S::Handlebar { sweep } => axis(ui, "sweep", sweep, 0.0..=1.0),
        S::Pencil { ride } => axis(ui, "ride", ride, 0.0..=1.0),
        S::Sculpted { flare } => axis(ui, "flare", flare, 0.0..=1.0),
    };
    changed
}

/// The chin's catalogue.
fn chin_style(ui: &mut egui::Ui, style: &mut symbios_avatar::ChinStyle) -> bool {
    use symbios_avatar::ChinStyle as S;
    let mut changed = styles(ui, style, &CHIN_STYLES);
    changed |= match style {
        S::None | S::Full => false,
        S::Goatee { point } => axis(ui, "point", point, 0.0..=1.0),
        S::Braided { twist } => axis(ui, "twist", twist, 0.0..=1.0),
        // Named for what it moves: "length" is the cut's slider just below.
        S::Sculpted { length } => axis(ui, "hang", length, 0.0..=1.0),
    };
    changed
}

/// The jaw flanks' catalogue.
fn flank_style(ui: &mut egui::Ui, style: &mut symbios_avatar::FlankStyle) -> bool {
    use symbios_avatar::FlankStyle as S;
    let mut changed = styles(ui, style, &FLANK_STYLES);
    changed |= match style {
        S::None | S::Sculpted => false,
        S::Sideburns { drop } => axis(ui, "drop", drop, 0.0..=1.0),
        S::FullConnect { reach } => axis(ui, "reach", reach, 0.0..=1.0),
    };
    changed
}

/// What the body is wearing: a top, what goes over it, trousers and shoes, and
/// what is on its hands, round its neck and on its head. Each is a style, its
/// colours, a length and a fit where it has them, and optionally a texture
/// (symbios-avatar #354, #568, #591, #602).
///
/// One nested header per garment, the hair section's shape and for its
/// reason: a texture's own panel is a dozen controls, and two of them open at
/// once is a wall.
///
/// Drawn only for a body with a human trunk, which the garments are cut for
/// (symbios-avatar #365).
pub fn outfit_axes(ui: &mut egui::Ui, record: &mut AvatarRecord) -> bool {
    if !record.archetype.anatomy().human_trunk() {
        return false;
    }
    let unseen = hat_unseen(&record.extras);
    let outfit = &mut record.outfit;
    let mut changed = false;
    egui::CollapsingHeader::new("outfit").show(ui, |ui| {
        let slots: [(&str, &mut GarmentParams, &[&str], Option<Lengths>); 7] = [
            (
                "top",
                &mut outfit.top,
                &dress::TOPS,
                Some((dress::SLEEVE_RANGE, &SLEEVE_PRESETS)),
            ),
            (
                "over it",
                &mut outfit.over,
                &dress::OVERS,
                Some((dress::OVER_RANGE, &[])),
            ),
            (
                "trousers",
                &mut outfit.trousers,
                &dress::TROUSERS,
                Some((dress::TROUSER_RANGE, &LEG_PRESETS)),
            ),
            ("shoes", &mut outfit.shoes, &dress::SHOES, None),
            ("hands", &mut outfit.hands, &dress::HANDS, None),
            ("neck", &mut outfit.neck, &dress::NECKS, None),
            ("head", &mut outfit.head, &dress::HEADS, None),
        ];
        for (name, worn, choices, lengths) in slots {
            // A shoe has the size of its foot.
            let fits = name != "shoes";
            changed |= zone(ui, name, |ui| {
                let changed = garment(ui, name, worn, choices, lengths, fits);
                if let ("head", Some(why)) = (name, unseen)
                    && worn.style != dress::NONE
                {
                    ui.small(why);
                }
                changed
            });
        }
    });
    changed
}

/// Why a hat of the outfit is not to be seen, where something among the extras
/// takes its place: the engine keeps it on the record and does not draw it.
fn hat_unseen(extras: &[symbios_avatar::Extra]) -> Option<&'static str> {
    let has = |kind: &str| extras.iter().any(|piece| piece.kind == kind);
    if has("flames") {
        Some("kept, and not worn while the head burns")
    } else if has("crown") {
        Some("kept, and not worn while there is a crown on the head")
    } else {
        None
    }
}

/// How far a garment may run, and the lengths that have names of their own.
type Lengths = ((f32, f32), &'static [(&'static str, f32)]);

/// A top's lengths with names of their own, offered in a menu above the
/// slider: the old cuts (symbios-avatar #356) and the two between them a
/// person names when they talk about a shirt.
const SLEEVE_PRESETS: [(&str, f32); 5] = [
    ("sleeveless", 0.0),
    ("short", 0.25),
    ("elbow", 0.5),
    ("forearm", dress::FOREARM),
    ("wrist", 1.0),
];

/// Trousers' lengths with names of their own, likewise.
const LEG_PRESETS: [(&str, f32); 4] = [
    ("shorts", dress::SHORTS),
    ("knee", 0.5),
    ("calf", dress::CALF),
    ("ankle", 1.0),
];

/// The styles of a slot as its menu lists them: nothing first, then what is worn
/// every day, then the rest. A few of them need no headings.
fn racks<'a>(choices: &[&'a str]) -> Vec<Group<'a, &'a str>> {
    /// How many garments for other occasions are worth a heading of their own.
    const MANY: usize = 3;
    let lines = |keep: &dyn Fn(&str) -> bool| -> Vec<(&'a str, &'a str)> {
        let kept = choices.iter().filter(|&&name| keep(name));
        kept.map(|&name| (name, name)).collect()
    };
    let nothing = lines(&|name| name == dress::NONE);
    let everyday = lines(&|name| name != dress::NONE && dress::is_everyday(name));
    let others = lines(&|name| !dress::is_everyday(name));
    let [one, two] = if others.len() < MANY {
        ["", ""]
    } else {
        ["everyday", "feasts, other times and places"]
    };
    vec![("", nothing), (one, everyday), (two, others)]
}

/// One garment: which it is, its colours, its length, how it sits, and what it is
/// made of.
///
/// **The length is a share of the limb, and the slider says so**: `0.5` is the
/// elbow or the knee on every body, whatever its proportions, and the hem lands
/// where the value says rather than on the nearest ring of faces (#356). The
/// named lengths beside it are the ones a person asks for by name.
///
/// A slot set to `none` shows nothing else: there is nothing to dye.
fn garment(
    ui: &mut egui::Ui,
    id: &str,
    worn: &mut GarmentParams,
    choices: &[&str],
    lengths: Option<Lengths>,
    fits: bool,
) -> bool {
    let mut changed = false;
    let picked = choice(ui, "style", &worn.style, racks(choices), |name| {
        worn.style == *name
    });
    if let Some(name) = picked {
        name.clone_into(&mut worn.style);
        changed = true;
    }
    if !choices.contains(&worn.style.as_str()) {
        // Painted, not hovered, for the reason `kept_unknown` gives.
        ui.small(format!(
            "this record wears a garment this build cannot draw ({}); it is kept as it is unless \
             you pick another here, and drawn as {} until then",
            worn.style, choices[0]
        ));
    }
    if worn.style == dress::NONE {
        return changed;
    }
    changed |= garment_colour(ui, "colour", &mut worn.colour);
    changed |= own_colour(ui, "second colour", &mut worn.accent, worn.colour);
    if let Some((range, presets)) = lengths {
        if !presets.is_empty() {
            // Against a thousandth, which is the grid the record holds a length
            // on: a preset the slider has landed on exactly is that preset.
            let own = |length: &f32| (worn.length - length).abs() < 5e-4;
            let picked = choice(ui, "cut", "in between", vec![("", presets.to_vec())], own);
            if let Some(length) = picked {
                worn.length = length;
                changed = true;
            }
        }
        changed |= axis(ui, "length", &mut worn.length, range.0..=range.1);
    }
    if fits {
        let (tight, baggy) = dress::FIT_RANGE;
        changed |= axis(ui, "tight to baggy", &mut worn.fit, tight..=baggy);
    }
    changed |= garment_texture(ui, id, &mut worn.texture);
    changed
}

/// A garment's colour: a free picker, and beside it a menu of quick picks from the
/// engine's own dye wheel and a grey ramp.
///
/// **Free first, the swatches a convenience.** The record stores any sRGB
/// colour (#355) — the hue-and-shade it replaced could not say black, white or
/// anything saturated — so the picker is the control and the menu is a start:
/// the wheel is `dress::dye` at a middle shade, the dyed-cloth colours the old
/// axes reached, and the ramp is the neutrals a wheel has no room for.
fn garment_colour(ui: &mut egui::Ui, name: &str, colour: &mut [f32; 3]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(name);
        changed |= free_colour(ui, colour);
        // Eight hues round the wheel - its ninth stop would be its first - and
        // nine greys from black to white.
        let dyes = Ramp {
            word: "dye",
            stops: 8,
            paint: &|at| dress::dye(at * 7.0 / 8.0, 0.45),
        };
        let greys = Ramp {
            word: "grey",
            stops: 9,
            paint: &|level| [level; 3],
        };
        changed |= preset_colour(ui, name, &[dyes, greys], colour);
    });
    changed
}

/// What a garment is made of: plain cloth, or one of the tileable surfaces
/// `symbios-texture` generates, at a tile size and a turn, with the
/// generator's own panel under it.
///
/// **The generator's panel is that crate's, not a copy** (#50): it is
/// generated from the same per-field registry as the config, so every range it
/// offers is the envelope the record's `sanitize` clamps to and a slider never
/// shows a value the record cannot hold.
fn garment_texture(ui: &mut egui::Ui, id: &str, texture: &mut Option<GarmentTexture>) -> bool {
    let mut changed = false;
    let current = texture.as_ref().map_or_else(
        || String::from("plain"),
        |worn| worn.surface.name().to_owned(),
    );
    egui::ComboBox::from_id_salt(("garment texture", id))
        .selected_text(format!("made of: {current}"))
        .show_ui(ui, |ui| {
            if ui.selectable_label(texture.is_none(), "plain").clicked() && texture.is_some() {
                *texture = None;
                changed = true;
            }
            for &name in SurfaceConfig::NAMES {
                let picked = current == name;
                if ui.selectable_label(picked, name).clicked()
                    && !picked
                    && let Some(surface) = SurfaceConfig::named(name)
                {
                    // The tile size and the turn carry across a change of
                    // surface: they are the garment's, not the surface's.
                    *texture = Some(match texture.take() {
                        Some(old) => GarmentTexture { surface, ..old },
                        None => GarmentTexture::new(surface),
                    });
                    changed = true;
                }
            }
        });
    let Some(worn) = texture else {
        return changed;
    };
    if !worn.surface.is_known() {
        // Painted, not hovered, for the reason `kept_unknown` gives.
        ui.small(format!(
            "this garment is made of a surface this build cannot draw ({current}); it is kept as \
             it is unless you pick another here, and drawn in its plain colour until then"
        ));
        return changed;
    }
    // Logarithmic, and without a step: a range from a two-centimetre tile to a
    // four-metre one is three decades, and a stepped slider would rewrite a
    // record's value on sight. The host's `sanitize` puts it on the grid.
    changed |= ui
        .add(
            egui::Slider::new(
                &mut worn.scale,
                dress::surface::SCALE_RANGE.0..=dress::surface::SCALE_RANGE.1,
            )
            .logarithmic(true)
            .text("tiles per metre"),
        )
        .changed();
    changed |= axis(
        ui,
        "turn",
        &mut worn.rotation,
        dress::surface::ROTATION_RANGE.0..=dress::surface::ROTATION_RANGE.1,
    );
    if let Some(mut config) = texture_config(&worn.surface) {
        let (writeback, _) = bevy_symbios_texture::ui::texture_config_editor(
            ui,
            &mut config,
            egui::Id::new(("garment surface", id)),
        );
        changed |= writeback && write_back(&mut worn.surface, &config);
    }
    changed
}

/// Takes what the texture crate's panel wrote as the surface worn, and says
/// whether that is another surface.
///
/// **Compared, not trusted** (#62). A colour picker held open reports a change
/// on every frame and hands back the round trip of its own colour, 0.92 as
/// `0.920_000_08`, which parses to the surface it was. A host that rebuilt on
/// the report rebuilt for as long as somebody looked at the picker.
fn write_back(surface: &mut SurfaceConfig, config: &bevy_symbios_texture::TextureConfig) -> bool {
    match surface_config(config) {
        Some(written) if written != *surface => {
            *surface = written;
            true
        }
        _ => false,
    }
}

/// A garment's surface as the texture crate's own tagged config, for its
/// panel. Both are the registry's configs under the same `$type` names, so the
/// native JSON of one is the other.
fn texture_config(surface: &SurfaceConfig) -> Option<bevy_symbios_texture::TextureConfig> {
    let mut native = surface.to_native()?;
    native
        .as_object_mut()?
        .insert("$type".into(), serde_json::Value::from(surface.name()));
    serde_json::from_value(native).ok()
}

/// And back.
fn surface_config(config: &bevy_symbios_texture::TextureConfig) -> Option<SurfaceConfig> {
    let mut native = serde_json::to_value(config).ok()?;
    let name = native
        .as_object_mut()?
        .remove("$type")?
        .as_str()?
        .to_owned();
    SurfaceConfig::from_native(&name, native)
}

/// A `0..=1`-ish axis on a slider that steps in thousandths.
///
/// A thousandth is exactly what the wire format carries, so the slider cannot
/// land between two values a record can hold. What it shows is what would be
/// written.
pub fn axis(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    ui.add(
        egui::Slider::new(value, range)
            .text(name)
            .step_by(0.001)
            .fixed_decimals(3),
    )
    .changed()
}

/// A `-1..=1` axis.
pub fn signed(ui: &mut egui::Ui, name: &str, value: &mut f32) -> bool {
    axis(ui, name, value, -1.0..=1.0)
}

/// A shape axis over its exploration envelope.
///
/// The range comes from the engine's own [`explore_range`] over the axis's
/// default and conservative span, so the sliders and `sanitize` cannot
/// disagree about where an axis ends. Style axes — complexion, hair, outfit —
/// deliberately keep their classic sliders; the envelope is a shape idea.
///
/// [`explore_range`]: symbios_avatar::plan::explore_range
pub fn explored(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f32,
    default: f32,
    conservative: (f32, f32),
) -> bool {
    let (low, high) = symbios_avatar::plan::explore_range(default, conservative);
    axis(ui, name, value, low..=high)
}

/// What the plan actually produced, so the low tier is not edited blind.
///
/// An offset is a correction to a number somebody cannot see, which is a hard
/// thing to aim: "shoulder width +0.3" says nothing about how wide the
/// shoulders ended up. This prints the quantities the derivation hands the
/// cage, refreshed from the record on every draw.
///
/// **Two labels here are doing real work, and both name traps this crate has
/// fallen into more than once.** The radii are the CAGE's, and subdivision
/// pulls the rendered surface inside them — comparing one of these to a
/// measured body is the error that once cost a session, where a shoulder was
/// pushed out to clear a ribcage half again wider than the visible one. And the
/// fractions are of NOMINAL stature, not of the built body's height, because
/// a fraction of rendered height silently changes whenever anything moves the
/// head — which is how a band figure goes stale without a coefficient being
/// touched.
///
/// Costs nothing while the header is shut: egui only runs the body of an open
/// one, and the skeleton is rebuilt inside it rather than cached, so what is
/// shown cannot lag what is set.
pub fn derived(ui: &mut egui::Ui, record: &AvatarRecord) {
    egui::CollapsingHeader::new("derived").show(ui, |ui| {
        // How high an animal stands is said where it is measured on a living
        // one: a horse at the withers, a bird at the crown.
        let (stature, measure) = match &record.archetype {
            Archetype::Humanoid(params) => (params.height, "stature"),
            Archetype::Animal(params) => {
                let animal = params.animal();
                let at = if animal.bird.is_some() {
                    "crown"
                } else {
                    "withers"
                };
                (animal.tall, at)
            }
            Archetype::Unknown { .. } => {
                ui.small("nothing to derive from a body this build cannot read");
                return;
            }
        };
        let skeleton = record.skeleton();

        // **Nominal against built, because age put a wedge between them**
        // (symbios-avatar #167, #103). The settle takes its length out of the
        // trunk, so an old body stands shorter than the stature axis says
        // while every other readout here stays a fraction of the nominal
        // figure. One line said "nominal" and left the difference for somebody
        // to discover; now the panel shows both whenever they disagree.
        let built = skeleton
            .nodes
            .iter()
            .map(|node| node.position.y + node.radius)
            .fold(f32::MIN, f32::max);
        ui.small(format!("{measure:<12} {stature:.3} m nominal"));
        if measure == "stature" && (built - stature).abs() > 0.002 {
            ui.small(format!(
                "             {built:.3} m to the crown of the cage, {:+.1} cm",
                (built - stature) * 100.0
            ));
        }
        for (name, zone) in [
            ("pelvis", Zone::Pelvis),
            ("waist", Zone::Abdomen),
            ("chest", Zone::Chest),
            ("neck", Zone::Neck),
            ("head", Zone::Head),
        ] {
            // The first node of a zone, which is the same rule the engine's own
            // tests select by — a zone can hold several and picking a different
            // one would make this readout disagree with them.
            let Some(node) = skeleton.nodes.iter().find(|node| node.zone == zone) else {
                continue;
            };
            ui.small(format!(
                "{name:<8} r   {:5.1} cm   {:.4} of {measure}",
                node.radius * 100.0,
                node.radius / stature
            ));
        }

        // Spans off the root of each limb chain, never the widest joint of a
        // zone: on an A-posed arm the widest joint is the ELBOW, which is the
        // measurement error `the_default_body_stands_near_the_proportion_canon`
        // carries a paragraph about.
        if let Ok(rig) = Rig::from_skeleton(&skeleton) {
            for (name, limb) in [("shoulder", Limb::ForeLeft), ("hip", Limb::HindLeft)] {
                let Some(chain) = rig.limb_chain(limb) else {
                    continue;
                };
                let span = rig.joints[chain[0]].position.x.abs() * 2.0;
                ui.small(format!(
                    "{name:<8} span{:5.1} cm   {:.4} of {measure}",
                    span * 100.0,
                    span / stature
                ));
            }
        }

        ui.small("cage radii — the rendered surface sits inside these");
        ui.small(format!(
            "fractions are of nominal {measure}, not of rendered height"
        ));
    });
}

/// The record as JSON, out and back in.
fn wire(ui: &mut egui::Ui, editor: &mut RecordEditor) {
    egui::CollapsingHeader::new("record").show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button("copy").clicked() {
                ui.ctx().copy_text(editor.json.clone());
                editor.status = format!("copied {} bytes", editor.json.len());
            }
            if ui.button("load").clicked() {
                load(editor);
            }
            if ui.button("discard edits").clicked() {
                editor.json = to_json(&editor.record);
                editor.json_state = Json::Following;
                editor.status.clear();
            }
        });
        let box_changed = ui
            .add(
                egui::TextEdit::multiline(&mut editor.json)
                    .code_editor()
                    .desired_rows(8)
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if box_changed {
            // Once somebody has typed in here it is theirs. Refreshing it from
            // the record on the next edit would silently eat a pasted record,
            // which looks exactly like a load that does not work.
            editor.json_state = Json::Edited;
        }
        let size = editor.record.serialized_size().unwrap_or(0);
        ui.small(format!(
            "{size} bytes of {}",
            symbios_avatar::record::RECORD_BUDGET_BYTES
        ));
        if !editor.status.is_empty() {
            ui.small(editor.status.clone());
        }
    });
}

/// The look as a share code, out and back in.
///
/// A code carries a *look* and not a record — archetype, composites and
/// complexion, each axis quantised to a byte — so importing one keeps the name,
/// the seed and the locks of the record it lands in. That is the point of it:
/// a code is for passing a face between people, not for moving an avatar.
///
/// Deliberately **lossy and said so on screen**. Re-encoding a code is not a
/// round trip through the record, and somebody who imports a code and sees an
/// axis read 0.247 where their friend's read 0.250 should be able to find out
/// why without reading the source.
fn share(ui: &mut egui::Ui, editor: &mut RecordEditor) {
    egui::CollapsingHeader::new("share code").show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button("copy").clicked() {
                ui.ctx().copy_text(editor.code.clone());
                editor.status = format!("copied {}", editor.code);
            }
            if ui.button("import").clicked() {
                import(editor);
            }
            if ui.button("discard edits").clicked() {
                editor.code = editor.record.share_code();
                editor.code_state = Json::Following;
                editor.status.clear();
            }
        });
        let box_changed = ui
            .add(
                egui::TextEdit::singleline(&mut editor.code)
                    .code_editor()
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if box_changed {
            // Once somebody has pasted here it is theirs, exactly as the JSON
            // box works — refreshing it from the record on the next edit is
            // indistinguishable from an import that silently does nothing.
            editor.code_state = Json::Edited;
        }
        ui.small("a look, not a record: the name, seed and locks stay");
        ui.small("one byte an axis, so a code is lossy by design");
    });
}

/// Parses the share-code box into the record's look.
///
/// Applied to a copy and swapped in only once it has parsed, so a mistyped code
/// cannot leave a body half-replaced — `apply_share_code` writes the archetype
/// before it can discover the complexion is short.
fn import(editor: &mut RecordEditor) {
    let mut candidate = editor.record.clone();
    match candidate.apply_share_code(&editor.code) {
        Ok(()) => {
            editor.record = candidate;
            editor.code = editor.record.share_code();
            editor.code_state = Json::Following;
            editor.status = String::from("imported");
            editor.touched();
        }
        Err(error) => editor.status = format!("not a share code: {error}"),
    }
}

/// Parses the JSON box into the record.
fn load(editor: &mut RecordEditor) {
    match serde_json::from_str::<AvatarRecord>(&editor.json) {
        Ok(mut parsed) => {
            // Sanitised on the way in, exactly as a record off the network is:
            // the panel has no more right to trust a pasted record than a PDS
            // has.
            parsed.sanitize();
            editor.record = parsed;
            editor.json = to_json(&editor.record);
            editor.json_state = Json::Following;
            editor.status = String::from("loaded");
            editor.dirty = true;
            editor.still = Duration::ZERO;
        }
        Err(error) => editor.status = format!("not a record: {error}"),
    }
}

/// The record as the JSON a PDS would hold, indented to be read.
fn to_json(record: &AvatarRecord) -> String {
    serde_json::to_string_pretty(record).unwrap_or_else(|error| format!("// {error}"))
}

/// The triangle target a person is judged by: the engine's `TRIANGLES`, on the
/// WebGL2 tier.
///
/// **A copy, because the engine does not export it**: it lives in the
/// engine's `tests/budget.rs`, where the sweeps that hold every body under it
/// are. Re-read it when the engine moves it; it did last when people were made
/// anew (#68). An animal's are
/// [`ANIMAL_TRIANGLE_TARGET`] and [`MANY_HEADED_TRIANGLE_TARGET`].
pub const TRIANGLE_TARGET: usize = 25_450;

/// What an animal with one head and one tail may draw: a bird with all its
/// feathers, a bat with its wings, a beast with the horns, the wings and
/// whatever else it is born with or a fable gave it. The engine's own budget
/// test holds them to it, a copy for [`TRIANGLE_TARGET`]'s reason.
///
/// A beast born with nothing is held to 17,000 there. That is not said apart
/// here, because a creator may put on it what another is born with.
pub const ANIMAL_TRIANGLE_TARGET: usize = 27_000;

/// What an animal with five heads and nine tails may draw, the most a record
/// can ask for: see [`ANIMAL_TRIANGLE_TARGET`].
pub const MANY_HEADED_TRIANGLE_TARGET: usize = 55_000;

/// The triangle ceiling the body a record describes is built under: an
/// animal's by how many heads and tails it has, and [`TRIANGLE_TARGET`] for a
/// person and for an archetype this build does not know, which the engine
/// builds as its default person.
///
/// A bird has one head and one tail whatever its record says, because the
/// engine builds it with no more.
#[must_use]
pub fn triangle_ceiling(archetype: &Archetype) -> usize {
    match archetype {
        Archetype::Animal(params) => {
            let animal = params.animal();
            if animal.bird.is_none() && (animal.heads > 1 || animal.tails > 1) {
                MANY_HEADED_TRIANGLE_TARGET
            } else {
                ANIMAL_TRIANGLE_TARGET
            }
        }
        _ => TRIANGLE_TARGET,
    }
}

/// What the body costs, how long it took, and the one measurement worth a
/// button.
///
/// The triangles are read against the ceiling of the plan being edited
/// ([`triangle_ceiling`]); for the few frames between a change of archetype
/// and the build that answers it, the count is still the old body's.
fn readout(ui: &mut egui::Ui, editor: &mut RecordEditor, bodies: &Query<&AvatarBody>) {
    if let Some(body) = bodies.iter().next() {
        let budget = body.avatar.budget;
        ui.small(format!(
            "{} tris / {} · {} draws · {} KiB texture",
            budget.tris,
            triangle_ceiling(&editor.record.archetype),
            budget.meshes,
            budget.texture_bytes / 1024
        ));
    }
    if let Some((took, atlas)) = editor.last_build {
        let ms = took.as_secs_f32() * 1000.0;
        ui.small(format!(
            "rebuilt in {ms:.0} ms at atlas {atlas}{}",
            if editor.draft { " (draft)" } else { "" }
        ));
    }
    ui.small(format!(
        "panel {:.2} ms",
        editor.last_panel.as_secs_f32() * 1000.0
    ));

    ui.horizontal(|ui| {
        if ui.button("measure aperture").clicked() {
            editor.measuring = Measuring::Asked;
        }
        if editor.measuring == Measuring::Asked {
            ui.label("measuring, about two seconds…");
        }
    });
    if let Measuring::Done(lines) = &editor.measuring {
        for line in lines {
            ui.small(line);
        }
    }
}

/// The bare eye, three ways, each naming an owner.
///
/// Skin and lids is what a viewer sees; skin alone says what the face owns;
/// lids alone says what the lids own. Reading them together is what diagnosed
/// an eye whose lateral edge was owned by nothing and ran 97 degrees round the
/// side of the head.
///
/// About two seconds in release and half a minute in debug — a containment test
/// per sample per occluder — which is why it is a button and not a readout.
#[must_use]
pub fn measure_aperture(body: Option<&AvatarBody>) -> Vec<String> {
    let Some(body) = body else {
        return vec![String::from("no body to measure")];
    };
    let Some(eyes) = &body.avatar.parts.eyes else {
        return vec![String::from("this body has no eyes")];
    };
    let head = body.avatar.rig.joints[eyes.head].position;
    let skin = Some((&body.avatar.parts.body, head));
    let mut lines = vec![String::from("left eye        share   centre az   spans az")];
    for (what, aperture) in [
        ("skin and lids", eyes.left.aperture(skin, true)),
        ("skin alone", eyes.left.aperture(skin, false)),
        ("lids alone", eyes.left.aperture(None, true)),
    ] {
        lines.push(format!(
            "{what:<14} {:5.1}%     {:+6.1}   {:+6.1}..{:+.1}",
            aperture.share * 100.0,
            aperture.centre.0.to_degrees(),
            aperture.span.0.to_degrees(),
            aperture.span.1.to_degrees(),
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use symbios_avatar::LockSet;

    /// Every axis the panel writes, as a path and the value at it.
    ///
    /// Named rather than compared as a whole so a failure says which axis, and
    /// so adding an axis to the panel without adding it here is visible.
    fn axes(record: &AvatarRecord) -> Vec<(&'static str, f32)> {
        let mut out = match &record.archetype {
            Archetype::Humanoid(p) => vec![
                ("height", p.height),
                ("shoulder_width", p.shoulder_width),
                ("hip_width", p.hip_width),
                ("limb_length", p.limb_length),
                ("neck_length", p.neck_length),
                ("head_size", p.head_size),
                // These two were edited by the panel and covered by nothing for
                // as long as they existed (#9): a slider bound to the wrong
                // field of the pair would have passed this suite.
                ("head_breadth", p.head_breadth),
                ("face_length", p.face_length),
                ("extremity_size", p.extremity_size),
                ("chest_volume", p.chest_volume),
                ("chest_projection", p.chest_projection),
                ("chest_lift", p.chest_lift),
                ("chest_spacing", p.chest_spacing),
                ("chest_fullness", p.chest_fullness),
            ],
            // An animal's are held by its own panel's tests: `animal::tests`.
            _ => Vec::new(),
        };
        out.extend([
            // The high tier (symbios-avatar #162). `age` is not here: it is a
            // count of years, and `counts` covers it.
            ("femininity", record.composites.femininity),
            ("mass", record.composites.mass),
            ("body_fat", record.composites.body_fat),
            ("melanin", record.skin.melanin),
            ("undertone", record.skin.undertone),
            ("blush", record.skin.blush),
            ("freckles", record.skin.freckles),
            ("eye size", record.eyes.size),
            ("eye spacing", record.eyes.spacing),
            ("eye depth", record.eyes.depth),
            ("eye aperture", record.eyes.aperture),
            ("eye tilt", record.eyes.tilt),
            ("face style", record.face.style),
            ("face likeness", record.face.likeness),
            ("nose length", record.face.nose_length),
            ("brow height", record.face.brow_height),
            ("jaw", record.face.jaw),
            ("chin", record.face.chin),
            ("chin length", record.face.chin_length),
            ("cheekbones", record.face.cheekbones),
            ("cheeks", record.face.cheeks),
            ("nose", record.face.nose),
            ("nose width", record.face.nose_width),
            ("brow", record.face.brow),
            ("mouth", record.face.mouth),
            ("mouth width", record.face.mouth_width),
            ("ears", record.face.ears),
        ]);
        let named = |of: &str, what: &str| -> &'static str {
            Box::leak(format!("{of} {what}").into_boxed_str())
        };
        let mut colour = |of: &str, what: &str, colour: Option<[f32; 3]>| {
            for (channel, share) in ["red", "green", "blue"].iter().zip(colour.iter().flatten()) {
                out.push((named(of, &format!("{what} {channel}")), *share));
            }
        };
        // The outfit (symbios-avatar #354, #568, #591, #602): seven garments of a colour
        // and a second one if somebody chose it. Three have a length, and all but
        // the shoes sit tight or loose.
        let outfit = &record.outfit;
        let slots = [
            ("top", &outfit.top),
            ("over", &outfit.over),
            ("trousers", &outfit.trousers),
            ("shoes", &outfit.shoes),
            ("hands", &outfit.hands),
            ("neck", &outfit.neck),
            ("head", &outfit.head),
        ];
        for (name, garment) in slots {
            colour(name, "colour", Some(garment.colour));
            colour(name, "accent", garment.accent);
        }
        // What nobody is born with (#573): nine sliders a piece, its colours
        // and its glow where they are its own.
        for piece in &record.extras {
            colour(&piece.kind, "colour", piece.colour);
            colour(&piece.kind, "tip", piece.tip);
        }
        for piece in &record.extras {
            for slider in symbios_avatar::extras::Slider::ALL {
                out.push((named(&piece.kind, &format!("{slider:?}")), piece.at(slider)));
            }
            out.extend(piece.glow.map(|glow| (named(&piece.kind, "glow"), glow)));
        }
        for (name, garment) in slots {
            if ["top", "over", "trousers"].contains(&name) {
                out.push((named(name, "length"), garment.length));
            }
            if name != "shoes" {
                out.push((named(name, "fit"), garment.fit));
            }
            // A texture's own two axes, where a garment wears one. Its surface's
            // config rides the wire in ten-thousandths rather than thousandths,
            // so it is not an axis here; the whole-record equality in the round
            // trip below is what covers it.
            if let Some(texture) = &garment.texture {
                out.push((named(name, "tiles"), texture.scale));
                out.push((named(name, "turn"), texture.rotation));
            }
        }
        // **Five regions of the same shape, pushed rather than listed**
        // (symbios-avatar #202/#209). Hair used to be eight scalars on one
        // struct and they were written out one per line here; it is now five
        // tresses of four cut axes, three colours of three channels and a paint
        // density, plus the region's own shape axes — a hundred and ten numbers,
        // and a hand-written list of a hundred and ten is a list with something
        // missing from it. The list this replaced was already one short: the
        // panel wrote `hair.locks` through `counts` and every colour the record
        // carried was invisible to this test.
        for (name, tress) in hair_axes_of(record) {
            out.push((name, tress));
        }
        out
    }

    /// Every hair number the panel writes, region by region.
    ///
    /// The names are leaked deliberately: this is a test helper building a list
    /// of `&'static str` for a suite that runs once, and threading a lifetime
    /// through it to save a few dozen bytes would be the tail wagging the dog.
    fn hair_axes_of(record: &AvatarRecord) -> Vec<(&'static str, f32)> {
        let mut out = Vec::new();
        let hair = &record.hair;
        {
            let mut region = |name: &str,
                              cut: symbios_avatar::Cut,
                              roots: [f32; 3],
                              tips: [f32; 3],
                              paint: symbios_avatar::Paint| {
                let at = |what: &str| -> &'static str {
                    Box::leak(format!("hair {name} {what}").into_boxed_str())
                };
                out.push((at("length"), cut.length));
                out.push((at("thickness"), cut.thickness));
                out.push((at("density"), cut.density));
                out.push((at("droop"), cut.droop));
                for (channel, at) in ["r", "g", "b"].into_iter().enumerate() {
                    out.push((
                        Box::leak(format!("hair {name} roots {at}").into_boxed_str()),
                        roots[channel],
                    ));
                    out.push((
                        Box::leak(format!("hair {name} tips {at}").into_boxed_str()),
                        tips[channel],
                    ));
                    out.push((
                        Box::leak(format!("hair {name} paint {at}").into_boxed_str()),
                        paint.colour[channel],
                    ));
                }
                out.push((at("painted"), paint.density));
            };
            region(
                "scalp",
                hair.scalp.cut,
                hair.scalp.roots,
                hair.scalp.tips,
                hair.scalp.skin,
            );
            region(
                "brows",
                hair.brows.cut,
                hair.brows.roots,
                hair.brows.tips,
                hair.brows.skin,
            );
            region(
                "moustache",
                hair.moustache.cut,
                hair.moustache.roots,
                hair.moustache.tips,
                hair.moustache.skin,
            );
            region(
                "chin",
                hair.chin.cut,
                hair.chin.roots,
                hair.chin.tips,
                hair.chin.skin,
            );
            region(
                "flanks",
                hair.flanks.cut,
                hair.flanks.roots,
                hair.flanks.tips,
                hair.flanks.skin,
            );
            // The closure borrowed `out`; the block it lives in ends here so the
            // pushes below can have it back.
        }
        // Where each region grows, which the panel edits beside what grows there.
        out.push(("hair scalp line", hair.regions.scalp.line));
        out.push(("hair scalp temples", hair.regions.scalp.temples));
        out.push(("hair scalp nape", hair.regions.scalp.nape));
        out.push(("hair brows rise", hair.regions.brows.rise));
        out.push(("hair brows apart", hair.regions.brows.apart));
        out.push(("hair brows reach", hair.regions.brows.reach));
        out.push(("hair brows arch", hair.regions.brows.arch));
        out.push(("hair moustache width", hair.regions.moustache.width));
        out.push(("hair moustache drop", hair.regions.moustache.drop));
        out.push(("hair chin width", hair.regions.chin.width));
        out.push(("hair chin under", hair.regions.chin.under));
        out.push(("hair chin rise", hair.regions.chin.rise));
        out.push(("hair flanks cheek", hair.regions.flanks.cheek));
        out.push(("hair flanks under", hair.regions.flanks.under));
        out.push(("hair flanks sideburn", hair.regions.flanks.sideburn));
        out
    }

    /// Every whole-number control the panel writes.
    ///
    /// Kept apart from [`axes`] rather than cast into it, because a count is a
    /// different kind of thing: it has no thousandth to land on, and the
    /// question asked of it is whether it survives the wire as the integer it
    /// is. Casting them to `f32` to share one list is what the panel is for
    /// NOT doing — a slider showing 11.5 locks or 40.5 years shows a record
    /// nobody can hold.
    fn counts(record: &AvatarRecord) -> Vec<(&'static str, u32)> {
        // **One entry, and it used to be two.** `hair.locks` was the other, and
        // it went with the sculpted shell whose rim it cut into (symbios-avatar
        // #202): a head of hair is five regions of locks now and nothing about
        // it is a whole number a person sets.
        vec![("age", record.composites.age)]
    }

    /// The hair half of [`fiddled`], which is two thirds of the record's axes.
    ///
    /// Its own function because five regions of fourteen numbers plus fifteen
    /// region shapes is longer than the whole of the rest of the record put
    /// together — and because a list this long is the one most worth reading on
    /// its own when the coverage count moves.
    fn fiddle_hair(record: &mut AvatarRecord) {
        // Every region, every axis, and nowhere a thousandth lands. The five
        // are given DIFFERENT numbers rather than one value each, because a
        // panel that wrote a scalp's cut into a chin's would pass a test that
        // fiddled them all the same way.
        //
        // Negative on the signed ones, because the half of an axis the panel
        // could not reach is exactly the half a test that never set them could
        // not catch (#9) — and the region shapes below are all signed.
        for (at, tress) in [0.717_17_f32, 0.282_82, 0.454_54, 0.616_16, 0.838_38]
            .into_iter()
            .zip([
                &mut record.hair.scalp.cut,
                &mut record.hair.brows.cut,
                &mut record.hair.moustache.cut,
                &mut record.hair.chin.cut,
                &mut record.hair.flanks.cut,
            ])
        {
            tress.length = at;
            tress.thickness = at * 0.7 + 0.070_70;
            tress.density = at * 0.5 + 0.131_31;
            tress.droop = at * 0.3 + 0.212_12;
        }
        for (at, tress) in [0.070_70_f32, 0.191_91, 0.313_13, 0.434_34, 0.555_55]
            .into_iter()
            .zip([
                (
                    &mut record.hair.scalp.roots,
                    &mut record.hair.scalp.tips,
                    &mut record.hair.scalp.skin,
                ),
                (
                    &mut record.hair.brows.roots,
                    &mut record.hair.brows.tips,
                    &mut record.hair.brows.skin,
                ),
                (
                    &mut record.hair.moustache.roots,
                    &mut record.hair.moustache.tips,
                    &mut record.hair.moustache.skin,
                ),
                (
                    &mut record.hair.chin.roots,
                    &mut record.hair.chin.tips,
                    &mut record.hair.chin.skin,
                ),
                (
                    &mut record.hair.flanks.roots,
                    &mut record.hair.flanks.tips,
                    &mut record.hair.flanks.skin,
                ),
            ])
        {
            let (roots, tips, paint) = tress;
            *roots = [at, at + 0.010_10, at + 0.020_20];
            *tips = [at + 0.030_30, at + 0.040_40, at + 0.050_50];
            paint.density = at + 0.060_60;
            paint.colour = [at + 0.070_70, at + 0.080_80, at + 0.090_90];
        }
        record.hair.regions.scalp.line = -0.282_82;
        record.hair.regions.scalp.temples = 0.454_54;
        record.hair.regions.scalp.nape = -0.616_16;
        record.hair.regions.brows.rise = -0.121_21;
        record.hair.regions.brows.apart = 0.232_32;
        record.hair.regions.brows.reach = -0.343_43;
        record.hair.regions.brows.arch = 0.454_54;
        record.hair.regions.moustache.width = -0.565_65;
        record.hair.regions.moustache.drop = 0.676_76;
        record.hair.regions.chin.width = -0.787_87;
        record.hair.regions.chin.under = 0.898_98;
        record.hair.regions.chin.rise = -0.909_09;
        record.hair.regions.flanks.cheek = 0.101_01;
        record.hair.regions.flanks.under = -0.212_12;
        record.hair.regions.flanks.sideburn = 0.323_23;
    }

    /// A record with every axis dragged somewhere a slider can put it and
    /// nowhere a thousandth lands.
    fn fiddled() -> AvatarRecord {
        let mut record = AvatarRecord::new("Fiddled", Archetype::default());
        if let Archetype::Humanoid(params) = &mut record.archetype {
            params.height = 1.812_34;
            params.shoulder_width = 0.876_54;
            params.hip_width = -0.098_76;
            params.limb_length = 0.345_67;
            params.neck_length = -0.765_43;
            params.head_size = 0.111_11;
            params.head_breadth = 0.654_32;
            params.face_length = -0.543_21;
            params.extremity_size = -0.999_99;
            params.chest_volume = 0.234_56;
            params.chest_projection = -0.876_54;
            params.chest_lift = 0.432_10;
            params.chest_spacing = -0.567_89;
            params.chest_fullness = 0.678_90;
        }
        record.composites.femininity = 0.371_53;
        record.composites.mass = -0.628_47;
        record.composites.body_fat = 0.317_29;
        record.composites.age = 53;
        record.skin.melanin = 0.456_78;
        record.skin.undertone = -0.333_33;
        record.skin.blush = 0.777_77;
        record.skin.freckles = 0.123_45;
        record.eyes.size = 0.543_21;
        record.eyes.spacing = -0.246_81;
        record.eyes.depth = 0.135_79;
        record.eyes.aperture = 0.864_20;
        record.eyes.tilt = -0.753_19;
        record.face.style = -0.319_64;
        record.face.likeness = 1.234_56;
        record.face.nose_length = 2.618_03;
        record.face.brow_height = -1.442_25;
        record.face.jaw = 1.732_05;
        record.face.chin = -2.236_07;
        record.face.chin_length = 0.577_21;
        record.face.cheekbones = -0.915_97;
        record.face.cheeks = 1.202_06;
        record.face.nose = 0.192_83;
        record.face.nose_width = 0.418_27;
        record.face.brow = 0.746_51;
        record.face.mouth = 0.303_03;
        record.face.mouth_width = 0.572_91;
        record.face.ears = 0.606_06;
        fiddle_hair(&mut record);
        record.outfit.top.colour = [0.151_51, 0.626_26, 0.373_73];
        record.outfit.top.length = 0.848_48;
        record.outfit.top.accent = Some([0.717_17, 0.161_80, 0.313_13]);
        record.outfit.over.colour = [0.262_62, 0.838_38, 0.515_15];
        record.outfit.over.length = 0.393_93;
        record.outfit.shoes.colour = [0.727_27, 0.181_81, 0.949_49];
        record.outfit.trousers.colour = [0.919_19, 0.050_50, 0.444_44];
        record.outfit.trousers.length = 0.666_66;
        record.outfit.hands.style = "gloves".to_owned();
        record.outfit.hands.colour = [0.363_63, 0.111_11, 0.777_77];
        record.outfit.neck.style = "scarf".to_owned();
        record.outfit.neck.colour = [0.141_41, 0.888_88, 0.323_23];
        record.outfit.head.style = "felt".to_owned();
        record.outfit.head.colour = [0.565_65, 0.232_32, 0.898_98];
        let outfit = &mut record.outfit;
        for (garment, fit) in [
            (&mut outfit.top, 0.434_34),
            (&mut outfit.over, -0.565_65),
            (&mut outfit.trousers, 0.989_89),
            (&mut outfit.hands, -0.121_21),
            (&mut outfit.neck, 0.232_32),
            (&mut outfit.head, 0.343_43),
        ] {
            garment.fit = fit;
        }
        record.outfit.top.texture = Some(GarmentTexture {
            surface: SurfaceConfig::named("Fabric").expect("Fabric is a surface"),
            scale: 3.333_33,
            rotation: 12.345_67,
        });
        let mut horns = symbios_avatar::Extra::new("horns", "devil");
        for (at, slider) in (0u8..).zip(symbios_avatar::extras::Slider::ALL) {
            *horns.at_mut(slider) = 0.123_45 * f32::from(at) - 0.543_21;
        }
        horns.colour = Some([0.414_14, 0.090_90, 0.131_31]);
        horns.tip = Some([0.979_79, 0.858_58, 0.636_36]);
        horns.glow = Some(0.252_52);
        record.extras = vec![horns];
        record
    }

    #[test]
    fn every_axis_the_panel_writes_survives_the_wire_exactly() {
        // The whole reason the panel sanitises on every edit rather than
        // showing the raw slider value. The wire format is scaled integers in
        // thousandths and has no floats at all, so a panel reading 0.456_78 is
        // showing a number no record can hold — and the body somebody rebuilds
        // from the emitted record is not the body that was judged.
        //
        // Bit-exact, not near: a tolerance here would hide exactly the drift
        // this is looking for.
        let mut editor = RecordEditor::new(fiddled());
        editor.touched();

        let json = to_json(&editor.record);
        let mut back: AvatarRecord = serde_json::from_str(&json).expect("its own JSON parses");
        back.sanitize();

        for ((name, before), (_, after)) in axes(&editor.record).iter().zip(axes(&back)) {
            assert_eq!(
                before.to_bits(),
                after.to_bits(),
                "{name} went out as {before} and came back as {after}"
            );
        }
        for ((name, before), (_, after)) in counts(&editor.record).iter().zip(counts(&back)) {
            assert_eq!(
                *before, after,
                "{name} went out as {before} and came back as {after}"
            );
        }
        assert_eq!(
            editor.record, back,
            "the record did not survive its own JSON"
        );
    }

    #[test]
    fn the_coverage_list_names_every_axis_a_record_carries() {
        // A ratchet on the list above, not on the panel. What these tests can
        // check is that every axis survives the wire and lands on a thousandth;
        // what they cannot check is that a slider is bound to the field its
        // label names, because nothing here drives the UI. So the failure mode
        // they DO have is an axis quietly missing from the list — which is how
        // `head_breadth`, `face_length`, `nose_width` and `mouth_width` went
        // four axes uncovered from the day they were added (#9).
        //
        // Counting is the cheapest guard that survives the next addition: add a
        // field to the record, and this fails until somebody has decided
        // whether the panel writes it.
        //
        // **40 → 38** (symbios-avatar #164): `build` and `muscle` retired into
        // the `mass` and `bodyFat` composites, which the panel already carries.
        // This is the guard doing its job in the removal direction — the count
        // fell and somebody had to decide the two sliders were gone rather than
        // missing.
        //
        // **38 → 116, and 2 → 1** (symbios-avatar #202/#209). Hair stopped being
        // eight scalars describing one sculpted shell and became five follicle
        // regions of two layers each: four cut axes, three colours of three
        // channels, a paint density and the region's own shape axes, times five.
        // Seven axes left and seventy-eight arrived. The whole-number count fell
        // with `hair.locks`, which cut the rim of the shell into wedges and has
        // nothing to cut any more.
        //
        // **116 -> 115** (symbios-avatar #212): `skin.stubble` came off the
        // record. It is the removal direction again, and the third time this
        // guard has caught one — the axis had been dead since the painted hair
        // layer replaced what it drew, and the slider that wrote it went on
        // being drawn.
        //
        // **115 -> 118** (symbios-avatar #273): the chest's three. The
        // addition direction, and the guard caught it the way it is meant to —
        // the sliders were written and this said so before anything shipped
        // with a record axis no panel could reach.
        //
        // **118 -> 120** (symbios-avatar #289): `chestSpacing` and
        // `chestFullness`, milestone #9's last two. The addition direction
        // again, and it is the standing arrangement rather than a catch this
        // time — every engine record-schema change carries an editor slice by
        // default, so the count and the sliders moved together.
        //
        // **120 -> 126** (symbios-avatar #354): the outfit's four hue and
        // shade axes became two garments of an sRGB colour and a length, eight
        // axes, and a garment wearing a texture carries two more — its tiles
        // and its turn — which `fiddled` gives the top.
        //
        // **126 -> 162** (#68, for the engine's new people): ten more on a face
        // and its eyes, two more garments' worth and a second colour, seven;
        // and what is worn by nobody by birth, sixteen for a piece with colours
        // and a glow of its own, whose nine sliders the engine's catalogue
        // names. Three of the outfit's belong to the accent `fiddled` chose.
        //
        // **162 -> 173** (symbios-avatar #591): what is on the hands and round the
        // neck, a colour each, and how tight the five garments sit that are no
        // shoes.
        //
        // **173 -> 177** (symbios-avatar #602): what is on the head, a colour and
        // a size.
        let record = fiddled();
        let listed = axes(&record).len();
        assert_eq!(
            listed, 177,
            "the panel's coverage list names {listed} axes; if a record field \
             was added or removed, add it to `axes` and `fiddled` and correct \
             this count"
        );
        assert_eq!(counts(&record).len(), 1, "and the same for whole numbers");
    }

    #[test]
    fn a_slider_never_shows_a_value_the_wire_cannot_carry() {
        // The other half: sanitising has to reach every axis the panel writes.
        // An axis added to the panel and forgotten in some sanitize() would
        // pass the round trip above only if serialisation happened to round the
        // same way, so this asserts the value is *on* a thousandth.
        let mut editor = RecordEditor::new(fiddled());
        editor.touched();
        for (name, value) in axes(&editor.record) {
            let thousandths = value * 1000.0;
            assert!(
                (thousandths - thousandths.round()).abs() < 1e-3,
                "{name} shows {value}, which is not a thousandth"
            );
        }
    }

    #[test]
    fn a_share_code_moves_a_look_and_leaves_the_identity_alone() {
        // What a code is for: passing a face between people. The name, the seed
        // and the locks belong to the record it lands in, not to the code.
        let source = RecordEditor::new(fiddled());
        let code = source.code.clone();

        let mut target = RecordEditor::new(AvatarRecord::new("Mine", Archetype::default()));
        target.record.seed = 4321;
        target.record.locks = LockSet::NONE.with(Category::Hair);
        target.code = code;
        import(&mut target);

        assert_eq!(target.status, "imported");
        assert_eq!(target.record.name, "Mine", "the name stayed");
        assert_eq!(target.record.seed, 4321, "and the seed");
        assert_eq!(target.record.locks, LockSet::NONE.with(Category::Hair));

        // The look travelled. Codes are one byte an axis, so this is a
        // tolerance and the engine's own tests say the same.
        let (Archetype::Humanoid(from), Archetype::Humanoid(to)) =
            (&source.record.archetype, &target.record.archetype)
        else {
            panic!("archetype changed");
        };
        assert!((from.height - to.height).abs() < 0.002);
        assert!(
            (source.record.composites.femininity - target.record.composites.femininity).abs()
                < 0.03
        );
        assert!((source.record.skin.melanin - target.record.skin.melanin).abs() < 0.01);

        // And the box went back to following, so it now shows the code for the
        // body actually on screen rather than the one that was pasted.
        assert_eq!(target.code_state, Json::Following);
        assert_eq!(target.code, target.record.share_code());
    }

    #[test]
    fn a_mistyped_share_code_changes_nothing_at_all() {
        // `apply_share_code` writes the archetype before it can discover the
        // payload is short, so importing in place would leave a body half
        // replaced. This is why `import` works on a copy.
        let mut editor = RecordEditor::new(fiddled());
        let before = editor.record.clone();
        editor.code = String::from("PPPPP-PPPPP-PPPPP");
        import(&mut editor);

        assert!(
            editor.status.starts_with("not a share code"),
            "status was {}",
            editor.status
        );
        assert_eq!(editor.record, before, "a refused code moved something");
    }

    #[test]
    fn the_share_code_box_stops_following_once_it_is_typed_in() {
        let mut editor = RecordEditor::new(fiddled());
        editor.code_state = Json::Edited;
        editor.code = String::from("someone else's code");
        editor.record.name = String::from("Renamed");
        editor.restate();
        assert_eq!(
            editor.code, "someone else's code",
            "restating ate a pasted code"
        );
    }

    #[test]
    fn loading_a_record_replaces_the_one_being_edited() {
        let mut editor = RecordEditor::new(AvatarRecord::new("Before", Archetype::default()));
        let other = fiddled().named("After");
        editor.json = to_json(&other);
        load(&mut editor);

        assert_eq!(editor.record.name, "After");
        assert!(editor.dirty, "a loaded record did not ask for a rebuild");
        assert_eq!(editor.json_state, Json::Following);
        let mut sanitised = other;
        sanitised.sanitize();
        assert_eq!(editor.record, sanitised);
    }

    #[test]
    fn a_record_that_is_not_a_record_says_so_and_changes_nothing() {
        let mut editor = RecordEditor::new(AvatarRecord::new("Kept", Archetype::default()));
        editor.json = String::from("{ this is not JSON");
        load(&mut editor);
        assert_eq!(editor.record.name, "Kept");
        assert!(editor.status.starts_with("not a record"));
    }

    #[test]
    fn the_json_box_stops_following_once_it_is_typed_in() {
        // Refreshing a box somebody has pasted into is how a working load looks
        // broken: the paste vanishes on the next slider drag.
        let mut editor = RecordEditor::new(AvatarRecord::new("Viewed", Archetype::default()));
        editor.json_state = Json::Edited;
        let pasted = editor.json.clone();
        editor.record.face.nose = 0.9;
        editor.touched();
        assert_eq!(editor.json, pasted, "an edited box was overwritten");
    }

    #[test]
    fn a_re_roll_leaves_locked_categories_alone() {
        let mut editor = RecordEditor::new(AvatarRecord::new("Viewed", Archetype::default()));
        editor.record.locks = LockSet::NONE.with(Category::Stature);
        editor.reroll(11);
        let held = match editor.record.archetype {
            Archetype::Humanoid(params) => params.height,
            _ => unreachable!("a humanoid was asked for"),
        };
        editor.reroll(12);
        let still = match editor.record.archetype {
            Archetype::Humanoid(params) => params.height,
            _ => unreachable!("a humanoid was asked for"),
        };
        // Bit-exact on purpose. A lock is a promise that a value did not
        // change, and a tolerance would let it drift a thousandth a re-roll.
        assert_eq!(
            held.to_bits(),
            still.to_bits(),
            "a locked stature was re-rolled: {held} became {still}"
        );
    }

    /// The wire names a region's picker rows offer, sorted. A macro because the
    /// styles are five types and this crate names serde only through
    /// `serde_json`.
    macro_rules! offered {
        ($rows:expr) => {{
            let mut names: Vec<String> = $rows
                .iter()
                .flat_map(|(_, choices)| choices.iter())
                .map(|(_, style)| {
                    serde_json::to_value(style).expect("a style serialises")["name"]
                        .as_str()
                        .expect("a style is tagged by name")
                        .to_owned()
                })
                .collect();
            names.sort();
            names
        }};
    }

    #[test]
    fn every_style_the_engine_names_has_a_picker() {
        // #48, and the standing rule that every engine schema change carries an
        // editor slice: a name missing here is a style nobody can pick, which
        // reads exactly like one that does not exist. Held to the engine's own
        // NAMES - every name it writes - so the next one it adds fails this
        // until a row offers it, and once.
        use symbios_avatar::{BrowStyle, ChinStyle, FlankStyle, MoustacheStyle, ScalpStyle};
        let expect = |names: &[&str]| {
            let mut names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
            names.sort();
            names
        };
        assert_eq!(offered!(SCALP_STYLES), expect(ScalpStyle::NAMES));
        assert_eq!(offered!(BROW_STYLES), expect(BrowStyle::NAMES));
        assert_eq!(offered!(MOUSTACHE_STYLES), expect(MoustacheStyle::NAMES));
        assert_eq!(offered!(CHIN_STYLES), expect(ChinStyle::NAMES));
        assert_eq!(offered!(FLANK_STYLES), expect(FlankStyle::NAMES));
    }

    /// The labels one frame of the record's sections shows, read through
    /// AccessKit - what a person using the panel is offered.
    pub(super) fn offered(record: &mut AvatarRecord) -> Vec<String> {
        labels(|ui| {
            skin_axes(ui, record);
            coat_axes(ui, record);
            eye_axes(ui, record);
            face_axes(ui, record);
            hair_axes(ui, record);
            outfit_axes(ui, record);
            extra_axes(ui, record);
        })
    }

    /// One headless frame of `draw`, its texture delta dropped as applied.
    ///
    /// egui 0.36 debug-asserts that a dropped `TexturesDelta` was handed to a
    /// renderer - the font atlas rides the first frame's - and a headless test
    /// has no renderer to hand it to, so it says it means to drop it.
    pub(super) fn headless_frame(
        ctx: &egui::Context,
        input: egui::RawInput,
        draw: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(input, draw);
        output.textures_delta.clear();
        output
    }

    /// The text one frame of `draw` shows, read through AccessKit.
    pub(super) fn labels(draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let output = headless_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            draw,
        );
        let update = output
            .platform_output
            .accesskit_update
            .expect("AccessKit is on");
        update
            .nodes
            .iter()
            // A button's text is its label; a plain label's is its value.
            .filter_map(|(_, node)| node.label().or_else(|| node.value()).map(str::to_owned))
            .collect()
    }

    /// Something a frame of a panel shows: what it is, what it says, and where.
    #[derive(Clone)]
    pub(super) struct Seen {
        id: egui::accesskit::NodeId,
        role: egui::accesskit::Role,
        by: Vec<egui::accesskit::NodeId>,
        pub(super) text: String,
        pub(super) rect: egui::Rect,
    }

    /// Frames of a part of the panel, its sections unfolded, and a hand that clicks
    /// and picks on it.
    pub(super) struct Page<S> {
        ctx: egui::Context,
        /// What the panel is about.
        pub(super) on: S,
        draw: fn(&mut egui::Ui, &mut S) -> bool,
    }

    impl<S> Page<S> {
        pub(super) fn new(on: S, draw: fn(&mut egui::Ui, &mut S) -> bool) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            // What opens, opens at once.
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let mut page = Self { ctx, on, draw };
            // `Memory::set_everything_is_visible` would open the menus too.
            for name in [
                "coat", "plumage", "scales", "skin", "shell", "extras", "outfit", "top",
            ] {
                let head = page
                    .seen()
                    .into_iter()
                    .find(|one| one.role == egui::accesskit::Role::Button && one.text == name);
                if let Some(head) = head {
                    page.click_at(head.rect.center());
                }
            }
            page
        }

        /// One frame: what stands on it, and whether the panel says it changed
        /// anything.
        pub(super) fn frame(&mut self, events: Vec<egui::Event>) -> (Vec<Seen>, bool) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 3000.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let (mut changed, on, draw) = (false, &mut self.on, self.draw);
            let output = headless_frame(&self.ctx, input, |ui| changed |= draw(ui, on));
            let update = output.platform_output.accesskit_update;
            let nodes = update.expect("AccessKit is on").nodes;
            let shown = nodes.iter().filter_map(|(id, node)| {
                let at = node.bounds()?;
                Some(Seen {
                    id: *id,
                    role: node.role(),
                    by: node.labelled_by().to_vec(),
                    text: node.label().or(node.value())?.to_owned(),
                    rect: egui::Rect::from_min_max(centre(at.x0, at.y0), centre(at.x1, at.y1)),
                })
            });
            (shown.collect(), changed)
        }

        /// What stands on it once it has settled.
        pub(super) fn seen(&mut self) -> Vec<Seen> {
            self.frame(Vec::new());
            self.frame(Vec::new()).0
        }

        pub(super) fn labels(&mut self) -> Vec<String> {
            self.seen().into_iter().map(|one| one.text).collect()
        }

        pub(super) fn shows(&mut self, label: &str) -> bool {
            self.seen().iter().any(|one| one.text == label)
        }

        fn click_at(&mut self, at: egui::Pos2) -> bool {
            self.frame(vec![egui::Event::PointerMoved(at), press(at, true)]);
            self.frame(vec![press(at, false)]).1
        }

        /// Clicks the topmost thing of this name. Whether that changed anything.
        pub(super) fn click(&mut self, label: &str) -> bool {
            let shown = self.seen();
            let at = shown
                .iter()
                .filter(|one| one.text == label)
                .map(|one| one.rect.center())
                .min_by(|a, b| a.y.total_cmp(&b.y));
            let at = at.unwrap_or_else(|| {
                let all: Vec<_> = shown.iter().map(|one| &one.text).collect();
                panic!("no {label}: {all:?}")
            });
            self.click_at(at)
        }

        /// The menu with this label beside it, if there is one.
        pub(super) fn menu(&mut self, label: &str) -> Option<Seen> {
            let shown = self.seen();
            let is_it = |id: &_| shown.iter().any(|one| one.id == *id && one.text == label);
            let menu = shown.iter().find(|one| {
                one.role == egui::accesskit::Role::ComboBox && one.by.iter().any(is_it)
            });
            menu.cloned()
        }

        /// Opens that menu: what came to stand on the page.
        pub(super) fn open(&mut self, label: &str) -> Vec<Seen> {
            let menu = self
                .menu(label)
                .unwrap_or_else(|| panic!("no menu {label}"));
            let before: Vec<_> = self.seen().iter().map(|one| one.id).collect();
            assert!(
                !self.click_at(menu.rect.center()),
                "opening {label} changed"
            );
            let mut all = self.seen();
            all.retain(|one| !before.contains(&one.id));
            all
        }

        fn shut(&mut self) {
            self.frame(vec![key(egui::Key::Escape, true, egui::Modifiers::NONE)]);
        }

        /// Whether that menu offers a line or a group of this name.
        pub(super) fn offers(&mut self, menu: &str, line: &str) -> bool {
            let found = self.open(menu).iter().any(|one| one.text == line);
            self.shut();
            found
        }

        /// Picks a line of that menu, as a screen reader does, wherever in it the
        /// line stands. Whether that changed anything.
        pub(super) fn pick(&mut self, menu: &str, line: &str) -> bool {
            use egui::accesskit::{Action, ActionRequest, TreeId};
            let lines = self.open(menu);
            let target = lines
                .iter()
                .find(|one| one.text == line && one.role == egui::accesskit::Role::Button)
                .map(|one| one.id);
            let target_node = target.unwrap_or_else(|| {
                let all: Vec<_> = lines.iter().map(|one| &one.text).collect();
                panic!("no {line} in {menu}: {all:?}")
            });
            let click = egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node,
                data: None,
            });
            let changed = self.frame(vec![click]).1;
            self.shut();
            changed
        }
    }

    /// A long menu does not grow past its height, opens at the line that is picked,
    /// and a click on another picks that one and shuts it.
    #[test]
    fn a_long_menu_opens_where_it_is_picked() {
        let name = |at: usize| format!("line {at}");
        let mut page = Page::new(45usize, |ui, on| {
            let names: Vec<_> = (0..60).map(|at| format!("line {at}")).collect();
            let lines = names.iter().zip(0..).map(|(name, at)| (name.as_str(), at));
            let own = *on;
            let picked = choice(ui, "which", "", vec![("", lines.collect())], |at| {
                *at == own
            });
            picked.inspect(|&at| *on = at).is_some()
        });
        let menu = page.menu("which").expect("a menu");
        assert_eq!(menu.text, name(45));
        // It settles its scrolling over some frames.
        page.open("which");
        (0..40).for_each(|_| drop(page.frame(Vec::new())));
        let lines = page.seen();
        let at = |at: usize| {
            let line = |one: &&Seen| one.text == name(at) && one.role != menu.role;
            lines.iter().find(line).expect("a line").rect
        };
        let shown =
            |rect: egui::Rect| rect.top() > menu.rect.bottom() - 1.0 && rect.bottom() < 480.0;
        assert!(shown(at(45)), "{:?}", at(45));
        assert!(!shown(at(0)), "{:?}", at(0));
        assert!(page.click_at(at(44).center()));
        assert_eq!(page.on, 44);
        (0..20).for_each(|_| drop(page.frame(Vec::new())));
        assert!(!page.shows(&name(0)), "it stays open");
    }

    /// The quick picks of a colour are in a menu, each by its name, and one picked
    /// is worn; what a garment is and how far it runs are menus too.
    #[test]
    fn an_outfit_is_picked_from_menus() {
        let person = AvatarRecord::new("Dressed", Archetype::default());
        let mut page = Page::new(person, outfit_axes);
        for style in dress::TOPS {
            assert!(page.offers("style", style), "no {style}");
        }
        assert!(page.offers("style", "feasts, other times and places"));
        assert!(page.pick("style", "sweater"));
        assert_eq!(page.on.outfit.top.style, "sweater");
        assert!(page.pick("cut", "elbow"));
        assert!((page.on.outfit.top.length - 0.5).abs() < 1e-6);
        page.on.outfit.top.length = 0.61;
        assert_eq!(page.menu("cut").expect("a menu").text, "in between");
        let shown = page.seen();
        let menu = shown.iter().find(|one| one.text == "presets");
        assert!(!page.click_at(menu.expect("a menu").rect.center()));
        assert!(page.click("grey 1.00"));
        let colour = page.on.outfit.top.colour;
        assert!(colour.iter().all(|c| (c - 1.0).abs() < 1e-6), "{colour:?}");
    }

    /// Whatever the engine has for a head is in the menu of its own, and a hat that
    /// a crown keeps off says so.
    #[test]
    fn a_hat_is_picked_from_its_own_menu() {
        let person = AvatarRecord::new("Hatted", Archetype::default());
        let mut page = Page::new(person, |ui: &mut egui::Ui, record: &mut AvatarRecord| {
            let unseen = hat_unseen(&record.extras);
            let changed = garment(
                ui,
                "head",
                &mut record.outfit.head,
                &dress::HEADS,
                None,
                true,
            );
            unseen.map(|why| ui.small(why));
            changed
        });
        for style in dress::HEADS {
            assert!(page.offers("style", style), "no {style}");
        }
        assert!(
            !page.shows("tight to baggy"),
            "nothing to size on a bare head"
        );
        assert!(page.pick("style", "beret"));
        assert_eq!(page.on.outfit.head.style, "beret");
        assert!(page.shows("tight to baggy"));
        assert!(hat_unseen(&page.on.extras).is_none());
        for (kind, style) in [("crown", ""), ("flames", "")] {
            page.on.extras = vec![symbios_avatar::Extra::new(kind, style)];
            let why = hat_unseen(&page.on.extras).expect("a reason");
            assert!(page.shows(why), "{why}");
        }
    }

    #[test]
    fn throwing_the_marks_again_visits_every_layout_before_one_repeats() {
        let mut seen = vec![false; 1 << 16];
        let mut marks = 0u16;
        for _ in 0..1 << 16 {
            assert!(!seen[usize::from(marks)], "marks {marks} came round early");
            seen[usize::from(marks)] = true;
            marks = next_marks(marks);
        }
        assert_eq!(marks, 0, "and the cycle closes");
    }

    /// Drive [`identity`] for `frames` frames with the input `input` makes of
    /// the frame's number and the centre of the seed's text field (found on
    /// the first frame through AccessKit, by the seed it shows), returning
    /// whether any frame noted the record.
    fn type_into_seed(
        record: &mut AvatarRecord,
        frames: usize,
        input: impl Fn(usize, Fields) -> Vec<egui::Event>,
    ) -> bool {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut field = None;
        let mut noted_any = false;
        for frame in 0..frames {
            let events = field.map(|at| input(frame, at)).unwrap_or_default();
            let shown = record.seed.to_string();
            let named = record.name.clone();
            let output = headless_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let (_, noted) = identity(ui, record);
                    noted_any |= noted;
                },
            );
            if field.is_none() {
                let update = output
                    .platform_output
                    .accesskit_update
                    .expect("AccessKit is on");
                let text_input = |value: &str| {
                    update
                        .nodes
                        .iter()
                        .find(|(_, node)| {
                            node.role() == egui::accesskit::Role::TextInput
                                && node.value() == Some(value)
                        })
                        .and_then(|(_, node)| node.bounds())
                        .map(|b| centre(f64::midpoint(b.x0, b.x1), f64::midpoint(b.y0, b.y1)))
                };
                field = text_input(&shown)
                    .zip(text_input(&named))
                    .map(|(seed, name)| Fields { seed, name });
            }
        }
        assert!(
            field.is_some(),
            "fixture: the seed and name fields were found"
        );
        noted_any
    }

    /// Where `type_into_seed` found the two text fields of `identity`.
    #[derive(Clone, Copy)]
    struct Fields {
        seed: egui::Pos2,
        name: egui::Pos2,
    }

    /// AccessKit's `f64` point as egui's `f32` one.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a point on an 800 x 600 test screen fits an f32 exactly enough to click"
    )]
    pub(super) fn centre(x: f64, y: f64) -> egui::Pos2 {
        egui::pos2(x as f32, y as f32)
    }

    pub(super) fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    /// overlands #1569: the identity seed holds every `i64`. Typed past 2^53
    /// and applied with Enter, it is written to the last digit and the
    /// record is noted - the host's cue to mark it dirty and record an undo.
    /// A seed past 2^53 clicked into and out of is kept to the last digit,
    /// and nothing is noted; a `DragValue`, which carries an `f64`, wrote it
    /// back rounded and said nothing.
    #[test]
    fn the_identity_seed_holds_every_i64() {
        let exact: i64 = (1 << 53) + 1;
        let mut typed = AvatarRecord::new("Typed", Archetype::default());
        let noted = type_into_seed(&mut typed, 6, |frame, at| match frame {
            1 => vec![egui::Event::PointerMoved(at.seed), press(at.seed, true)],
            2 => vec![press(at.seed, false)],
            3 => vec![
                key(egui::Key::A, true, egui::Modifiers::COMMAND),
                key(egui::Key::A, false, egui::Modifiers::COMMAND),
                egui::Event::Text(exact.to_string()),
                key(egui::Key::Enter, true, egui::Modifiers::NONE),
                key(egui::Key::Enter, false, egui::Modifiers::NONE),
            ],
            _ => Vec::new(),
        });
        assert_eq!(typed.seed, exact);
        assert!(noted, "a typed seed is noted");

        let mut kept = AvatarRecord::new("Kept", Archetype::default());
        kept.seed = i64::MIN + 1;
        let empty = egui::pos2(700.0, 500.0);
        let noted = type_into_seed(&mut kept, 7, |frame, at| match frame {
            1 => vec![egui::Event::PointerMoved(at.seed), press(at.seed, true)],
            2 => vec![press(at.seed, false)],
            4 => vec![egui::Event::PointerMoved(empty), press(empty, true)],
            5 => vec![press(empty, false)],
            _ => Vec::new(),
        });
        assert_eq!(kept.seed, i64::MIN + 1);
        assert!(!noted, "a click in and out is no edit");
    }

    /// A typed seed is applied when focus moves on to a widget drawn ABOVE
    /// the field - the name box - as it is on Enter, Tab or a click on empty
    /// space; Escape is the one way out that drops it. That click reached the
    /// name box before the seed field was drawn, so the field found itself
    /// unfocused, put the old value back into its text, and then applied
    /// that (the Group 7 critic's probe: seed 7, "123" typed, the name box
    /// clicked - the seed stayed 7 and nothing was noted).
    #[test]
    fn a_typed_seed_is_applied_when_focus_moves_up_to_the_name() {
        let typing = |at: Fields| {
            vec![
                key(egui::Key::A, true, egui::Modifiers::COMMAND),
                key(egui::Key::A, false, egui::Modifiers::COMMAND),
                egui::Event::Text(String::from("123")),
                egui::Event::PointerMoved(at.seed),
            ]
        };
        let mut moved = AvatarRecord::new("Moved", Archetype::default());
        moved.seed = 7;
        let noted = type_into_seed(&mut moved, 8, |frame, at| match frame {
            1 => vec![egui::Event::PointerMoved(at.seed), press(at.seed, true)],
            2 => vec![press(at.seed, false)],
            3 => typing(at),
            4 => vec![egui::Event::PointerMoved(at.name), press(at.name, true)],
            5 => vec![press(at.name, false)],
            _ => Vec::new(),
        });
        assert_eq!(moved.seed, 123, "the draft is applied as focus leaves");
        assert!(noted, "and noted");

        let mut escaped = AvatarRecord::new("Escaped", Archetype::default());
        escaped.seed = 7;
        let noted = type_into_seed(&mut escaped, 7, |frame, at| match frame {
            1 => vec![egui::Event::PointerMoved(at.seed), press(at.seed, true)],
            2 => vec![press(at.seed, false)],
            3 => typing(at),
            4 => vec![
                key(egui::Key::Escape, true, egui::Modifiers::NONE),
                key(egui::Key::Escape, false, egui::Modifiers::NONE),
            ],
            _ => Vec::new(),
        });
        assert_eq!(escaped.seed, 7, "Escape drops the draft");
        assert!(!noted, "and notes nothing");
    }

    /// Every label and value a headless pass of `draw` hands AccessKit.
    ///
    /// Two passes, because a context's first frame can be a sizing pass; and
    /// values as well as labels, because egui reports some widgets' shown text
    /// as a value (a `ComboBox`'s selection, #1337).
    fn drawn_text(mut draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut text = Vec::new();
        for _ in 0..2 {
            let output = headless_frame(&ctx, egui::RawInput::default(), &mut draw);
            text = output
                .platform_output
                .accesskit_update
                .map(|update| {
                    update
                        .nodes
                        .iter()
                        .flat_map(|(_, node)| [node.label(), node.value()])
                        .flatten()
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
        }
        text
    }

    #[test]
    fn each_picked_style_draws_the_slider_for_its_own_axis_and_no_other() {
        // The match arms in the region pickers are the one place a new
        // variant's axis becomes reachable, and nothing else checks that they
        // are bound: a style whose arm returned `false` would compile, pass
        // the wire tests, and put its axis out of reach. Drawn headless and read
        // back through AccessKit, one style at a time, with every OTHER axis
        // label as the control that the reading can tell them apart.
        use symbios_avatar::{ChinStyle, FlankStyle, MoustacheStyle, ScalpStyle};
        let scalp: Vec<(ScalpStyle, Option<&str>)> = SCALP_STYLES
            .iter()
            .flat_map(|(_, choices)| choices.iter())
            .map(|(_, style)| {
                let axis = match style {
                    ScalpStyle::Bob { .. } => Some("fringe"),
                    ScalpStyle::Long { .. } => Some("back weight"),
                    ScalpStyle::TiedBack { .. } => Some("tail height"),
                    ScalpStyle::Curly { .. } => Some("curl"),
                    ScalpStyle::Cap { .. } => Some("fringe notch"),
                    ScalpStyle::SlickBack { .. } => Some("volume"),
                    ScalpStyle::Bell { .. } => Some("hem length"),
                    ScalpStyle::Bun { .. } => Some("bun height"),
                    ScalpStyle::Crest { .. } => Some("crest height"),
                    ScalpStyle::Afro { .. } => Some("size"),
                    ScalpStyle::Braids { .. } => Some("rows"),
                    _ => None,
                };
                (*style, axis)
            })
            .collect();
        let every: Vec<&str> = scalp.iter().filter_map(|(_, axis)| *axis).collect();
        for (style, axis) in &scalp {
            let mut drawn = *style;
            let text = drawn_text(|ui| {
                scalp_style(ui, &mut drawn);
            });
            for name in &every {
                assert_eq!(
                    text.iter().any(|t| t == name),
                    Some(*name) == *axis,
                    "{style:?} drew the {name} slider: {}, with {text:?}",
                    text.iter().any(|t| t == name)
                );
            }
        }
        // And every kind of them has its word in the menu.
        let mut page = Page::new(ScalpStyle::Crop, scalp_style);
        for (kind, _) in &SCALP_STYLES {
            assert!(page.offers("style", kind), "no {kind}");
        }

        // The facial regions' one new axis each, and a sculpted brow and
        // flanks draw no slider at all.
        let mut moustache = MoustacheStyle::Sculpted { flare: 0.3 };
        let text = drawn_text(|ui| {
            moustache_style(ui, &mut moustache);
        });
        assert!(text.iter().any(|t| t == "flare"), "{text:?}");
        let mut chin = ChinStyle::Sculpted { length: 0.3 };
        let text = drawn_text(|ui| {
            chin_style(ui, &mut chin);
        });
        assert!(text.iter().any(|t| t == "hang"), "{text:?}");
        let mut flanks = FlankStyle::Sculpted;
        let text = drawn_text(|ui| {
            flank_style(ui, &mut flanks);
        });
        assert!(
            !text.iter().any(|t| t == "drop" || t == "reach"),
            "a sculpted flank drew another style's slider: {text:?}"
        );
    }

    #[test]
    fn a_style_off_the_middle_of_its_axis_is_still_the_one_marked_picked() {
        // The picker used to compare whole values, so a bob at fringe 0.8 matched
        // no label: nothing was marked, and a click on "bob" reset the fringe to
        // the middle. By variant, the bob is the bob wherever its axis is.
        let own = symbios_avatar::ScalpStyle::Bob { fringe: 0.8 };
        let mut page = Page::new(own, scalp_style);
        assert_eq!(page.menu("style").expect("a menu").text, "bob");
        assert!(!page.pick("style", "bob"), "it is the bob already");
        assert_eq!(
            page.on,
            symbios_avatar::ScalpStyle::Bob { fringe: 0.8 },
            "drawing moved the axis"
        );
    }

    #[test]
    fn a_style_kept_from_a_newer_build_is_said_on_the_panel_while_the_region_is_none() {
        // Engine 0.9 keeps a style name it does not know and writes it back
        // while the region stays none. The panel shows that region as none, so
        // it has to say what is being kept - painted, since a hover explains
        // nothing to somebody who does not know to hover. Control: the same
        // record once a style is picked over it says nothing, because from then
        // on the kept style is not written.
        let hair: symbios_avatar::HairRecord =
            serde_json::from_str(r#"{"scalp":{"style":{"name":"mohawk_2031","spikes":800}}}"#)
                .expect("an unknown style name loads since engine 0.9");
        assert!(
            hair.unrecognised.scalp.is_some(),
            "the engine did not keep it"
        );
        let mut record = AvatarRecord::new("Kept", Archetype::default());
        record.hair = hair;

        let said = |record: &AvatarRecord| {
            let kept = record.hair.unrecognised.scalp.clone();
            let none = record.hair.scalp.style == symbios_avatar::ScalpStyle::None;
            drawn_text(|ui| kept_unknown(ui, none, kept.as_ref()))
                .iter()
                .any(|t| t.contains("mohawk_2031"))
        };
        assert!(said(&record), "a kept style went unmentioned");
        record.hair.scalp.style = symbios_avatar::ScalpStyle::Crop;
        assert!(
            !said(&record),
            "the line stayed after a style was picked over it"
        );
    }

    /// A headless app running the real rebuild against the real compute pool.
    fn building_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::image::ImagePlugin::default(),
        ))
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_resource::<RecordEditor>()
        .add_systems(Update, rebuild_edited_avatar);
        app
    }

    /// How long to wait on the whole ladder before calling it a hang.
    ///
    /// Wall clock, not a tick count, and the distinction is the bug this test
    /// had. What it waits for is two real avatar builds on the compute pool,
    /// which take seconds; a tick count measures how fast an almost-empty
    /// schedule spins, which has nothing to do with them. Worse, the two move
    /// in opposite directions — a loaded machine makes each tick slower and so
    /// hands the guard MORE real time, so the old count passed under load and
    /// failed on an idle box.
    ///
    /// Sized for the slowest machine this is expected to run on rather than for
    /// this one: a two-core CI runner is far from the box a developer sees, and
    /// a stall guard that trips on a slow runner is a flake, not a test. Here it
    /// finishes in about two seconds.
    const LADDER_DEADLINE: Duration = Duration::from_mins(2);

    #[test]
    fn nothing_settles_until_the_full_body_is_the_one_on_screen() {
        // A capture that counts frames from startup photographs a scene that is
        // still arriving. Frames are not the unit — a body lands off the compute
        // pool when it lands — so this walks the real pipeline and holds
        // `settled` to its word at every stage of it.
        let mut app = building_app();
        assert!(
            !app.world().resource::<RecordEditor>().settled(),
            "an editor settled before it had built anything at all"
        );

        let full = AvatarConfig::default().atlas;
        let started = Instant::now();
        let mut saw_draft = false;
        loop {
            app.update();
            let editor = app.world().resource::<RecordEditor>();
            let settled = editor.settled();
            let last_build = editor.last_build();
            let bodies = app
                .world_mut()
                .query::<&AvatarBody>()
                .iter(app.world())
                .count();

            match last_build {
                // Nothing has landed yet, or a draft has. Either way the body
                // on screen is not the one a judgement is made from, and this
                // is exactly the window the old frame count could fire in.
                None => assert!(!settled, "settled with no build behind it"),
                Some((_, atlas)) if atlas != full => {
                    saw_draft = true;
                    assert!(!settled, "settled on a {atlas} draft atlas");
                }
                Some(_) => {
                    assert!(settled, "the full body landed and nothing settled");
                    assert_eq!(bodies, 1, "settled without a body in the world");
                    break;
                }
            }
            // The draft, the 250 ms settle and the full build are all real work
            // on a real pool; this is a stall guard, not a schedule. It reports
            // the rung it stopped on, because "no full body" alone cannot tell a
            // build that hung from a record that never built at all.
            assert!(
                started.elapsed() < LADDER_DEADLINE,
                "no full body after {:?}, stuck on {}",
                started.elapsed(),
                match last_build {
                    None => String::from("no build at all"),
                    Some((took, atlas)) => format!("a {atlas} build that took {took:?}"),
                }
            );
        }
        // Not incidental — it is the whole reason `settled` cannot just ask
        // whether a body exists. If the ladder ever stops going up through a
        // draft, this assertion is the thing that says so.
        assert!(saw_draft, "the draft rung of the ladder never appeared");
    }

    #[test]
    fn a_draft_standing_in_is_never_settled() {
        // The one rung the walk above cannot be counted on to land on, and the
        // only one where `settled`'s `draft` term is what answers.
        //
        // A draft stands in with nothing on the pool for the stretch between it
        // landing and the settle clock reaching `SETTLE` — in the viewer about
        // 180 ms, and exactly the window a capture can fire in. Whether the walk
        // ever observes it depends on whether the draft build outran the settle,
        // which is a fact about the machine and not about this crate: on the box
        // this was written on it never does, so every frame the walk sees at the
        // draft rung is held unsettled by `building` instead. That leaves the
        // term that matters resting on a coincidence of timing. Set the flags
        // directly and it rests on nothing.
        let mut editor = RecordEditor {
            dirty: false,
            building: false,
            draft: true,
            last_build: Some((Duration::from_millis(68), DRAFT_ATLAS)),
            ..Default::default()
        };
        assert!(!editor.settled(), "settled while a draft stood in");

        // The same editor, one full build later. Only `draft` moved, so only
        // `draft` can be what changed the answer.
        editor.draft = false;
        editor.last_build = Some((Duration::from_millis(277), AvatarConfig::default().atlas));
        assert!(editor.settled(), "the full body landed and nothing settled");
    }

    /// Every colour a hair off, as a picker hands it back.
    fn nudge(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(channels) => channels.iter_mut().for_each(|channel| {
                if let Some(at) = channel.as_f64().filter(|at| *at > 0.0) {
                    *channel = serde_json::Value::from(at * 1.000_000_1);
                }
            }),
            serde_json::Value::Object(fields) => fields.values_mut().for_each(nudge),
            _ => {}
        }
    }

    #[test]
    fn every_surface_crosses_to_the_texture_panel_and_back_unchanged() {
        // The texture panel is `bevy_symbios_texture`'s, and it edits that
        // crate's own tagged config; a garment holds the engine's. The bridge
        // between them is their shared native JSON, and a surface it dropped a
        // field of, or renamed, would be edited by a panel that is not showing
        // the garment's config.
        for surface in SurfaceConfig::all() {
            let config = texture_config(&surface)
                .unwrap_or_else(|| panic!("{} did not reach the panel", surface.name()));
            assert_eq!(
                config.label(),
                surface.name(),
                "the panel shows another surface"
            );
            let back = surface_config(&config)
                .unwrap_or_else(|| panic!("{} did not come back", surface.name()));
            assert_eq!(back, surface, "{} changed across the panel", surface.name());
        }
        // And a picker held open is no edit (#62): the colour it hands back
        // has been through HSV and is off by the last place of a float.
        let mut nudged = 0;
        for mut surface in SurfaceConfig::all() {
            let worn = surface.clone();
            let config = texture_config(&surface).expect("a panel");
            let before = serde_json::to_value(&config).expect("a wire form");
            let mut wire = before.clone();
            nudge(&mut wire);
            let config = serde_json::from_value(wire).expect("the same panel");
            nudged += usize::from(serde_json::to_value(&config).ok() != Some(before));
            assert!(!write_back(&mut surface, &config), "{}", worn.name());
            assert_eq!(surface, worn);
        }
        assert!(nudged > 0, "no colour was moved at all");
        let mut fabric = SurfaceConfig::named("Fabric").expect("a fabric");
        let other = texture_config(&SurfaceConfig::named("Ashlar").expect("a wall"));
        assert!(write_back(&mut fabric, &other.expect("a panel")));
        assert_eq!(fabric.name(), "Ashlar");
        // One this build cannot draw has no panel, rather than a wrong one.
        let mut unknown = serde_json::Map::new();
        unknown.insert("$type".into(), serde_json::Value::from("Tartan"));
        assert!(texture_config(&SurfaceConfig::Unknown(unknown)).is_none());
    }
}
