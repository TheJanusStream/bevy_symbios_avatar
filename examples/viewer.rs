//! The second instrument.
//!
//! A body, a light, and a camera you can walk round it with — and two windows,
//! one for what a body *is* and one for what it is *doing*. The rule this
//! started with stands: every feature that is not a body is another thing that
//! could be blamed for what is on the screen, so a judgement image never
//! contains one. `H` hides both, and `--shot` never opens them. What they buy
//! is the thing four fixed angles cannot give — an axis you can watch move, and
//! a gait you can hold still at one point in its cycle.
//!
//! Every invocation needs `-F builtin-clips`: the example requires the feature
//! — its clip picker is not a picker with nothing to pick — and cargo does not
//! turn required features on by itself.
//!
//! ```text
//! cargo run --release -F builtin-clips --example viewer
//! cargo run --release -F builtin-clips --example viewer -- --swim 1.3
//! cargo run --release -F builtin-clips --example viewer -- --gesture Greeting
//! cargo run --release -F builtin-clips --example viewer -- --seed 7
//! cargo run --release -F builtin-clips --example viewer -- --animal          # a wolf
//! cargo run --release -F builtin-clips --example viewer -- --animal "eagle owl"  # any species, by name
//! cargo run --release -F builtin-clips --example viewer -- --animal owls     # the first of a family
//! cargo run --release -F builtin-clips --example viewer -- --animal corgi --gesture Sit  # down, and held
//! cargo run --release -F builtin-clips --example viewer -- --animal raven --fly takeoff  # up, and flapping; a griffin too
//! cargo run --release -F builtin-clips --example viewer -- --animal dragon --leap 1.2  # its wings open
//! cargo run --release -F builtin-clips --example viewer -- --shot body.png   # one frame, then quit
//! cargo run --release -F builtin-clips --example viewer -- --face --shot face.png  # framed on the head
//! cargo run --release -F builtin-clips --example viewer -- --walk --shot walking.png
//! cargo run --release -F builtin-clips --example viewer -- --gait wave --pace 1.4 --shot wave.png
//! cargo run --release -F builtin-clips --example viewer -- --gait running      # a real flight phase
//! cargo run --release -F builtin-clips --example viewer -- --leap 0.4           # a jump
//! cargo run --release -F builtin-clips --example viewer -- --fall 1.0           # a drop, no wind-up
//! cargo run --release -F builtin-clips --example viewer -- --ledge 0.8 --phase 0.6  # off a ledge, held
//! cargo run --release -F builtin-clips --example viewer -- --walk --phase 0.35 --cadence 1.6
//! cargo run --release -F builtin-clips --example viewer -- --clip Sprint --phase 0.35 --yaw 0.9  # a RUN
//! cargo run --release -F builtin-clips --example viewer -- --mane 0     # bald, for judging a jaw
//! cargo run --release -F builtin-clips --example viewer -- --still      # no blink, no tracking
//! cargo run --release -F builtin-clips --example viewer -- --talk       # the jaw speaks
//! cargo run --release -F builtin-clips --example viewer -- --open 0.2   # hold the jaw open, radians
//! cargo run --release -F builtin-clips --example viewer -- --closure 1  # hold the lids shut
//! cargo run --release -F builtin-clips --example viewer -- --gaze 0.8   # hold the gaze, radians
//! cargo run --release -F builtin-clips --example viewer -- --clip Walk  # a baked CC0 clip instead
//! cargo run --release -F builtin-clips --example viewer -- --clip Greeting --layer --walk  # over the gait
//! cargo run --release -F builtin-clips --example viewer -- --grade 0.2   # a hill to walk up
//! cargo run --release -F builtin-clips --example viewer -- --camber 0.2  # a hill to stand across
//! cargo run --release -F builtin-clips --example viewer -- --bare       # no windows at all
//! cargo run --release -F builtin-clips --example viewer -- --scalp bell 0.8     # a style and its axis
//! cargo run --release -F builtin-clips --example viewer -- --brow sculpted --chin sculpted 0.3
//! cargo run --release -F builtin-clips --example viewer -- --sleeve 0.3 --leg calf  # lengths
//! cargo run --release -F builtin-clips --example viewer -- --top-colour 0.8,0.2,0.2 --trousers-texture Fabric,6
//! cargo run --release -F builtin-clips --example viewer -- --melanin 1  # complexion VI; I is 0
//! cargo run --release -F builtin-clips --example viewer -- --set outfit.over.style=coat --set face.style=1
//! cargo run --release -F builtin-clips --example viewer -- --extra horns/ram/curve=1 --extra tail/cat
//! cargo run --release -F builtin-clips --example viewer -- --face --open 0.2 --lamp --shot spot.png  # a night lamp
//! ```
//!
//! **Skin under the lighting matrix** (#64): `--melanin X` sets the record's
//! skin melanin, 0 to 1, after `--seed`, so a complexion can be shot on any
//! body - the engine's lighting matrix (its `scripts/skin-matrix.py`) shoots I,
//! III, V and VI at 0, 0.4, 0.75 and 1. `--lamp` turns the stage to that
//! matrix's SPOT light: night, the key light the moon behind the body at
//! Overlands' moonlight, the fill at its night share, and a white spot lamp
//! two metres in front of the face at eye height, aimed at the nose, at the
//! matrix's power. It is the shot the open mouth and the nostrils are judged
//! on, which the matrix's own walker cannot open.
//!
//! **Hair styles by name**, one flag a region, each taking the style's wire name
//! and, where the style carries one, its axis (default 0.5, the panel's middle):
//! `--scalp` none, crop, bob, long, `tied_back`, curly, and the helmet family
//! cap, `slick_back`, bell, bun, crest, afro, braids; `--brow` none, natural,
//! thick, sculpted; `--moustache` none, chevron, handlebar, pencil, sculpted;
//! `--chin` none, goatee, full, braided, sculpted; `--flanks` none, sideburns,
//! `full_connect`, sculpted. The engine's render example's short spellings
//! (tied, slick, full for the flanks) are taken too. Applied after `--seed` and
//! `--mane`, so a rolled or shaved body can be given one style to judge.
//!
//! **Strips** — the review unit of the engine's milestone #11 (its #325): one
//! stitched contact sheet, N frames across one gait cycle from a fixed side
//! camera, the procedural walk on the top row and a reference clip at the same
//! phases under it, matched by cycle fraction. One image rather than N files,
//! because the loop lives on one-glance comparison.
//!
//! ```text
//! cargo run --release -F builtin-clips --example viewer -- --strip walk.png
//! cargo run --release -F builtin-clips --example viewer -- --strip fast.png --pace 1.8
//! cargo run --release -F builtin-clips --example viewer -- --strip bare.png --norelevel
//! cargo run --release -F builtin-clips --example viewer -- --strip step.png --accel 1.0:1.8
//! cargo run --release -F builtin-clips --example viewer -- --strip run.png --gait running --clip Sprint
//! ```
//!
//! - `--frames N` sets the columns (default 8).
//! - `--norelevel` adds a row with the head-level bargain off (the engine's
//!   `Walk::head_level` ablation), so the lean's share of a silhouette can be
//!   split from the crane's.
//! - The reference row is the baked `Walk` unless `--clip` names another;
//!   `--noref` drops it. In strip mode `--clip` names the REFERENCE row and
//!   the procedural rows still render — unlike the live viewer, where a clip
//!   replaces the gait.
//! - `--align F` shifts the reference row's phase origin by `F` of a cycle:
//!   a clip's frame 0 is whatever its author exported first, and until the two
//!   origins are matched every column compares two different moments of the
//!   stride. Found once per clip by eye; **`Walk` wants `--align 0.5`**.
//! - `--profile from:to` makes it a speed-step strip: columns become wall
//!   clock (`--span` seconds wide, default 1.0) and the speed steps at the
//!   middle — because a term that follows speed snaps when speed steps, and no
//!   steady-cycle frame can show a snap. Gait rows only; `--pace` is ignored
//!   there. The step is **raw** now: the driver eases the pace itself, so a
//!   pre-smoothed input would photograph this instrument's own filter instead
//!   of the engine's. `--ramp` bends the input anyway if you want it, and
//!   `--pace-response` moves the easing being judged (0 is the snap the walk
//!   had before there was any). `--accel` is the old name and still works.
//! - `--yaw` overrides the strip's default near-side camera; `--seed`,
//!   `--gait`, `--cadence`, `--mane` and the rest apply as ever.
//!
//! **The synthetic chassis** — a body that actually travels, which is what
//! every motion defect since the driver was written needs to be seen on. A stop
//! that skates, an apex that plants a foot and a trunk that unloads between two
//! frames are all about a body whose speed CHANGES, and none of them happens to
//! a body walking on the spot; a still cannot show a sixty-frame skid either.
//! `--travel` hands the driver `Carriage::Chassis`, integrates a velocity into a
//! place, walks the body through the world and lets the camera follow it.
//!
//! ```text
//! cargo run --release --example viewer -- --travel --speed 1.4
//! cargo run --release --example viewer -- --travel --speed 1.4 --stop-at 2.0
//! cargo run --release --example viewer -- --travel --speed 1.4 --stop-at 2.0 --ramp 0.5
//! cargo run --release --example viewer -- --travel --jump 5.6
//! cargo run --release --example viewer -- --travel --profile 1.0:2.4:0.5
//! cargo run --release --example viewer -- --travel --speed 1.4 --heading 90
//! cargo run --release --example viewer -- --turn 90
//! ```
//!
//! - `--speed M` is metres a second on the axis, and it is the number the
//!   engine's speed axis actually wants — stride, duty, cadence, foot lift and
//!   the walk-run boundary all come off it. `--pace` is the older way in and
//!   converts to one; the two are not the same stride and never were, so a
//!   sheet taken at a pace and one taken at a speed are different pictures.
//! - `--stop-at S` stops the body dead at `S` seconds, which is the profile the
//!   consuming application's own skid instrument measures; `--ramp R` makes it a
//!   linear stop over `R` seconds instead.
//! - `--jump V` fires a `V` m/s impulse at `--jump-at` seconds (default 1.0) and
//!   lets gravity bring it down to the floor it left. Beside `--leap`, which
//!   shows the same jump on a body that carries its own root, the pair is the
//!   two carriages' divergence on screen: one flight arc, or two.
//! - `--profile A:B:R` ramps the raw speed from `A` to `B` over `R` seconds and
//!   feeds it to the driver unsmoothed, so what is on screen is the engine's
//!   easing and not the instrument's.
//! - `--heading DEG` sends the body that way against its facing — positive to
//!   its left, 90 a strafe, 180 a back-up — and `--turn DEG` turns it at that
//!   many degrees a second. With `--travel` the body crosses the floor along
//!   its heading; a turn with no travel at all is the engine's pivot, a body
//!   stepping round where it stands (engine #361, #362).
//!
//! **Run it in release.** Building a body subdivides, binds, unwraps and paints
//! a megapixel atlas, and debug spends about half a minute on that.
//!
//! What to do with it:
//!
//! - **Right-drag orbits, middle-drag pans, the wheel zooms** — the same
//!   controls as the sibling application this project's GUI work comes from, so
//!   the hands that use one do not have to relearn the other. Left is left
//!   alone on purpose: it belongs to the windows, and a camera that also
//!   answered to it would fight every slider on the screen.
//! - The panel on the left edits the record. Drag an axis and the body follows
//!   at a draft atlas, about fourteen frames a second; a quarter of a second
//!   after it stops the full-size build lands. `copy` puts the record on the
//!   clipboard as JSON and `load` reads one back, which is how a body somebody
//!   was fiddling with becomes a body anybody can rebuild.
//! - The **motion** window steers the walk, the blink and the gaze. All three
//!   come from the engine, so a walk that reads wrong here and right in the
//!   software renderer is this crate's fault, and one that reads wrong in both
//!   is the engine's. `scrub` holds the gait at one phase, which is the only
//!   way to look at a foot plant.
//! - **Everything the motion window steers about a gait has a flag**, because
//!   the window that reaches the rest is the one `--shot` deliberately never
//!   opens — so without them a captured frame could only show one pattern, at
//!   one cadence, at one pace. `--gait`, `--cadence`, `--pace` and `--phase`
//!   close that, and `--phase` holds both a gait and a clip at a chosen point
//!   in the cycle.
//! - **A run is `--gait running`**, the procedural gait rather than a baked
//!   `Jog` or `Sprint` clip standing in for one.
//!   `the_viewer_can_select_a_run_and_every_other_gait_is_still_a_walk` holds
//!   it: exactly one selectable gait leaves the ground.
//! - `H` hides both windows, and `--shot` never shows them.
//! - `F` frames the camera on the body again. Editing a record never moves the
//!   camera — a view that shifts while you are changing something else is a view
//!   you cannot judge from — so re-framing is a key rather than a side effect.
//! - `W` walks while it is held, as it always did.
//! - `Space` re-rolls the seed and rebuilds, honouring the panel's locks.
//! - `P` saves a picture, with the windows hidden for the frame it captures.
//! - `B` prints what the body costs, against the budget it is judged by.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy_egui::EguiPlugin;
use bevy_panorbit_camera::{PanOrbitCamera, PanOrbitCameraPlugin, PanOrbitCameraSystemSet};
use bevy_symbios_avatar::animator::{Animator, AnimatorPlugin, GaitKind, floor_tilt};
use bevy_symbios_avatar::editor::{RecordEditor, RecordEditorPlugin, triangle_ceiling};
use bevy_symbios_avatar::strips::{AccelClock, PaceStep, Row, Sample, StripPlan, stitch};
use bevy_symbios_avatar::{AvatarBody, AvatarPlugin, AvatarSystems, Clips};
use symbios_avatar::anim::driver::Carriage;
use symbios_avatar::animal::species::{self, Family, Species};
use symbios_avatar::{AnimalParams, Archetype, AvatarRecord};

/// How far the camera starts from the body, as a multiple of its longest side.
const START_BACK: f32 = 1.9;

/// The same, for `--face`, as a multiple of the head's own radius.
///
/// Larger than it looks because the face camera is a 24-degree portrait lens
/// rather than the default 45: the head fills the frame at this distance and
/// the perspective is a portrait's rather than a fisheye's.
///
/// **A face is judged at conversational range**, and without this the
/// instrument could only stand across the room. `--shot` takes one frame at
/// whatever the automatic framing chose, which is the whole body — about eight
/// pixels to the centimetre on a face. Interactively the answer is "scroll the
/// wheel"; for a captured frame there is no answer but this one.
const FACE_BACK: f32 = 6.5;
/// Pitch the camera starts at, in radians.
const START_PITCH: f32 = 0.12;
/// How many frames to let a finished scene settle in before photographing it.
///
/// Counted from the frame the body is *complete*, not from startup. What is
/// left to wait for by then is the GPU catching up: the meshes, the atlas and
/// its two maps are handed over on one frame and uploaded across the next
/// few, and a material whose textures have not landed yet does not draw at
/// all — which is how a capture comes back with a body but no hair, eyes or
/// cloth on it.
const SETTLE: u32 = 12;
/// How many frames to wait on any one thing before giving up on it.
///
/// Both waits use it, each from its own start: the scene becoming complete,
/// and then the file appearing. A record that describes no body never
/// completes, and a viewer that hung forever on one would be worse than a
/// viewer that photographs the empty room and says so by the picture.
const GIVE_UP: u32 = 600;
/// How many frames to let a window disappear in before capturing.
const CLEAR: u32 = 2;
/// How fast a speed-step strip's cursor runs between its columns, in cycles a
/// second. The rate this window ran every cursor at before the speed axis
/// decided it, kept here so a sheet taken today lands on the phases one taken
/// before #43 did.
const STRIP_CADENCE: f32 = 1.1;

/// The strip camera's default yaw, in radians: a near-side view.
///
/// A stride is almost entirely forward and back, so head-on it reads as
/// nothing — and the hunch the strips exist to diagnose is a trunk pitch and a
/// chin jut, which live in the profile. A few degrees short of square keeps
/// the far side's limbs visible enough to place the phase.
const STRIP_YAW: f32 = 1.3;
/// How many frames to let a strip sample's pose render before capturing it.
///
/// The animator is written before the crate's animate set runs, so the pose is
/// on the body the same frame — what is being waited out is the capture
/// pipeline, which reads back across frames.
const STRIP_APPLY: u32 = 3;
/// How many frames after a strip frame's file appears before reading it back.
///
/// The file EXISTING is when `--shot` quits; a reader has to care that the
/// writer may still be mid-write on the task pool, and a truncated PNG fails
/// the whole sheet.
const STRIP_SEAL: u32 = 5;

/// The words the viewer was started with, its own name first.
#[cfg(not(test))]
fn args() -> Vec<String> {
    std::env::args().collect()
}
/// Under test the command line belongs to the test runner, so a test says what
/// the viewer was started with.
#[cfg(test)]
use tests::args;

/// Whether a bare flag was passed on the command line.
fn flag(name: &str) -> bool {
    args().iter().any(|arg| arg == name)
}

/// The word following a flag, if it was given one.
fn word(name: &str) -> Option<String> {
    let args = args();
    args.iter()
        .position(|arg| arg == name)
        .and_then(|at| args.get(at + 1))
        .cloned()
}

/// The number following a flag, if it was given one.
fn value(name: &str) -> Option<f32> {
    let args = args();
    args.iter()
        .position(|arg| arg == name)
        .and_then(|at| args.get(at + 1))
        .and_then(|value| value.parse().ok())
}

fn main() {
    viewer(DefaultPlugins.build()).run();
}

/// The viewer on `bevy`, which a test gives it without what opens a window.
fn viewer(bevy: bevy::app::PluginGroupBuilder) -> App {
    let mut app = App::new();
    app.add_plugins((
        bevy.set(WindowPlugin {
            primary_window: Some(Window {
                title: "symbios avatar".into(),
                // A strip cell is one body standing in a portrait frame,
                // and the window is the capture unit — so the window IS
                // the cell, and a sheet of default-sized windows would be
                // mostly floor.
                resolution: if word("--strip").is_some() {
                    (480, 800).into()
                } else {
                    default()
                },
                ..default()
            }),
            ..default()
        }),
        AvatarPlugin,
        AnimatorPlugin,
        EguiPlugin::default(),
        RecordEditorPlugin,
        PanOrbitCameraPlugin,
    ))
    .insert_resource(starting_editor())
    .insert_resource(starting_animator())
    .init_resource::<Shot>()
    // Chained: the strip plan needs to know which clip `--clip` resolved
    // to, so it must build after the picker has run.
    .add_systems(Startup, (stage, pick_clip, plan_strip).chain())
    .add_systems(
        Update,
        (
            frame_on_body,
            shortcuts,
            shoot,
            tilt_floor,
            turn_body,
            follow_lamp.after(turn_body).after(travel),
        ),
    )
    // Before the animate set, so the sample a frame captures is the sample
    // that was applied this frame rather than last frame's — and so is the
    // place the synthetic chassis has carried the body to.
    .add_systems(Update, (strip, travel).before(AvatarSystems::Animate))
    .add_systems(
        PostUpdate,
        // Before the crate reads its input for the frame, which is what
        // makes the gate a gate rather than a correction applied late.
        gate_camera_on_gui.before(PanOrbitCameraSystemSet),
    );
    // Only under `--travel`, so every system that reads it is inert in an
    // ordinary session and a body walking on the spot carries itself.
    if let Some(chassis) = Chassis::from_flags() {
        app.insert_resource(chassis);
    }
    app
}

/// Marks the camera as one a body should be framed in.
#[derive(Component, Default)]
struct Framed {
    /// Whether a body has framed this camera already.
    done: bool,
    /// Whether somebody has asked for it to be framed again.
    asked: bool,
}

/// The ground the body stands on, so the slope control can tilt it.
#[derive(Component)]
struct Floor;

/// Tilts the floor onto the very plane the footing solve is being given.
///
/// **Both, or neither.** If the visible floor stayed flat the body would appear
/// to walk through or above it, and a viewer that lies about where the ground is
/// cannot be used to judge what a walk does on a slope — which is the whole
/// reason the control exists.
///
/// **Derived from the solve's own normal rather than re-expressed**, which is
/// the fix that outlives this particular pair of axes. Written the other way,
/// as a rotation composed from the slope values, the two drifted apart twice:
/// once with the drawn tilt turning the opposite way to the solved one, once
/// square to it after the solved surface moved axis and this did not follow.
/// Applying the tilt the library publishes
/// cannot be out of step with a surface built from the same definition,
/// whatever the axes become.
fn tilt_floor(animator: Res<Animator>, mut floor: Query<&mut Transform, With<Floor>>) {
    if !animator.is_changed() {
        return;
    }
    let tilt = floor_tilt(animator.grade, animator.camber);
    for mut transform in &mut floor {
        transform.rotation = tilt;
    }
}

/// Something else carrying the body, exactly as a physics chassis does.
///
/// **The instrument this window was missing** (#43). Every motion defect since
/// the driver was written has been about a body whose speed CHANGES — a stop
/// that skates, an apex that plants a foot, a trunk that unloads between two
/// frames — and none of them can be seen on a body walking on the spot. A still
/// cannot show a sixty-frame skid either. So this integrates a velocity into a
/// place, moves the body through the world and lets the camera follow, which
/// turns the flags below into the same experiment an application performs.
///
/// Only inserted under `--travel`, so every system that reads it is inert in an
/// ordinary session.
#[derive(Resource)]
struct Chassis {
    /// Where the body has got to.
    at: Vec3,
    /// Seconds since the run began.
    elapsed: f32,
    /// How fast it travels along its own forward, before any stop.
    cruise: f32,
    /// A raw speed step: from, to, and how long it takes.
    ///
    /// **Raw, and that is the point of it.** The driver eases the pace itself
    /// now, so an instrument that pre-smoothed a step would be measuring its own
    /// filter — see `--pace-response`, which is the knob the easing is judged
    /// with.
    profile: Option<(f32, f32, f32)>,
    /// When the body stops dead, in seconds, if it does.
    stop_at: Option<f32>,
    /// How long the stop takes. Zero is the dead stop.
    ramp: f32,
    /// How fast the body is going up, in m/s. A jump is an impulse into this.
    vertical: f32,
    /// Whether a jump has been fired yet.
    jumped: bool,
}

impl Chassis {
    /// The chassis this run's flags describe, or [`None`] without `--travel`.
    fn from_flags() -> Option<Self> {
        flag("--travel").then(|| Self {
            at: Vec3::ZERO,
            elapsed: 0.0,
            cruise: value("--speed").unwrap_or(1.4),
            profile: word("--profile").and_then(|spec| {
                let mut parts = spec.split(':');
                Some((
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                    parts.next()?.parse().ok()?,
                ))
            }),
            stop_at: value("--stop-at"),
            ramp: value("--ramp").unwrap_or(0.0),
            vertical: 0.0,
            jumped: false,
        })
    }

    /// How fast the body should be travelling, `elapsed` seconds in.
    fn speed(&self) -> f32 {
        if let Some((from, to, over)) = self.profile {
            return if over <= 0.0 {
                to
            } else {
                from + (to - from) * (self.elapsed / over).clamp(0.0, 1.0)
            };
        }
        let Some(stop) = self.stop_at else {
            return self.cruise;
        };
        if self.elapsed < stop {
            return self.cruise;
        }
        if self.ramp <= 0.0 {
            return 0.0;
        }
        self.cruise * (1.0 - ((self.elapsed - stop) / self.ramp).clamp(0.0, 1.0))
    }
}

/// How hard the world pulls a jumping body down, in m/s².
const GRAVITY: f32 = 9.81;

/// Carries the body through the world, and tells the driver it is being
/// carried.
///
/// **[`Carriage::Chassis`] is the whole difference and it is a flight arc, not
/// a detail**: something else is moving the root, so a leap must not carry it
/// again. Beside `--leap`, which shows the same jump under `Carriage::Own`, the
/// pair is the divergence on screen.
///
/// Runs before the animate set, so the place written here is the place this
/// frame is driven from rather than last frame's.
fn travel(
    time: Res<Time>,
    chassis: Option<ResMut<Chassis>>,
    mut animator: ResMut<Animator>,
    mut bodies: Query<&mut Transform, With<AvatarBody>>,
    mut cameras: Query<&mut PanOrbitCamera>,
) {
    let Some(mut chassis) = chassis else {
        return;
    };
    let delta = time.delta_secs();
    chassis.elapsed += delta;
    // The jump: one impulse, then gravity, caught by the floor it left. The
    // same shape the consuming application's harness drives, so what shows here
    // is what shows there.
    if let Some(launch) = value("--jump") {
        if !chassis.jumped && chassis.elapsed >= value("--jump-at").unwrap_or(1.0) {
            chassis.vertical = launch;
            chassis.jumped = true;
        }
        if chassis.jumped {
            chassis.vertical -= GRAVITY * delta;
        }
    }
    let speed = chassis.speed();
    let rise = chassis.vertical * delta;
    // Along the heading, turned by the facing the body is drawn at: a strafe
    // carried forward would walk its feet across a floor they are not
    // crossing.
    let along = Quat::from_rotation_y(animator.heading())
        * symbios_avatar::Heading::degrees(animator.heading).direction();
    chassis.at += along * (speed * delta) + Vec3::Y * rise;
    if chassis.at.y <= 0.0 {
        chassis.at.y = 0.0;
        chassis.vertical = 0.0;
    }
    // The driver reads the velocity's SIGNED vertical as the whole of its
    // airborne state machine, so the two are handed over together.
    animator.carriage = Carriage::Chassis;
    animator.speed = Some(speed);
    animator.at = chassis.at;
    animator.vertical = chassis.vertical;
    let place = chassis.at;
    for mut transform in &mut bodies {
        transform.translation = place;
    }
    // **The camera goes with it**, or a travelling body walks out of frame in
    // two seconds and the instrument shows an empty floor. Tracking the place
    // rather than re-framing, so the distance and the angle somebody chose stay
    // exactly where they were put.
    for mut camera in &mut cameras {
        camera.target_focus = place + Vec3::Y;
        camera.focus = camera.target_focus;
        camera.force_update = true;
    }
}

/// Yaws the whole body by the turn the animator is walking.
///
/// **The viewer draws a gait in place, so without this a turn is invisible in
/// the one way that matters most** — the feet come round in body space, which
/// is correct and reads as nothing at all, because the body they are coming
/// round under is not moving. Turning the body puts the contacts back on a
/// fixed patch of floor, where a foot that is skating stands out and a foot
/// that is holding its ground looks planted.
///
/// The angle is [`Animator::heading`] rather than one integrated here, for the
/// same reason the floor tilt is: a quantity the viewer draws and the
/// engine walks must have one definition, or the two drift apart and nobody
/// notices for a release.
fn turn_body(animator: Res<Animator>, mut bodies: Query<&mut Transform, With<AvatarBody>>) {
    let heading = Quat::from_rotation_y(animator.heading());
    for mut transform in &mut bodies {
        // The rotation only: under `--travel` the translation belongs to
        // [`travel`], and writing a whole transform here would put the body
        // back at the origin every frame.
        transform.rotation = heading;
    }
}

/// The share of the noon key light the moon gives under `--lamp`: Overlands'
/// `config::lighting::time_of_day::MOON_SHARE`, which its lighting matrix's
/// night shots are lit by. 7% of this stage's 9,000 lx is 630 lx, inside
/// Overlands' own bounds for the moon (400 to 2,000 lx), so no clamp is
/// needed here.
const MOON_SHARE: f32 = 0.07;
/// The moon's colour, sRGB: Overlands'
/// `config::lighting::time_of_day::MOON_COLOR`.
const MOON_COLOR: [f32; 3] = [0.78, 0.86, 1.0];
/// The share of the fill left at night: Overlands'
/// `config::lighting::time_of_day::NIGHT_AMBIENT_SHARE`.
const NIGHT_AMBIENT_SHARE: f32 = 0.25;

/// The engine's lighting-matrix SPOT lamp, which `--lamp` stands in front of
/// the face (symbios-avatar `scripts/skin-matrix.py`, its `SPOT` table and
/// the body measures it places the lamp by).
///
/// **Placed by the matrix's measures of the default person**, in the body's
/// own frame - feet at its root, facing `+Z` - and kept there as the body
/// turns or travels ([`follow_lamp`]): a body of another stature is lit from
/// the same place, a little high or low on its face, exactly as the matrix
/// would light it.
mod spot {
    /// How far in front of the nose the lamp stands, metres (`SPOT`
    /// `before_face`).
    pub const BEFORE_FACE: f32 = 2.0;
    /// The lamp's height over the feet: the eyes' (`EYES`).
    pub const EYES: f32 = 1.6035;
    /// Where it is aimed: the nose tip's height over the feet and its reach
    /// in front of the body's axis (`NOSE`, `NOSE_FWD`).
    pub const NOSE: f32 = 1.56;
    pub const NOSE_FWD: f32 = 0.11;
    /// Its brightness and range on the room's scale, and the cone, degrees
    /// from the axis (`SPOT` `brightness`, `range`, `inner`, `outer`).
    pub const BRIGHTNESS: f32 = 17.5;
    pub const RANGE: f32 = 6.0;
    pub const INNER_DEG: f32 = 12.0;
    pub const OUTER_DEG: f32 = 20.0;
    /// The bulb's radius, metres (`SPOT` `size`).
    pub const SIZE: f32 = 0.05;
    /// Overlands' map from a lamp's brightness to its power
    /// (`src/world_builder/light/mod.rs`, `lumens`): the light's range is
    /// lit to `FLOOR_LX` at brightness 1 at `REACH_SHARE` of its range.
    pub const FLOOR_LX: f32 = 40.0;
    pub const REACH_SHARE: f32 = 0.8;

    /// The lamp's power in lumens, as Overlands draws it: about 202,700 lm,
    /// which Bevy spreads as a point light of that power (16,128 cd), so the
    /// nose two metres off is lit to about 3,900 lx - the matrix's 4,000 lx
    /// aim less the range window.
    pub fn lumens() -> f32 {
        let reach = RANGE * REACH_SHARE;
        BRIGHTNESS * 4.0 * std::f32::consts::PI * FLOOR_LX * reach * reach
    }
}

/// Marks the `--lamp` spot light.
#[derive(Component)]
struct Lamp;

/// The lamp's place in the body's own frame: [`spot::BEFORE_FACE`] in front
/// of the nose at eye height, aimed at the nose.
fn lamp_in_body() -> Transform {
    let nose = Vec3::new(0.0, spot::NOSE, spot::NOSE_FWD);
    Transform::from_xyz(0.0, spot::EYES, spot::NOSE_FWD + spot::BEFORE_FACE)
        .looking_at(nose, Vec3::Y)
}

/// Keeps the `--lamp` spot in front of the face as the body turns or travels.
///
/// After both systems that move a body, so the lamp stands where the body
/// is drawn this frame. Written only when it moved.
fn follow_lamp(
    bodies: Query<&Transform, (With<AvatarBody>, Without<Lamp>)>,
    mut lamps: Query<&mut Transform, With<Lamp>>,
) {
    let Some(root) = bodies.iter().next() else {
        return;
    };
    let wanted = root.mul_transform(lamp_in_body());
    for mut lamp in &mut lamps {
        if *lamp != wanted {
            *lamp = wanted;
        }
    }
}

/// A ground plane, a key light and a camera.
///
/// A figure in a void has nothing to be lit against and nothing to cast a
/// shadow on, and a cast shadow is the strongest single cue that a body
/// occupies space. That lesson came from the software renderer; it is the same
/// lesson here.
///
/// **`--lamp` turns it to night** (#64): the key light becomes the moon,
/// mirrored behind the body as the matrix's SPOT shot turns the body from the
/// moon, the fill drops to its night share, and the matrix's spot lamp lights
/// the face. Shadows as Overlands draws them: the moon casts, a lamp does not.
fn stage(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Floor,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(12.0, 12.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.30, 0.31, 0.35),
            perceptual_roughness: 1.0,
            ..default()
        })),
    ));
    let night = flag("--lamp");
    let [r, g, b] = MOON_COLOR;
    commands.spawn((
        DirectionalLight {
            illuminance: if night { 9_000.0 * MOON_SHARE } else { 9_000.0 },
            color: if night {
                Color::srgb(r, g, b)
            } else {
                Color::WHITE
            },
            shadow_maps_enabled: true,
            ..default()
        },
        if night {
            Transform::from_xyz(-3.0, 6.0, -4.0).looking_at(Vec3::ZERO, Vec3::Y)
        } else {
            Transform::from_xyz(3.0, 6.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y)
        },
    ));
    if night {
        commands.spawn((
            Lamp,
            SpotLight {
                color: Color::WHITE,
                intensity: spot::lumens(),
                range: spot::RANGE,
                radius: spot::SIZE,
                shadow_maps_enabled: false,
                inner_angle: spot::INNER_DEG.to_radians(),
                outer_angle: spot::OUTER_DEG.to_radians(),
                ..default()
            },
            lamp_in_body(),
        ));
    }
    commands.spawn((
        Camera3d::default(),
        // **A portrait lens under `--face`, and it is not a nicety** (#13). A
        // face judged through the default 45-degree camera at three head radii
        // is a face photographed with a wide-angle lens from a foot away: the
        // nose is thrown forward, the ears fall away, and the judgement that
        // comes back is about the lens. Portraiture uses 85 mm on full frame
        // for exactly this reason, which is about 24 degrees vertical — so that
        // is what the face framing gets, and the distance in `FACE_BACK` is
        // set against it.
        Projection::from(PerspectiveProjection {
            fov: if flag("--face") {
                24.0f32.to_radians()
            } else {
                PerspectiveProjection::default().fov
            },
            ..default()
        }),
        Framed::default(),
        PanOrbitCamera {
            // The sibling application's bindings, and the reason for them is
            // not only habit. Left-drag is what a GUI uses, so a camera bound
            // to it has to be told to stand down over every window — and the
            // moment a drag crosses a window edge somebody has to decide who
            // owns it. Right and middle are never contested, so they can be
            // allowed through the gate unconditionally.
            button_orbit: MouseButton::Right,
            button_pan: MouseButton::Middle,
            // A stride is almost entirely forward and back, so it is nearly
            // invisible head-on: judged from a default camera this body's walk
            // reads far stiffer than the software renderer's sheet, which
            // includes a side view. That difference is the camera, not the
            // body.
            yaw: Some(value("--yaw").unwrap_or(if flag("--strip") { STRIP_YAW } else { 0.0 })),
            pitch: Some(START_PITCH),
            // A body is a metre or two across and the ground plane is twelve.
            // Without these the wheel zooms straight through a head, or out
            // until the subject is a speck.
            zoom_lower_limit: 0.2,
            zoom_upper_limit: Some(40.0),
            ..default()
        },
        Transform::default(),
        // A fill, because the other instrument has one. The software renderer
        // measures ambient occlusion and lights against it, so a viewer with a
        // single key light reads every downward-facing surface — the underside
        // of a jaw, a hand hanging at the hip — much darker than it does. That
        // is a difference in the lighting rig masquerading as a difference in
        // the body, which is the one thing a second instrument must not
        // manufacture.
        AmbientLight {
            color: Color::srgb(0.62, 0.66, 0.78),
            brightness: if night {
                900.0 * NIGHT_AMBIENT_SHARE
            } else {
                900.0
            },
            affects_lightmapped_meshes: false,
        },
    ));
}

/// The species `--animal` names: itself, or the first of a family, by the names
/// the panel shows, with a hyphen for a space if that is easier to type.
///
/// A name that is neither is a hard stop with both lists printed, for
/// [`pick_clip`]'s reason: a wolf photographed under the name of a bird is worse
/// than no picture.
fn species_called(name: &str) -> &'static Species {
    let plain = |name: &str| name.replace('-', " ").to_lowercase();
    let wanted = plain(name);
    let own = species::ALL
        .iter()
        .find(|species| plain(species.name) == wanted);
    own.or_else(|| {
        let mut families = Family::all().into_iter();
        let family = families.find(|family| plain(family.name()) == wanted)?;
        family.species().next()
    })
    .unwrap_or_else(|| {
        eprintln!("no animal called {name}. There are:");
        for family in Family::all() {
            let names: Vec<&str> = family.species().map(|species| species.name).collect();
            eprintln!("  {}: {}", family.name(), names.join(", "));
        }
        std::process::exit(2);
    })
}

/// The record named on the command line, in an editor holding it.
///
/// The editor spawns the body itself, so the record the panel shows and the
/// body on screen are the same thing from the first frame. There is no second
/// place a record can come from and therefore no way for the two to disagree.
fn starting_editor() -> RecordEditor {
    let args = args();
    let kind = word("--animal")
        .filter(|name| !name.starts_with("--"))
        .map(|name| species_called(&name));
    let archetype = if flag("--animal") {
        Archetype::Animal(kind.map_or_else(AnimalParams::default, AnimalParams::of))
    } else {
        Archetype::default()
    };
    let mut record = AvatarRecord::new("Viewed", archetype);
    if let Some(seed) = args
        .iter()
        .position(|arg| arg == "--seed")
        .and_then(|at| args.get(at + 1))
        .and_then(|seed| seed.parse::<i64>().ok())
    {
        record.reroll(seed);
    }
    // A roll draws a species too, so the one that was named is put back, and a
    // seed is what this one of it is like.
    if let (Archetype::Animal(params), Some(kind)) = (&mut record.archetype, kind) {
        params.become_species(kind);
    }
    // `--mane 0` for a bald judgement shot: hair is the loudest thing on a head
    // and the first thing in the way of judging a jaw, and the panel's controls
    // cannot be dragged by a script. Applied after the reroll so a seeded body
    // keeps everything else it rolled.
    //
    // **It silences all five regions now, not one length** (symbios-avatar
    // #209). It used to set the single `length` axis of a sculpted shell to
    // zero, which was the whole of the hair there was. A head grows hair in five
    // places now, and a flag that only shaved the scalp would leave a beard and
    // a pair of brows over exactly the jaw the flag exists to look at. Its job
    // is unchanged; what "all the hair" means is not.
    //
    // Both layers, because a painted region is hair too: a shaved chin still
    // has stubble drawn into its albedo, and stubble over a jawline is the same
    // obstruction at the same framing.
    if let Some(mane) = value("--mane") {
        if mane <= 0.0 {
            record.hair = symbios_avatar::HairRecord::bald();
        } else {
            // Anything above zero scales what the record already asked for,
            // rather than replacing it: a body keeps its own haircut and wears
            // less of it.
            for cut in [
                &mut record.hair.scalp.cut,
                &mut record.hair.brows.cut,
                &mut record.hair.moustache.cut,
                &mut record.hair.chin.cut,
                &mut record.hair.flanks.cut,
            ] {
                cut.length = (cut.length * mane).clamp(0.0, 1.0);
            }
        }
        record.sanitize();
    }
    if hair_styles(&mut record.hair) {
        record.sanitize();
    }
    if outfit_flags(&mut record.outfit) {
        record.sanitize();
    }
    record.extras.extend(extra_flags());
    record.sanitize();
    record = set_flags(record);
    // `--melanin 1`: one complexion of the lighting matrix (#64). After the
    // reroll, so a seeded body keeps everything else it rolled.
    if let Some(melanin) = value("--melanin") {
        record.skin.melanin = melanin.clamp(0.0, 1.0);
        record.sanitize();
    }
    let mut editor = RecordEditor::new(record);
    editor.open = windows_wanted();
    editor
}

/// `--sleeve`, `--leg`, `--top-colour`, `--trousers-colour`, `--top-texture`
/// and `--trousers-texture`, onto the outfit (#50) — the engine's render
/// example's flags, spelled the same, so one command line asks both
/// instruments for the same clothes.
///
/// A length is a share of the limb or one of the old cut names; a colour is
/// three sRGB channels, `r,g,b`; a texture is a surface's wire name, then
/// optionally its tiles per metre and its turn in degrees, `Fabric,6,45`.
/// Applied after `--seed`, so a rolled body can be given one garment to judge.
/// Returns whether anything was set.
fn outfit_flags(outfit: &mut symbios_avatar::OutfitParams) -> bool {
    use symbios_avatar::dress::{CALF, FOREARM, SHORTS};
    use symbios_avatar::{GarmentTexture, SurfaceConfig};
    let length = |flag: &str, names: &[(&str, f32)]| -> Option<f32> {
        let given = word(flag)?;
        let named = names
            .iter()
            .find(|(name, _)| *name == given)
            .map(|(_, length)| *length);
        let Some(length) = named.or_else(|| given.parse::<f32>().ok()) else {
            let known: Vec<&str> = names.iter().map(|(name, _)| *name).collect();
            eprintln!("unknown {flag} {given}: expected a length or one of {known:?}");
            std::process::exit(1);
        };
        Some(length)
    };
    let colour = |flag: &str| -> Option<[f32; 3]> {
        let channels: Vec<f32> = word(flag)?
            .split(',')
            .filter_map(|channel| channel.trim().parse().ok())
            .collect();
        let [r, g, b] = channels[..] else {
            eprintln!("{flag} takes three sRGB channels, r,g,b");
            std::process::exit(1);
        };
        Some([r, g, b])
    };
    let texture = |flag: &str| -> Option<GarmentTexture> {
        let given = word(flag)?;
        let mut parts = given.split(',');
        let name = parts.next().unwrap_or_default().trim();
        let Some(surface) = SurfaceConfig::named(name) else {
            eprintln!(
                "unknown {flag} {name}: expected one of {}",
                SurfaceConfig::NAMES.join(", ")
            );
            std::process::exit(1);
        };
        let mut texture = GarmentTexture::new(surface);
        if let Some(scale) = parts.next().and_then(|s| s.trim().parse().ok()) {
            texture.scale = scale;
        }
        if let Some(turn) = parts.next().and_then(|s| s.trim().parse().ok()) {
            texture.rotation = turn;
        }
        Some(texture)
    };
    let mut set = false;
    if let Some(sleeve) = length(
        "--sleeve",
        &[("bare", 0.0), ("forearm", FOREARM), ("wrist", 1.0)],
    ) {
        outfit.top.length = sleeve;
        set = true;
    }
    if let Some(leg) = length(
        "--leg",
        &[("shorts", SHORTS), ("calf", CALF), ("ankle", 1.0)],
    ) {
        outfit.trousers.length = leg;
        set = true;
    }
    for (flag, garment) in [
        ("--top-colour", &mut outfit.top),
        ("--trousers-colour", &mut outfit.trousers),
    ] {
        if let Some(colour) = colour(flag) {
            garment.colour = colour;
            set = true;
        }
    }
    for (flag, garment) in [
        ("--top-texture", &mut outfit.top),
        ("--trousers-texture", &mut outfit.trousers),
    ] {
        if let Some(texture) = texture(flag) {
            garment.texture = Some(texture);
            set = true;
        }
    }
    set
}

/// The style named after `flag` and the axis after that, if given.
///
/// An unknown name is a mistake in a command, so it stops the run and lists what
/// the flag takes rather than quietly drawing the default.
fn style_flag(flag: &str, names: &[&str]) -> Option<(String, f32)> {
    let args = args();
    let at = args.iter().position(|arg| arg == flag)?;
    let Some(name) = args.get(at + 1) else {
        eprintln!("{flag} takes a style: {}", names.join(", "));
        std::process::exit(1);
    };
    let axis = args
        .get(at + 2)
        .and_then(|axis| axis.parse::<f32>().ok())
        .unwrap_or(0.5);
    Some((name.clone(), axis))
}

/// Every value given for a flag that may be given more than once.
fn words(flag: &str) -> Vec<String> {
    let args = args();
    args.windows(2)
        .filter(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
        .collect()
}

/// `--extra horns/devil/curve=2`: a piece by its kind, then its style and any
/// of its sliders by name. Given once for each piece.
fn extra_flags() -> Vec<symbios_avatar::Extra> {
    use symbios_avatar::extras::{Slider, animal_kinds, kinds};
    // A person's and an animal's both: a mane is no person's, a halo no beast's.
    let known: Vec<_> = kinds().chain(animal_kinds()).collect();
    words("--extra")
        .iter()
        .map(|spec| {
            let mut parts = spec.split('/');
            let kind = parts.next().unwrap_or_default();
            if !known.iter().any(|known| known.name == kind) {
                let mut known: Vec<&str> = known.iter().map(|known| known.name).collect();
                known.sort_unstable();
                known.dedup();
                eprintln!("--extra {kind}: not one of {}", known.join(", "));
                std::process::exit(1);
            }
            let mut piece = symbios_avatar::Extra::new(kind, "");
            for part in parts {
                let Some((name, value)) = part.split_once('=') else {
                    part.clone_into(&mut piece.style);
                    continue;
                };
                let slider = Slider::ALL
                    .into_iter()
                    .find(|slider| format!("{slider:?}").eq_ignore_ascii_case(name));
                let (Some(slider), Ok(value)) = (slider, value.parse::<f32>()) else {
                    eprintln!("--extra {spec}: {part} is no slider and its number");
                    std::process::exit(1);
                };
                *piece.at_mut(slider) = value;
            }
            piece
        })
        .collect()
}

/// `--set outfit.over.style=coat`: any one field of the record, by the path it
/// is stored under. Given once for each field, and after every other flag.
///
/// The record's own wire form is what makes this one function and not a flag
/// for each slider: a slider the engine adds next year can be shot by its name.
/// A number is as the panel shows it, though the record stores thousandths.
fn set_flags(record: AvatarRecord) -> AvatarRecord {
    let asked = words("--set");
    if asked.is_empty() {
        return record;
    }
    let refuse = |what: &str| -> ! {
        eprintln!("--set {what}");
        std::process::exit(1);
    };
    let mut wire = serde_json::to_value(&record).expect("a record has a wire form");
    for ask in &asked {
        let Some((path, value)) = ask.split_once('=') else {
            refuse(&format!("{ask}: takes a path and a value, path=value"));
        };
        let slot = path.split('.').try_fold(&mut wire, |at, key| {
            if let Ok(place) = key.parse::<usize>() {
                return at.get_mut(place);
            }
            at.get_mut(key)
        });
        let Some(slot) = slot else {
            refuse(&format!("{ask}: the record has no {path}"));
        };
        *slot = match value.parse::<f64>() {
            Err(_) => serde_json::Value::from(value),
            // A whole number of years, and the one field that is.
            Ok(years) if path.ends_with("age") => whole(years),
            Ok(number) => whole(number * 1000.0),
        };
    }
    match serde_json::from_value::<AvatarRecord>(wire) {
        Ok(mut record) => {
            record.sanitize();
            record
        }
        Err(error) => refuse(&error.to_string()),
    }
}

/// The nearest whole number, as the wire keeps its numbers.
fn whole(number: f64) -> serde_json::Value {
    // Out of range is held at the nearest end by the cast, and a record is
    // sanitized after it is read.
    #[allow(clippy::cast_possible_truncation)]
    let whole = number.round() as i64;
    whole.into()
}

/// Refuses a style name `flag` does not take.
fn unknown_style(flag: &str, name: &str, names: &[&str]) -> ! {
    eprintln!(
        "unknown {flag} style {name}: expected one of {}",
        names.join(", ")
    );
    std::process::exit(1);
}

/// `--scalp`, `--brow`, `--moustache`, `--chin` and `--flanks`, onto the hair.
///
/// Set on the record's stored form, by name, so that a style the engine adds
/// needs no line here; and refused by the engine's own `NAMES`, so the message
/// cannot fall behind the catalogue. Returns whether anything was set.
fn hair_styles(hair: &mut symbios_avatar::HairRecord) -> bool {
    use symbios_avatar::{BrowStyle, ChinStyle, FlankStyle, MoustacheStyle, ScalpStyle};
    // Every axis any style carries: a style reads its own and leaves the rest.
    const AXES: [&str; 16] = [
        "fringe", "weight", "tail", "curl", "volume", "length", "height", "size", "rows", "point",
        "twist", "sweep", "ride", "flare", "drop", "reach",
    ];
    let mut wire = serde_json::to_value(&*hair).expect("hair has a wire form");
    let mut set = false;
    for (flag, region, names) in [
        ("--scalp", "scalp", ScalpStyle::NAMES),
        ("--brow", "brows", BrowStyle::NAMES),
        ("--moustache", "moustache", MoustacheStyle::NAMES),
        ("--chin", "chin", ChinStyle::NAMES),
        ("--flanks", "flanks", FlankStyle::NAMES),
    ] {
        let Some((name, axis)) = style_flag(flag, names) else {
            continue;
        };
        let name = match name.as_str() {
            "tied" => "tied_back",
            "slick" => "slick_back",
            "full" if flag == "--flanks" => "full_connect",
            other => other,
        };
        if !names.contains(&name) {
            unknown_style(flag, name, names);
        }
        let mut style = serde_json::json!({ "name": name });
        for own in AXES {
            style[own] = whole(f64::from(axis) * 1000.0);
        }
        wire[region]["style"] = style;
        set = true;
    }
    if set {
        *hair = serde_json::from_value(wire).expect("a known style reads back");
    }
    set
}

/// What the body starts out doing, from the command line.
///
/// The flags survive the motion window rather than being replaced by it: a
/// still is captured by a command, and a command cannot click.
fn starting_animator() -> Animator {
    let live = !flag("--still");
    let mut animator = Animator::default();
    animator.open = windows_wanted();
    // Asking for a pattern is asking for it to be walked: a gait named and not
    // running is the rest pose, which is what `--gait standing` gives anyway.
    animator.walking = flag("--walk") || word("--gait").is_some();
    if let Some(name) = word("--gait") {
        let Some(kind) = GaitKind::named(&name) else {
            eprintln!("no gait called {name}. The patterns are:");
            for kind in GaitKind::ALL {
                eprintln!("  {}", kind.label());
            }
            eprintln!("a humanoid's run is a clip: --clip Jog, --clip Sprint");
            std::process::exit(1);
        };
        animator.gait = kind;
    }
    // Both from the same place the window's sliders write, and both left at the
    // resource's own default when they are not given: a flag that silently
    // re-tuned a gait would make every capture incomparable with every other.
    // `--cadence` NAMES a cadence; left off, the cursor runs at the one the
    // speed implies, which is what makes the stride and the clock agree.
    animator.cadence = value("--cadence");
    animator.pace = value("--pace").unwrap_or(animator.pace);
    // **The speed axis's own number, and the one the engine actually wants.**
    // `--pace` is kept as the older way in and converts to this; naming a speed
    // says the thing directly, which is what a comparison against an
    // application — whose bodies travel in metres a second — has to be able to
    // do. Either way the body has to be told to walk.
    animator.speed = value("--speed");
    animator.walking |= animator.speed.is_some() || flag("--travel");
    // **Which way the body travels against its facing, and how fast it
    // turns** (engine #361, #362) — the window's two sliders, from the command
    // line so a strip can be taken of a strafe, a back-up or a turn on the
    // spot. A turn alone walks no gait of its own: the engine steps a body
    // round where it stands once its turn is fast enough.
    animator.heading = value("--heading").unwrap_or(animator.heading);
    animator.turn = value("--turn").unwrap_or(animator.turn);
    animator.pace_response = value("--pace-response").unwrap_or(animator.pace_response);
    // So a captured frame can be placed in the cycle rather than wherever the
    // twelfth frame happened to land. Judging a gait from one arbitrary phase
    // is how a walk gets called stiff when it has only ever been seen at
    // mid-stance.
    animator.cycle = value("--phase").unwrap_or(0.0);
    animator.scrub = value("--phase").is_some();
    // A blink is stochastic, so a single captured frame almost never catches
    // one. `--closure` holds the lids at a chosen point instead, which is what
    // makes the geometry path checkable from a still.
    animator.blinking = live && value("--closure").is_none();
    animator.closure = value("--closure").unwrap_or(0.0);
    // Talking is opt-in where blinking is opt-out: a body at rest blinks, but
    // a body that mutters to itself in every screenshot would be the viewer
    // manufacturing motion nobody asked to judge. `--open` holds the jaw at an
    // angle instead, exactly as `--closure` holds the lids.
    animator.talking = flag("--talk");
    animator.opening = value("--open").unwrap_or(0.0);
    // Same reason: a target that moves with the clock cannot be captured twice
    // at the same place, so a still cannot show what the gaze did without one.
    animator.tracking = live && value("--gaze").is_none();
    animator.gaze_angle = value("--gaze").unwrap_or(0.0);
    animator.grade = value("--grade").or_else(|| value("--slope")).unwrap_or(0.0);
    animator.camber = value("--camber").unwrap_or(0.0);
    // **A jump is the one motion that cannot be judged from a table** (engine
    // #243): the numbers say the wind-up, the flight and the landing MEET, and
    // a body can meet at every seam and still read as three animations played
    // in a row. `--phase` scrubs it, exactly as it scrubs a gait.
    // A swim, on the same cycle as everything else: `--cadence` is how fast it
    // strokes and `--phase` holds it still, exactly as for a walk.
    animator.swim = value("--swim").map(|pace| symbios_avatar::Swim::at(0.0).toward(pace));
    // A procedural gesture by the baked roster's own name, so `--gesture
    // Greeting` and `--clip Greeting` show the two answers to the same question.
    // `--phase` holds the gesture where it holds the gait: one flag, because the
    // whole point of scrubbing is to look at one instant of the BODY. A beast's
    // `--gesture Sit` or `"Lie Down"` is a state its driver plays at its own
    // pace (#53), and `--phase` poses that state at a point of its way down.
    animator.gesture = word("--gesture").map(|name| (name, value("--phase").unwrap_or(0.0)));
    animator.leap = value("--leap")
        .map(symbios_avatar::Leap::to_height)
        .or_else(|| value("--fall").map(symbios_avatar::Leap::falling))
        .or_else(|| {
            value("--ledge").map(|drop| {
                symbios_avatar::Leap::off_a_ledge(
                    symbios_avatar::Leap::to_height(0.3).launch(),
                    drop,
                )
            })
        });
    // An animal with wings in the air (engine #424), by the motion window's own
    // names for the modes: `--fly takeoff` pushes off and leads into a flap
    // as the window does, and `--fly glide` or `flare` holds that mode for a
    // capture. A body with no wings is let go of it, as in the window.
    animator.flying.mode = word("--fly").and_then(|name| {
        use symbios_avatar::anim::FlightMode;
        Some(match name.replace(['-', ' '], "").as_str() {
            "takeoff" => FlightMode::Takeoff,
            "flap" => FlightMode::Flap,
            "glide" => FlightMode::Glide,
            "soar" => FlightMode::Soar,
            "dive" => FlightMode::Dive,
            "flare" => FlightMode::Flare,
            "land" => FlightMode::Land,
            _ => return None,
        })
    });
    animator.layered = flag("--layer");
    // A strip is a set of stills taken by a machine, so everything stochastic
    // is held: a blink caught in one cell of a sheet reads as a defect, a
    // wandering gaze makes two columns incomparable, and a source transition
    // smoothed by the blend would put the previous sample's pose into this
    // sample's capture. The plan drives cycle, pace and source per frame.
    if word("--strip").is_some() {
        animator.walking = true;
        animator.scrub = true;
        animator.blinking = false;
        animator.tracking = false;
        animator.blend = 0.0;
    }
    animator
}

/// Points the animator at a clip named on the command line.
///
/// A startup system rather than part of [`starting_animator`], because the clip
/// set is a resource this crate inserts and the flags are parsed before any of
/// it exists. Naming a clip that is not there is a hard stop with the list
/// printed: a viewer that quietly ignored the flag would photograph the
/// procedural gait and label it the import, which is the one mistake a
/// comparison must not make.
fn pick_clip(clips: Res<Clips>, mut animator: ResMut<Animator>) {
    let Some(wanted) = word("--clip") else {
        return;
    };
    let Some(which) = clips.0.names().iter().position(|name| *name == wanted) else {
        eprintln!("no clip called {wanted}. This build carries:");
        for name in clips.0.names() {
            eprintln!("  {name}");
        }
        std::process::exit(1);
    };
    animator.clip = Some(which);
}

/// Whether the windows should be on screen at all.
///
/// A captured frame must be a body, a light and a camera and nothing else, so
/// under `--shot` they never open rather than being hidden at the moment of
/// capture. `--bare` is the same promise for a live session.
fn windows_wanted() -> bool {
    !flag("--bare") && !flag("--shot") && !flag("--strip")
}

/// Frames the camera on the body, once, and again when `F` asks.
///
/// A beast is longer than it is tall, so the frame is sized on the body
/// that exists rather than on a guess about height.
///
/// **The camera is never moved by an edit**, and getting that wrong is what
/// this system was written twice for. A body is destroyed and rebuilt on every
/// step of a slider, so anything keyed on a new body being there is keyed on
/// the record being edited. The first version re-centred on every rebuild, on
/// the argument that a body should not walk out of frame as its height is taken
/// across its range — which sounds reasonable and is wrong in the hand: it
/// throws away the viewer's pan several times a second while an axis is being
/// dragged, and a view that moves while you are changing something else is a
/// view you cannot judge from. Nothing about a record's contents is the
/// camera's business.
///
/// So it frames the first body and then leaves the camera to whoever is holding
/// the mouse. `F` re-frames on demand, which is the whole of what the automatic
/// version was for and costs a keypress at the moment somebody actually wants
/// it.
fn frame_on_body(
    bodies: Query<&AvatarBody>,
    mut cameras: Query<(&mut PanOrbitCamera, &mut Framed)>,
) {
    let Some(body) = bodies.iter().next() else {
        return;
    };
    let (lo, hi) = body.avatar.parts.body.bounds();
    // The head's own joint, when `--face` asked for it: its position is the
    // focus and its radius sets the distance, so the framing follows a head
    // that `head_size` or a composite has resized rather than a constant
    // somebody would have to re-tune (#13).
    let face = flag("--face")
        .then(|| {
            let rig = &body.avatar.rig;
            rig.in_zone(symbios_avatar::Zone::Head)
                .first()
                .map(|&head| (rig.joints[head].position, rig.joints[head].radius))
        })
        .flatten();
    for (mut camera, mut framed) in &mut cameras {
        if framed.done && !framed.asked {
            continue;
        }
        // Both halves of each pair AND `force_update`, which is the crate's own
        // door for writing its state directly. Without it the camera never
        // moves at all: it decides there is work to do by comparing each value
        // against its target, so snapping the two together is indistinguishable
        // from having already arrived — the transform stays wherever
        // initialisation left it, and the first version of this fix put the
        // camera on the floor between the body's feet.
        camera.target_focus = match face {
            Some((at, _)) => at,
            None => (lo + hi) * 0.5,
        };
        camera.focus = camera.target_focus;
        camera.target_radius = match face {
            Some((_, radius)) => radius * FACE_BACK,
            None => (hi - lo).max_element().max(0.2) * START_BACK,
        };
        camera.radius = Some(camera.target_radius);
        camera.force_update = true;
        framed.done = true;
        framed.asked = false;
    }
}

/// Keeps the camera and the windows from fighting over the pointer.
///
/// The camera crate ships a `bevy_egui` feature that would do this, and it is
/// deliberately not enabled — the sibling application found its gate to be
/// all-or-nothing and privately scheduled, which left a right-drag dead the
/// moment it crossed a GUI window. This is that application's replacement, and
/// it is three rules:
///
/// - a **held right or middle button always drives the camera**, so an orbit or
///   a pan never dies because the drag started over a window or crossed one
/// - **scroll-zoom stays blocked while a window wants the pointer**, because
///   the wheel is how egui scrolls its own panels
/// - the gate looks at the **previous frame as well as this one**, because
///   `egui_wants_pointer_input` flips true one frame late on a click into a window —
///   without that, the first frame of every click on a slider also orbits
fn gate_camera_on_gui(
    mut contexts: Query<&mut bevy_egui::EguiContext>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut cameras: Query<&mut PanOrbitCamera>,
    mut wanted_last_frame: Local<bool>,
) {
    let mut wants = false;
    for mut context in &mut contexts {
        let context = context.get_mut();
        wants |= context.egui_wants_pointer_input() || context.egui_wants_keyboard_input();
    }
    let enable = mouse.any_pressed([MouseButton::Right, MouseButton::Middle])
        || (!wants && !*wanted_last_frame);
    *wanted_last_frame = wants;
    for mut camera in &mut cameras {
        // Written only when it changes: assigning every frame dirties the
        // component and defeats the crate's own change detection.
        if camera.enabled != enable {
            camera.enabled = enable;
        }
    }
}

/// Every key the viewer answers to, behind one guard.
///
/// One system rather than five, because the guard is the interesting part and
/// repeating it five times is five chances to forget it. Every shortcut is dead
/// while egui wants the keyboard: without that, typing a name into the record
/// panel walks the body on the `w`, hides both windows on the `h`, and re-rolls
/// the seed on the space bar.
///
/// - `F` frames the camera on the body again. The only thing that moves the
///   camera other than a hand on the mouse, and it takes a keypress precisely so
///   that editing a record never does.
/// - `W` walks while it is held. Kept alongside the motion window's own toggle
///   because a key is faster than reaching for one, and read on press and
///   release rather than as "walking = pressed" — the latter would overwrite
///   the window's toggle sixty times a second with a key nobody is touching.
/// - `Space` re-rolls to the NEXT seed, honouring the panel's locks. Not a seed
///   off the clock, which is a body nobody can go back to: the number that
///   produced it is discarded the moment the next press happens, so "the one
///   three re-rolls ago had the jaw I meant" is unanswerable. The panel has
///   somewhere to put the number now, and shows it.
/// - `H` hides and shows both windows together, because the promise is about
///   what a judgement image contains and half a GUI in a picture is still a GUI
///   in a picture.
/// - `B` prints what the body costs, against the budget it is judged by.
/// - `P` asks for a picture; [`shoot`] owns the rest, because a capture that
///   must not contain a window cannot happen on the frame the key was read.
fn shortcuts(
    mut contexts: bevy_egui::EguiContexts,
    keys: Res<ButtonInput<KeyCode>>,
    mut editor: ResMut<RecordEditor>,
    mut animator: ResMut<Animator>,
    mut shot: ResMut<Shot>,
    mut framed: Query<&mut Framed>,
    bodies: Query<&AvatarBody>,
) {
    if typing(&mut contexts) {
        return;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        for mut framed in &mut framed {
            framed.asked = true;
        }
    }
    if keys.just_pressed(KeyCode::KeyW) {
        animator.walking = true;
    }
    if keys.just_released(KeyCode::KeyW) {
        animator.walking = false;
    }
    if keys.just_pressed(KeyCode::Space) {
        let next = editor.record.seed.wrapping_add(1);
        editor.reroll(next);
    }
    if keys.just_pressed(KeyCode::KeyH) {
        let showing = !editor.open;
        editor.open = showing;
        animator.open = showing;
    }
    if keys.just_pressed(KeyCode::KeyB) {
        for body in &bodies {
            let budget = body.avatar.budget;
            info!(
                "{} tris / {}, {} draws / 3, {} joints, {} KiB texture",
                budget.tris,
                triangle_ceiling(&editor.record.archetype),
                budget.meshes,
                budget.joints,
                budget.texture_bytes / 1024
            );
        }
    }
    if keys.just_pressed(KeyCode::KeyP) && shot.pending.is_none() && shot.reopen == 0 {
        shot.restore = editor.open;
        editor.open = false;
        animator.open = false;
        shot.pending = Some((String::from("viewer.png"), CLEAR));
    }
}

/// Whether a GUI window is taking the keyboard.
fn typing(contexts: &mut bevy_egui::EguiContexts) -> bool {
    contexts
        .ctx_mut()
        .is_ok_and(|context| context.egui_wants_keyboard_input())
}

/// Whether a screenshot has been asked for, and how long to wait for it.
///
/// A body does not appear, it *arrives*: nothing at all, then a draft built at
/// a quarter atlas, then the real one, each landing off the compute pool
/// whenever it lands. None of that is a number of frames, so [`Shot`] does not
/// guess at one — it watches for the finished body and only then starts
/// counting.
#[derive(Resource, Default)]
struct Shot {
    /// Frames spent on the current wait — for the scene, then for the file.
    ///
    /// Restarted at the capture, because the two waits are separate budgets:
    /// a scene that took its time is not a reason to give up on the file.
    frames: u32,
    /// The frame the scene was first seen finished, once it has been.
    ready: Option<u32>,
    taken: bool,
    /// A picture `P` asked for, held until the windows are off the screen.
    ///
    /// Not a nicety. A judgement image with a UI in it is an image nobody can
    /// compare against the software renderer's sheet, and hiding a window in
    /// the same frame as the capture does not work — egui has already drawn by
    /// the time a key is read, so the picture would still have it in.
    pending: Option<(String, u32)>,
    /// Frames left before hidden windows go back up.
    reopen: u32,
    /// Whether the windows were open before a pending shot hid them.
    restore: bool,
}

/// Saves a picture and quits, for `--shot <path>`.
///
/// Not a convenience. A renderer that has only ever been compiled is a
/// renderer nobody has looked through, and this crate exists to be looked
/// through. `P` does the same thing without quitting.
fn shoot(
    mut commands: Commands,
    mut state: ResMut<Shot>,
    mut editor: ResMut<RecordEditor>,
    mut animator: ResMut<Animator>,
    bodies: Query<&AvatarBody>,
    mut exit: MessageWriter<AppExit>,
) {
    let args = args();
    let asked = args
        .iter()
        .position(|arg| arg == "--shot")
        .and_then(|at| args.get(at + 1));

    // Put back a frame *after* the capture rather than in the same one. Which
    // side of `Update` the egui pass runs is not this example's to know, and
    // guessing wrong puts a window back into the picture it was hidden for.
    if state.reopen > 0 {
        state.reopen -= 1;
        if state.reopen == 0 {
            editor.open = state.restore;
            animator.open = state.restore;
        }
        return;
    }
    if let Some((path, wait)) = state.pending.take() {
        if wait > 0 {
            state.pending = Some((path, wait - 1));
        } else {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            state.reopen = CLEAR;
        }
        return;
    }

    let Some(path) = asked else { return };
    state.frames += 1;

    if state.taken {
        // Waiting for the file, not counting frames to it. A capture is read
        // back across frames and then written on a task pool thread, and the
        // first version of this quit three frames after asking and produced no
        // picture at all — which looks exactly like a renderer that drew
        // nothing.
        if std::path::Path::new(path).exists() || state.frames > GIVE_UP {
            exit.write(AppExit::Success);
        }
        return;
    }

    // **Wait for the scene, not for a number** (#24). The old version counted
    // twelve frames from startup and photographed whatever was there, which on
    // one run was a body still missing its hair, eyes and cloth. Two conditions
    // and both are needed: the editor says the finished body has landed — not
    // an outstanding edit, not a build still on the pool, not the draft atlas —
    // and a body is actually in the world, because the editor sets that flag on
    // the frame it *asks* for the spawn and the entity arrives a frame later.
    if state.ready.is_none() && editor.settled() && !bodies.is_empty() {
        state.ready = Some(state.frames);
    }
    let waited = match state.ready {
        Some(at) => state.frames - at >= SETTLE,
        // Never settles for a record that describes no body. Photograph the
        // room anyway rather than hang: an empty picture is a report, and the
        // panel has already said in words what went wrong.
        None => state.frames > GIVE_UP,
    };
    if !waited {
        return;
    }

    state.taken = true;
    // A fresh budget for the second wait — see [`Shot::frames`].
    state.frames = 0;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.clone()));
}

/// Where the strip capture is, and everything it has decided.
///
/// Only inserted under `--strip`, so every strip system is inert in a live
/// session at the cost of an `Option` in its signature.
#[derive(Resource)]
struct StripState {
    /// Where the stitched sheet goes.
    out: String,
    /// Every capture, in order, and the sheet's shape.
    plan: StripPlan,
    /// One line per row, printed as the legend beside the finished sheet.
    legend: Vec<String>,
    /// The next sample to capture, as an index into the plan.
    next: usize,
    /// Where in the capture of one sample the machine is.
    doing: StripStage,
    /// Frames spent on the current wait.
    frames: u32,
    /// The frame the scene was first seen finished, once it has been.
    ready: Option<u32>,
}

/// The strip capture's little machine, one sample at a time.
enum StripStage {
    /// Waiting for the body to finish arriving, once, before any capture.
    Scene,
    /// A sample has been written onto the animator; letting it render.
    Apply(u32),
    /// A screenshot has been asked for; waiting for its file to exist.
    File,
    /// The file exists; letting the writer finish before reading it back.
    Seal(u32),
}

/// Builds the strip plan from the flags, or does nothing without `--strip`.
///
/// A startup system chained after [`pick_clip`], because the reference row is
/// whatever clip that system resolved. Bad flags are a hard stop with the
/// reason printed, exactly as an unknown clip is: a strip taken with half the
/// asked-for rows would be an instrument quietly answering a different
/// question.
fn plan_strip(mut commands: Commands, clips: Res<Clips>, animator: Res<Animator>) {
    let Some(out) = word("--strip") else {
        return;
    };
    if flag("--shot") {
        eprintln!("--strip and --shot both capture and quit; ask for one");
        std::process::exit(1);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a frame count is a small positive integer"
    )]
    let frames = value("--frames").unwrap_or(8.0) as usize;
    if frames < 2 {
        eprintln!("a strip of {frames} frames cannot show motion; give --frames at least 2");
        std::process::exit(1);
    }
    let ablate = flag("--norelevel");

    let (plan, mut legend) = if let Some(step) = word("--profile").or_else(|| word("--accel")) {
        let Some((from, to)) = step
            .split_once(':')
            .and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)))
        else {
            eprintln!("--profile wants from:to, e.g. --profile 1.0:1.8");
            std::process::exit(1);
        };
        if word("--clip").is_some() {
            eprintln!("a speed-step strip has no reference row: a baked clip has no pace to step");
            std::process::exit(1);
        }
        let step = PaceStep {
            from,
            to,
            // **Raw by default since #43, and the old default's premise has
            // expired.** It used to pre-smooth the step over 0.016 s to imitate
            // the consuming app's chassis, which assigns velocity rather than
            // damping it. The driver now eases the pace itself, so a strip that
            // arrived pre-smoothed would be photographing this instrument's own
            // filter instead of the engine's. `--ramp` still bends the input for
            // a caller who wants to; `--pace-response` is the knob that moves
            // the easing being judged.
            ramp: value("--ramp").unwrap_or(0.0),
        };
        let clock = AccelClock {
            span: value("--span").unwrap_or(1.0),
            // The PLAN's clock, not the body's. A speed-step strip's columns
            // are wall-clock samples and the body is held still at each one, so
            // this only decides how far the cursor has moved between columns —
            // which is why it stays a plain number where the live cursor now
            // takes its rate from the speed.
            cadence: animator.cadence.unwrap_or(STRIP_CADENCE),
        };
        let mut rows = vec![true];
        if ablate {
            rows.push(false);
        }
        let legend: Vec<String> = rows
            .iter()
            .map(|&level| {
                format!(
                    "procedural gait, pace {from:.2} stepping to {to:.2} over {:.3}s{}",
                    step.ramp,
                    if level {
                        ""
                    } else {
                        ", head-level bargain OFF"
                    }
                )
            })
            .collect();
        (StripPlan::accel(&rows, frames, step, clock), legend)
    } else {
        let mut rows = vec![Row::Gait { head_level: true }];
        if ablate {
            rows.push(Row::Gait { head_level: false });
        }
        // The reference row defaults to the baked `Walk` — of the looping
        // clips it is one of two that close cleanly at the wrap (the engine's
        // docs/clips.md) — and `--clip` names another. In strip mode a clip is
        // a REFERENCE ROW rather than the gait's replacement.
        let reference = (!flag("--noref")).then(|| {
            animator
                .clip
                .or_else(|| clips.0.names().iter().position(|name| *name == "Walk"))
        });
        if let Some(Some(index)) = reference {
            rows.push(Row::Clip {
                index,
                // A clip's frame 0 is whatever its author exported first, so
                // its origin needs shifting onto the gait's own zero — found
                // once per clip by eye and then passed here.
                align: value("--align").unwrap_or(0.0),
            });
        }
        let pace = animator.pace;
        let legend = rows
            .iter()
            .map(|row| match *row {
                Row::Gait { head_level: true } => format!("procedural gait, pace {pace:.2}"),
                Row::Gait { head_level: false } => {
                    format!("procedural gait, pace {pace:.2}, head-level bargain OFF")
                }
                Row::Clip { index, align } => format!(
                    "reference clip '{}', origin shifted {align:.2}",
                    clips.0.names()[index]
                ),
            })
            .collect();
        (StripPlan::cycle(rows, frames, pace), legend)
    };
    legend.insert(0, format!("{} columns, top to bottom:", plan.frames));
    commands.insert_resource(StripState {
        out,
        plan,
        legend,
        next: 0,
        doing: StripStage::Scene,
        frames: 0,
        ready: None,
    });
}

/// Where sample `at`'s captured frame lives until the sheet is stitched.
fn strip_frame_path(out: &str, at: usize) -> String {
    format!("{out}.frame{at:03}.png")
}

/// Writes one sample of the plan onto the animator.
///
/// The plan is the only author of these fields during a strip, which is what
/// makes a sheet reproducible: nothing a hand could have touched decides what
/// a cell holds.
fn hold_sample(animator: &mut Animator, sample: &Sample) {
    animator.scrub = true;
    animator.cycle = sample.cycle;
    animator.pace = sample.pace;
    animator.head_level = sample.head_level;
    animator.clip = sample.clip;
    // A clip row is the clip alone — the honest reference is the import as
    // baked, not the import fighting the gait. A gait row is the gait alone.
    animator.walking = sample.clip.is_none();
    animator.layered = false;
}

/// Captures every sample of the plan, stitches the sheet, and quits.
///
/// The same shape as [`shoot`] — wait for the scene, capture, wait for the
/// file — run once per sample, with the animator rewritten between captures.
/// Every capture goes to a fresh path and any leftover file is removed first,
/// because a capture to a path that already exists may never be written and a
/// stale frame in a sheet is a lie with a timestamp.
fn strip(
    mut commands: Commands,
    state: Option<ResMut<StripState>>,
    mut animator: ResMut<Animator>,
    editor: Res<RecordEditor>,
    bodies: Query<&AvatarBody>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut state) = state else {
        return;
    };
    state.frames += 1;
    match state.doing {
        StripStage::Scene => {
            // The same two conditions `shoot` waits on, for the same reasons:
            // the editor says the finished body landed, and it is in the world.
            if state.ready.is_none() && editor.settled() && !bodies.is_empty() {
                state.ready = Some(state.frames);
            }
            let waited = if let Some(at) = state.ready {
                state.frames - at >= SETTLE
            } else {
                if state.frames > GIVE_UP {
                    eprintln!("no body arrived to take a strip of");
                    exit.write(AppExit::error());
                }
                false
            };
            if waited {
                let sample = state.plan.samples[state.next];
                hold_sample(&mut animator, &sample);
                state.doing = StripStage::Apply(STRIP_APPLY);
            }
        }
        StripStage::Apply(left) => {
            if left > 0 {
                state.doing = StripStage::Apply(left - 1);
            } else {
                let path = strip_frame_path(&state.out, state.next);
                // A capture quits early on a path that already EXISTS, so a
                // leftover from a previous run would freeze this sample at
                // whatever that run held.
                let _ = std::fs::remove_file(&path);
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
                state.doing = StripStage::File;
                state.frames = 0;
            }
        }
        StripStage::File => {
            if std::path::Path::new(&strip_frame_path(&state.out, state.next)).exists() {
                state.doing = StripStage::Seal(STRIP_SEAL);
            } else if state.frames > GIVE_UP {
                eprintln!("frame {} of the strip never arrived", state.next);
                exit.write(AppExit::error());
            }
        }
        StripStage::Seal(left) => {
            if left > 0 {
                state.doing = StripStage::Seal(left - 1);
            } else if state.next + 1 == state.plan.samples.len() {
                match stitch_sheet(&state) {
                    Ok(()) => {
                        for line in &state.legend {
                            println!("{line}");
                        }
                        println!("{}", state.out);
                        exit.write(AppExit::Success);
                    }
                    Err(what) => {
                        eprintln!("could not stitch the sheet: {what}");
                        exit.write(AppExit::error());
                    }
                }
            } else {
                state.next += 1;
                let sample = state.plan.samples[state.next];
                hold_sample(&mut animator, &sample);
                state.doing = StripStage::Apply(STRIP_APPLY);
            }
        }
    }
}

/// Reads every captured frame back, stitches them, writes the sheet, and
/// removes the frames — which happens only after the write, so a failure
/// leaves the evidence on disk.
fn stitch_sheet(state: &StripState) -> Result<(), String> {
    let frames = (0..state.plan.samples.len())
        .map(|at| {
            let path = strip_frame_path(&state.out, at);
            let decoded = image::open(&path)
                .map_err(|error| format!("{path}: {error}"))?
                .to_rgba8();
            Ok(bevy_symbios_avatar::strips::Frame {
                width: decoded.width(),
                height: decoded.height(),
                pixels: decoded.into_raw(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sheet = stitch(&frames, state.plan.frames);
    let out = image::RgbaImage::from_raw(sheet.width, sheet.height, sheet.pixels)
        .ok_or_else(|| String::from("the stitched buffer does not match its own size"))?;
    out.save(&state.out)
        .map_err(|error| format!("{}: {error}", state.out))?;
    for at in 0..state.plan.samples.len() {
        let _ = std::fs::remove_file(strip_frame_path(&state.out, at));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard, PoisonError, RwLock};
    use std::time::{Duration, Instant};

    use bevy::app::PluginGroupBuilder;
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{RenderCreation, WgpuSettings};
    use bevy::winit::WinitPlugin;

    use super::*;

    /// What the viewer under test was started with. Not a thread's own, because
    /// its systems read the command line on whatever thread they run on.
    static ASKED: RwLock<String> = RwLock::new(String::new());
    /// One command line at a time.
    static TURN: Mutex<()> = Mutex::new(());

    /// The command line of the viewer under test.
    pub(super) fn args() -> Vec<String> {
        let asked = ASKED.read().unwrap_or_else(PoisonError::into_inner);
        let words = asked.split_whitespace().map(String::from);
        std::iter::once("viewer".into()).chain(words).collect()
    }

    /// Has the viewer started with `line` for as long as what this gives lives.
    fn started_with(line: &str) -> MutexGuard<'static, ()> {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        line.clone_into(&mut ASKED.write().unwrap_or_else(PoisonError::into_inner));
        turn
    }

    /// Bevy as the viewer has it, but for what opens a window, reaches for a
    /// graphics card or for a loudspeaker.
    fn unseen() -> PluginGroupBuilder {
        DefaultPlugins
            .build()
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<bevy::audio::AudioPlugin>()
            .disable::<bevy::gilrs::GilrsPlugin>()
    }

    /// `--animal` takes every species and every family by the name the panel
    /// shows, with hyphens or without its capitals, and a seed does not make
    /// another animal of it.
    #[test]
    fn every_animal_is_started_by_its_name() {
        let species = species::ALL.iter().map(|own| (own.name, own.name));
        let families = Family::all().into_iter().map(|family| {
            let first = family.species().next().expect("no family is empty");
            (family.name(), first.name)
        });
        // A family and a species of one name mean the species, as the flag says.
        let families = families.filter(|(name, _)| species::named(name).is_none());
        for (name, wanted) in species.chain(families) {
            let line = format!("--animal {} --seed 7", name.replace(' ', "-"));
            let _turn = started_with(&line);
            let Archetype::Animal(own) = starting_editor().record.archetype else {
                panic!("{name}: no animal");
            };
            assert_eq!(own.kind().name, wanted, "{line}");
        }
    }

    /// What only an animal grows can be put on by a flag too.
    #[test]
    fn a_piece_no_person_has_is_put_on() {
        let _turn = started_with("--animal iguana --extra mane/collar/length=1 --extra horns/ram");
        let worn = starting_editor().record.extras;
        let kinds: Vec<_> = worn.iter().map(|piece| piece.kind.as_str()).collect();
        assert_eq!(kinds, ["mane", "horns"]);
    }

    /// The viewer itself, all its plugins and systems, brought up without a
    /// window: a body arrives, the camera frames it, and it is moved for a second
    /// by what the command line asked for.
    #[test]
    fn it_runs_a_body_of_every_sort() {
        for line in [
            "--seed 5 --walk",
            "--animal wolf --gait running",
            "--animal dragon --leap 1.2",
            "--animal hydra --travel --speed 1.4 --jump 5",
            "--animal eastern-dragon --leap 1.2",
            "--animal axolotl --walk --turn 40",
            "--animal tortoise --travel --speed 0.3",
            "--animal raven --fly takeoff",
            "--animal griffin --fly takeoff",
            "--animal eastern-dragon --fly takeoff",
            "--animal elephant --walk",
            "--animal hare --gait running",
            "--animal camel --gesture Sit",
            "--animal hedgehog --extra trunk/long --travel --speed 0.4",
        ] {
            let _turn = started_with(line);
            let mut app = viewer(unseen());
            app.finish();
            app.cleanup();
            let began = Instant::now();
            while !app.world().resource::<RecordEditor>().settled() {
                app.update();
                assert!(began.elapsed() < Duration::from_mins(2), "{line}: no body");
            }
            for _ in 0..60 {
                app.update();
                std::thread::sleep(Duration::from_millis(4));
            }
            let world = app.world_mut();
            let mut bodies = world.query::<(&AvatarBody, &Transform)>();
            let (body, at) = bodies.single(world).expect("one body");
            assert!(at.is_finite(), "{line}: {at:?}");
            let (low, high) = body.avatar.parts.body.bounds();
            let far = (high - low).max_element();
            let moved = at.translation.with_y(0.0).length();
            assert_eq!(moved > 0.0, line.contains("--travel"), "{line}: {moved}");
            let mut cameras = world.query::<(&Transform, &PanOrbitCamera, &Framed)>();
            let (eye, camera, framed) = cameras.single(world).expect("one camera");
            assert!(framed.done, "{line}: nobody framed it");
            let back = eye.translation.distance(camera.focus);
            assert!(back > far && back < far * 3.0, "{line}: {back} from {far}");
            let mut joints = world.query::<(&Transform, &Name)>();
            assert!(joints.iter(world).all(|(at, _)| at.is_finite()), "{line}");
        }
    }

    /// Its keys: a new seed keeps the animal, and the windows go and come.
    #[test]
    fn its_keys_answer() {
        let _turn = started_with("--animal dragonet");
        let mut app = viewer(unseen());
        app.finish();
        app.cleanup();
        app.update();
        let press = |app: &mut App, key| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(key);
            app.world_mut().run_system_cached(shortcuts).expect("runs");
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        };
        let editor = |app: &App| {
            let editor = app.world().resource::<RecordEditor>();
            (editor.record.seed, editor.open)
        };
        let (seed, open) = editor(&app);
        assert!(open);
        press(&mut app, KeyCode::Space);
        press(&mut app, KeyCode::KeyH);
        assert_eq!(editor(&app), (seed + 1, false));
        press(&mut app, KeyCode::KeyH);
        assert_eq!(editor(&app), (seed + 1, true));
        press(&mut app, KeyCode::KeyW);
        assert!(app.world().resource::<Animator>().walking);
    }
}
