# bevy_symbios_avatar

Bevy integration for [`symbios-avatar`](https://crates.io/crates/symbios-avatar),
which builds parametric 3D avatars from atproto records.

This crate draws them. It decides nothing about what a body looks like — every
shape, weight, chart and colour comes from `Avatar::build` — and it holds no
opinion about the scene a body stands in.

## Why it exists

The engine ships with a software renderer, and every quality judgement made
about a body so far has been made through it. Twice that instrument produced a
false diagnosis on its own: a blink that looked broken because lids and globes
were drawn in one colour, and UV seam normals that read as a skinning defect and
sent a day's work after the wrong culprit.

A defect that appears in one renderer and not the other is a defect in the
renderer. One that appears in both is a defect in the body. There is no way to
tell those apart with one instrument.

It is also the only place the shipping tier is real. The budget the engine is
judged against — one to three skinned draws, thirty thousand triangles, a WebGL2
feature set — is a number in a document until something uploads the meshes to a
GPU and a frame comes back.

### Features

| Feature | Default | What it carries |
| --- | --- | --- |
| `editor` | **on** | The record editor and the motion window, and with them the only dependencies this crate has beyond Bevy and the engine — `bevy_egui` and `serde_json`. `default-features = false` removes all three; driving a body needs no GUI and is always compiled. |
| `builtin-clips` | off | The engine's baked CC0 clip set, embedded in the binary. Off because the artifact is 200 KiB and a consumer that only draws bodies should not pay for motion it never plays — least of all a wasm one. A consumer that fetches `clips.bin` at run time inserts its own `Clips` resource and pays nothing here. |

## Drawing a body

```rust,no_run
use bevy::prelude::*;
use bevy_symbios_avatar::{AvatarPlugin, SpawnAvatar};
use symbios_avatar::{Archetype, AvatarRecord};

App::new()
    .add_plugins((DefaultPlugins, AvatarPlugin))
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(SpawnAvatar::from(AvatarRecord::new(
            "Someone",
            Archetype::default(),
        )));
    })
    .run();
```

A body becomes a root entity, one entity per joint of the rig hanging off it in
the rig's own hierarchy, and one entity per drawn mesh — which is also the shape
the draw budget is stated in, one draw per merged mesh. Write an `AvatarPose` on
the root and the joints follow; `AvatarJoints` indexes the joint entities in the
rig's own order, and `AvatarBody` keeps the whole built `Avatar` for anything
that wants to ask what it cost or where its head is.

Bring your own camera and lights. `AvatarPlugin` draws a body and nothing else.

### Bodies built somewhere else

`AvatarPlugin` is two halves: the system that answers a `SpawnAvatar` by building the
body, and `AvatarDrawPlugin`, which draws and moves a body that is there. An
application that builds its bodies elsewhere, as a page does in a worker, adds
`AvatarDrawPlugin` alone and hands each built `Avatar` to `spawn_avatar`. A program
linked that way leaves out most of the engine, and the figure, the wardrobe and the
hide it carries, 2.2 MB that do not pack.

### The order a frame does things in

`AvatarSystems` declares three sets, chained in `Update`: `Build`, then
`Animate`, then `Apply`. A body is **destroyed and rebuilt** whenever its record
changes — that is what a re-roll is, and what every step of a slider in the
editor is — so anything that decides what to do with a body has to run after the
set that could have removed it. Systems of your own that touch avatars belong in
these sets rather than in bare `Update`.

### Hair: a cut on people, a mane on animals

A person's hair is a cut: a closed, modelled shape for the scalp, the brows, the
moustache, the chin and the flanks, named in the record and offered in the
editor by that name. Its single hairs are in a texture the crate builds from the
engine's strand image, with a mip chain, and shares between every head: the
engine colours the vertices, the image carries the strands, so a head of hair is
one mesh, one material and no texture of its own.

An animal's mane and the brush of its tail are solid locks through the same
image. The rest of its coat is painted on its skin and stands off it in layers
of fur near a camera, and a bird's feathers are part of its skin's mesh, so a
bird draws no hair at all. Nor does an insect or a spider: a bumblebee's fur and a
tarantula's hairs are layers of fur on its shell.

**A style name this build does not know draws nothing for that region**, is kept
and written back, and the editor says so beside the region.

**A body can carry a far tier of hair, and draws exactly one tier at a time.**
`SpawnAvatar::from` asks the engine for one (`AvatarConfig::far_hair`): the same
hair in fewer and simpler locks, built outside `Avatar::meshes`. `spawn_avatar`
draws it as one more entity with the near hair's own material and skin, marks both with `HairTier`, and gives each a
`VisibilityRange`, so the camera's distance picks which one draws and the draw
count does not move. A config built by hand gets a far tier only if it asks.

`HairLod` is where the switch happens, for every body in the app: 12 m from the
body's **root** by default (Bevy measures a range from the entity's origin, and a
skinned mesh's entity sits at the root), with a margin of 0, so the tiers swap in
one frame. A wider margin crossfades them by dithering and draws both inside the
band - and **on WebGL2 a wider margin is a crash** in Bevy 0.19.1: the dither
shader expects a 64-entry range uniform the bind group layout does not declare,
so the mesh pipeline fails validation and the app quits. 12 m is where the engine judged its far tier, at about 78 pixels a metre;
the viewer's default window is 72 there, but a 45-degree camera on a 1080-line
screen reaches that pixel size only at about 17 m, so set `HairLod::switch` for
your own lens. Change the resource at any time and `AvatarPlugin` carries it onto
every tiered body. Bevy stores one entry per distinct range, so a crowd costs two
entries in its range table - which matters on WebGL2, where that table is a
64-entry uniform.

### Clothes: one draw, textured or not

An outfit is a top, something over it, trousers or a skirt, shoes, gloves,
something round the neck and a hat, each a named style with a colour, an accent, a
length, a fit from tight to far too large, and optionally a texture. Hair lies flat
under a hat; a hat the application hangs there itself (`AvatarConfig::hat`) is worn
instead of it. A dressed person arrives with a **cloth atlas**, `Avatar::cloth`, laid out like the
skin atlas: seams, folds and the weave are in it. `spawn_avatar` binds it to the
cloth's material with its mip chain, so a woven shirt under a jacket over
trousers and boots is still one cloth mesh and one draw. The cloth is drawn from
both sides, because a coat's hem shows its lining. The editor's outfit section
offers every garment the engine knows and every tileable surface symbios-texture
generates, each with that surface's own panel from `bevy_symbios_texture`.

### Extras: wings, horns, tails and the rest

A record can carry up to twelve extras: horns, wings, tails, ears, teeth, claws,
crests, capes, machines and more, from mythology, fantasy and science fiction.
Each has a kind, a style, nine sliders, two colours and a glow. They are grown on
the body's own bones and drawn with it; those that glow get an emissive map of
their own. A wing that beats or a tail that sways moves by itself: the engine's
driver does it, and a body that nobody drives gets it from `stir_avatars`, which
`AvatarPlugin` runs. The editor's `extra_axes` section adds and removes them. What
hangs free of the legs, a skirt, a robe or a cloak, is turned by the same two.

### Under a roof

Bevy lights a body by the whole sky wherever it stands, and a dim room makes that
plain. Only the application knows its roofs, so it says what gets in: put
`BodyDaylight(0.3)` on a body's root, and its skin, fur, hair and clothes take
the ambient light and the environment's by that share. Sun and lamps light it as
ever. It travels in the top byte of each mesh's `MeshTag`, one number a body, so
it costs no material and no draw, and copies that share their materials still
stand each in a light of their own.

## Moving a body

Two ways, and which one is right depends on what is asking. Either way,
everything that decides how a body *moves* comes from the engine's own `anim`
module, so a walk that reads wrong here and right in the software renderer is
this crate's fault, and one that reads wrong in both is the engine's.

### From its own chassis, one driver per body

What an application wants: a room of avatars, each carried by something
different, each doing something different. Put an `AvatarDriver` and a `Drive`
on a body, write the `Drive` each frame from whatever moves it, and
`AvatarPlugin` does the rest — no resource, no GUI, no clip library.

```rust,no_run
use bevy::prelude::*;
use bevy_symbios_avatar::{AvatarDriver, AvatarPlugin, Drive, SpawnAvatar};
use symbios_avatar::{Archetype, AvatarRecord};

App::new()
    .add_plugins((DefaultPlugins, AvatarPlugin))
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn((
            SpawnAvatar::from(AvatarRecord::new("Someone", Archetype::default())),
            AvatarDriver::seeded(7),
            Drive::travelling(Vec3::ZERO, Vec3::Z * 1.4),
        ));
    })
    .run();
```

`Drive` is what the body's owner knows and the engine cannot work out: a world
velocity, a place, the yaw the body faces, whether it is in deep water, a
gesture asked for, whether an editor is holding it. Everything else — which of
walking, standing, leaping, swimming and gesturing is running, the clocks that
outlive a frame, the blend between two of them, where the feet were planted — is
the engine's `anim::driver`, and it is the same code the application and this
crate now both run. `Drive::moved_to` derives a velocity for a body whose motion
arrives as positions rather than as a speed, which is what a remote peer is.

The feet stand on the level floor at the body's root unless `Drive::ground`
carries the real ground under them: a `GroundPatch`, a small square of heights
in the body's own frame that the owner samples from its world each frame and
the drive answers the engine from bilinearly. `GroundPatch::reach` sizes it from
the rig, to the stance and as far again as the legs reach. A body without one is
driven exactly as it always was.

`Drove` carries back what the frame decided, and `AvatarDriver::new` takes the
one decision that has no safe default: whether the body's root is moved by
something else or by the motion itself. A leap carries the root through its own
parabola, which is right for a body that owns its root and doubles the flight of
one hanging off a physics capsule.

A body with an `AvatarDriver` and no `Drive` is left alone — that is how a
consumer that needs its own layer over the pose, or a ground it can only answer
live (a physics ray per probe), opts out and calls the engine's driver itself.

### From one control surface, for a viewer

`AnimatorPlugin` adds an `Animator` resource: every switch a walk can be judged
through — the gait pattern, the phase, the speed, the slope under the feet, the
gaze, the face — and no motion of its own. One subject, and the question is
always "what is it doing now".

It steers the same `AvatarDriver`, so the walk a viewer judges is the walk an
application draws, down to the code that decides it. What it adds is a **sloped
ground** its sliders tilt under the feet, and the one thing a component cannot
hold: the **layers** a baked clip, a procedural gesture, a deliberate gaze and a
face ride on. That is what `Driver::drive` takes closures for, and this is the
consumer the door was left open for.

**The two never fight, and the rule is one line: a body carrying a `Drive`
belongs to whatever writes it.** An application's chassis writes one every frame
and `drive_avatar_bodies` runs it; the window steers the bodies with a driver
and no `Drive`, and adopts any body that has neither. So both plugins can be
added at once and every body has exactly one author.

```rust,no_run
use bevy::prelude::*;
use bevy_symbios_avatar::{Animator, AnimatorPlugin, AvatarPlugin, SpawnAvatar};
use symbios_avatar::{Archetype, AvatarRecord};

App::new()
    .add_plugins((DefaultPlugins, AvatarPlugin, AnimatorPlugin))
    .add_systems(Startup, |mut commands: Commands, mut animator: ResMut<Animator>| {
        animator.walking = true;
        commands.spawn(SpawnAvatar::from(AvatarRecord::new(
            "Someone",
            Archetype::default(),
        )));
    })
    .run();
```

The resource is the whole control surface: the gait pattern and its cadence,
pace and phase; a swim or a leap instead of the walk and a gesture over it;
a bird's or a bat's flight; baked clips, layered or not; the ground's grade and camber, a turn rate and a
travel heading; blinking, a held lid closure, speech, a held jaw angle, a resting
expression and a held viseme; where the gaze is aimed and how far the chain may
turn; and, as readouts, how far the footing solve had to move the feet and how
many contacts it could not reach.

A gesture plays once over a second and a half and is held at its end, and the
"through" slider scrubs it. **A beast's Sit and Lie Down are states** instead,
and the window plays them through the same `AvatarDriver`, so they move as an
application's would: picked, the beast goes down at its own pace and stays
down; letting go of the pick, picking "Get Up" or picking another gesture gets
it up in the animal's own order, and the other gesture plays once it is up;
walking, swimming or leaping it gets it up in a hurry, and the row lets go of a
state the beast is no longer in. The slider reads how far down the beast is:
it follows its own way down and stays at one while the beast is down, and
while something gets the beast up it stays where it was. With "hold" on it
poses a state at any point of the way down, and letting go of the state there
gets the beast up from that point; "hold" is drawn beside the slider for as
long as it is on and the phase row is not showing it. A body the record editor
rebuilds while it sits is drawn sitting from its first frame, so a sitting
beast can be tuned as it sits.

**The gesture row is the body's own roster** (`gesture::roster`): a person's, a
beast's, or that of what flies - a bird's Perch, Roost and One Leg, a bat's Rest
and a glider's Curl, which are states as a beast's sit is; their Preen or Groom,
Wing Stretch or Stretch, Shake and Head Tilt; and a bird's Peck, Call and
Display; or that of an insect or a spider - Greeting, Groom, Dance, Threaten, Open
Wings where it has some, and Lie Down, which it stays in.

**What flies does so from the flight row** - a bird, a bat and a glider, a beast
with wings on its back, a pteranodon, an insect with wings, and the eastern dragon, which winds through the air with
none: a mode (take off, flap, glide,
soar, dive, flare, land), the air speed past it or the walk's, its own beat or
a host's at a rate of its own (with a "beat early" the engine catches up on),
the time to contact a flare reads, and whether it carries itself - hovering,
risen by its takeoff - or is carried in place, a carriage the flight's alone
that nothing else reads. The window hands the flight on as a
host does, by the driver's report: a takeoff into a flap two beats after its
feet leave the ground, and a landing back to the ground once the driver
reports it settled. Under the controls is what the driver posed: the mode in
effect, the beat and the wings. The host beat's slider runs from half to twice
the body's own rate, all of which the engine catches. A flight plays no rest
and no emote, so the gesture row is disabled while one flies, the reason
painted beside it. The flight row of whoever cannot fly is drawn disabled, with
the reason beside it. `Drive::flight` carries the same flight for a body an application
drives.

The two ground controls are two axes rather than one because a plane has two:
**grade** is the hill the body walks up or down, along `+z` where it faces, and
**camber** is the one it stands across, along `+x`. Together they reach every
plane through the origin, and each asks a gait a different question — a grade is
answered by stride and crouch, a camber by the ankles and the width of the
stance. `floor_tilt` and `ground_normal` are the one shared definition of that
plane, so a floor drawn from them cannot drift from the ground the feet are
solved against.

`cycle` and `scrub` are what earn the window: together they hold the gait at one
point in its cycle, which is the only way to actually look at a foot plant. A
gait judged at whatever phase a capture landed on is a gait judged at one pose.

Clips come from the `Clips` resource, which `AnimatorPlugin` fills from the
`builtin-clips` feature. Empty is a legitimate state: with no clips the procedural
gait is all there is, and the window says so. A clip can replace the gait or ride
over it — legs from the engine, arms from the library — with a blend between
sources and the clip's root travel taken out so the two stay comparable.

## Editing a record

`RecordEditorPlugin` (the `editor` feature) adds a panel holding every axis an
`AvatarRecord` can carry: on a person 177 of them plus one whole-number count,
across archetype, composites, skin, eyes, face, five hair regions, seven
garments, name, seed and the per-category locks a re-roll honours, with nine
more for every extra the body wears. What is one of many - a hairstyle, a
garment, a coat, a piece to put on, a colour to begin from - is picked from a
menu that shows what it is now. An animal has a page of its own: its
species, picked by family (on four legs, with scales, birds, bats and gliders, dinosaurs,
insects and spiders),
another of the family to cross it with, how young it is, up to eleven
sliders that say how it differs from its species, how many heads and tails, and
the coat it wears with any colour of its own over it. **What does nothing on a
species is not shown**: a bird has a beak where a beast has a muzzle, a crest
only if its species has one, a plumage out of the birds', and one head; a lizard
has scales and a salamander a skin, and neither has ears or fur; an elephant has
a skin and ears; a spider has jaws, legs and a shell of three colours, and
neither ears, a tail nor extras. Of a piece it wears only what does something there is offered,
too: a trunk is of the animal's own skin and has no colour to pick. Drag one and
the body follows. A test pins the exact count of a person's, and others build every
species to hold the panel to what it shows and leaves out of an animal's.

It is not a debug panel, and two rules are what keep it from becoming one.

**The record, and only the record.** No slider touches an engine constant. A body
tuned against something a record cannot hold could not be saved, shared or
rebuilt by anyone else, and an afternoon spent perfecting one would produce
nothing anybody could keep. `copy` puts the record on the clipboard as JSON and
`load` reads one back. A share code does the same for a *look* alone — archetype,
composites and complexion at a byte an axis, keeping the name, seed and locks of
the record it lands in. Every value is quantised the way the wire format is —
scaled integers in thousandths, no floats — so what a slider shows is what a
record would hold.

**A judgement image is never a screenshot of a UI.** The panel hides on a key, it
hides for the frame a capture takes, and it never opens at all under the viewer's
`--shot`.

A rebuild costs 68 ms at a draft atlas and 277 at the full one, so an axis being
dragged rebuilds at the draft size — about fourteen frames a second — and the
full-size build lands a quarter of a second after it stops, on the compute pool
rather than on the frame. With the panel open and nothing moving it costs 0.1 ms
a frame.

The panel is composed from public per-section functions - `identity`,
`composite_axes`, `body_axes`, `skin_axes`, `coat_axes`, `eye_axes`,
`face_axes`, `hair_axes`, `outfit_axes`, `extra_axes` - and those, not the panel, are the
reuse surface. A host with its own window, theme, undo and rebuild pipeline
calls the sections against its own record and owes this module nothing else. See
the [`editor`] module docs for the contract.

Both windows draw in `bevy_egui`'s `EguiPrimaryContextPass`, so an app that wants
them adds `EguiPlugin` alongside these plugins, as the viewer does.

[`editor`]: https://docs.rs/bevy_symbios_avatar/latest/bevy_symbios_avatar/editor/

## The viewer

```text
cargo run --release -F builtin-clips --example viewer
cargo run --release -F builtin-clips --example viewer -- --seed 7
cargo run --release -F builtin-clips --example viewer -- --animal "eagle owl"
cargo run --release -F builtin-clips --example viewer -- --animal raven --fly takeoff
cargo run --release -F builtin-clips --example viewer -- --shot body.png
cargo run --release -F builtin-clips --example viewer -- --scalp bun 0.8 --chin sculpted
```

The example requires `builtin-clips` — its clip picker is not a picker with
nothing to pick — and the flag is spelled out because the feature is off by
default. The full flag set — gaits, clips, face framing, held closures, captures,
a hair style for each region by name — is documented at the top of [`examples/viewer.rs`](examples/viewer.rs).

Right-drag orbits, middle-drag pans, the wheel zooms. `W` walks, `Space`
re-rolls, `H` hides the windows, `F` frames the camera on the body again, `P`
saves a picture, `B` prints what the body costs. Run it in release: building a
body subdivides, binds, unwraps and paints a megapixel atlas.

Editing a record never moves the camera. A body is destroyed and rebuilt on every
step of a slider, so anything that re-framed on a new body would be re-framing on
every edit — throwing away the pan and zoom several times a second while an axis
is being dragged. `F` is the re-frame, and it takes a keypress on purpose.

Left-drag is deliberately not a camera control. It belongs to the GUI, and a
camera that also answered to it would fight every slider on the screen. What is
left to arbitrate is handled by a gate that blocks camera input while a window
wants the pointer, with one exception: a **held** right or middle button always
drives the camera, so an orbit never dies because the drag crossed a window. (The
camera crate ships a `bevy_egui` feature that would do this; it is off on purpose
— its gate is all-or-nothing and kills exactly that case.)

## Licence

MIT.
