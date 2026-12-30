//! `island-ui` — Maer-Ken Island as a desktop application.
//!
//! It reads an island and draws it. The island can be on this machine or
//! on another one, and the application does not care which: `--server`
//! points it at a backend somewhere else, `--scenario` starts one here,
//! and both are read through the same client over the same HTTP. That is
//! the whole architecture, and it is in `source.rs` rather than here.
//!
//! This file is the window. Everything it can do without a GPU lives in
//! the library beside it and is tested there; what is left is the part
//! that turns tested values into Bevy entities. `docs/island/RENDER_STACK.md`
//! says plainly which half is which, and which half has never been run on
//! the machine this was written on, because that machine has no graphics
//! hardware at all.

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy_egui::egui::{self, LayerId, Ui, UiBuilder};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass};

use island_ui::camera::Orbit;
use island_ui::civilisation_inspector;
use island_ui::estate;
use island_ui::forest;
use island_ui::inspectors;
use island_ui::scene::{self, Point};
use island_ui::source::{Island, LocalBackend, Snapshot};
use island_ui::stems;
use island_ui::{places, property, terrain};

const USAGE: &str = "\
island-ui --server <url> [--token <token>]
island-ui (--scenario <path> | --snapshot <path>) [--data-dir <dir>] [--speed real|max|<n>]

  --server URL     read an island served by `island serve` somewhere else.
                   This is the ordinary way to run it: the simulation is a
                   backend on its own machine and this is one of several
                   screens looking at it.
  --token TOKEN    the token that backend wants, if it wants one. A control
                   token reads and writes; a read token only reads. Which
                   of the two this is cannot be known before it is used --
                   `/api/version` says a token is wanted, not what the one
                   you hold is for -- so the controls stay live and a read
                   token's refusal is shown under them in the island's own
                   words.
  --scenario PATH  run an island here instead, in this process. It is the
                   same backend, on a loopback port nothing else can reach,
                   read through the same client -- so there is one way in
                   and the local case is proven by the remote one.
  --snapshot PATH  carry on a saved island, here, the same way.
  --data-dir DIR   where a locally-run island keeps its people
                   (default ./island-data)
  --assets DIR     where the models live (default: ISLAND_ASSETS, then
                   ./assets, then an assets/ beside this binary or one
                   directory above it). Without them the estate still
                   draws -- every building, room and thing is a box at the
                   simulation's own metres -- but it draws without the
                   models.
  --speed SPEED    real, max, or a multiplier like 60. The default is 1080,
                   one island day every two minutes. Only for an island run here;
                   a remote one is paced by whoever started it, and the
                   controls can change it.
  --view WHICH     island (the default) or estate: which of the two frames
                   to open on. The panel switches between them at any
                   time, as do the `i` and `e` keys; this is for opening
                   straight onto the estate, and for a headless render
                   that has nobody to press anything.
  --detail N       how finely to sample the ground: 1 (every cell, the
                   default), 2, 4 or 8. It has to divide 64, because that
                   is where the ground's chunks meet.

                   The island is 1,200 x 960 cells -- 2.3 M triangles for
                   a picture about 1,280 pixels across. On a GPU that is
                   nothing, which is why the default is full detail.
                   Measured under a software rasteriser, where it is not:

                     detail 1   2,299,682 triangles   0.6 fps
                     detail 2     576,000 triangles   1.4 fps
                     detail 4     144,000 triangles   3.2 fps
                     detail 8      36,000 triangles   6.0 fps

                   4 still shows the island's relief, its coastline and
                   the trench; 8 flattens it into a smooth green shape
                   and is the point at which this stops looking like the
                   island.
  --measure N      draw for N seconds without vsync, print the frame rate
                   achieved, and exit. For putting a number on what this costs on the
                   machine it is actually running on, rather than
                   guessing: a software rasteriser and a GPU are orders of
                   magnitude apart and neither can be inferred from the
                   other.

The island itself is never in this process unless you asked for it with
--scenario or --snapshot. Nothing drawn here is ever hashed, and the
simulation does not know this application exists.";

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

/// Where the models are.
///
/// Searched rather than assumed, because the three places this runs from
/// are different: a developer's checkout (`./assets`), a release tree
/// built by `deploy/build-release.sh` (`assets/` beside the binary), and
/// a `cargo run` from the workspace root (also `./assets`).
///
/// Never fatal. A missing asset root means the estate draws as boxes at
/// the simulation's own metres, which is most of what it is: the models
/// are decoration hung on that geometry.
fn asset_root(asked: Option<String>) -> std::path::PathBuf {
    if let Some(asked) = asked {
        return std::path::PathBuf::from(asked);
    }
    if let Some(from_env) = std::env::var_os("ISLAND_ASSETS") {
        return std::path::PathBuf::from(from_env);
    }
    let beside_the_binary = std::env::current_exe().ok().and_then(|exe| {
        let dir = exe.parent()?.to_path_buf();
        [dir.join("assets"), dir.join("../assets")]
            .into_iter()
            .find(|candidate| candidate.is_dir())
    });
    let here = std::path::PathBuf::from("assets");
    let found = if here.is_dir() {
        here
    } else {
        beside_the_binary.unwrap_or(here)
    };
    // Absolute, always. Bevy resolves a *relative* asset path against the
    // binary's own directory, not the working directory -- so `assets`
    // from a `cargo run` in the workspace root became
    // `target/debug/assets`, and every model failed to load with "Path
    // not found" while the directory sat where it always was. The estate
    // still drew, because its geometry is the simulation's and the models
    // are hung on it, which is how that went unnoticed for one frame.
    found
        .canonicalize()
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(found))
}

/// Whether there is a desktop to put a window on.
///
/// The two variables winit itself looks at. Checking them is not a
/// guarantee that a window will open -- a broken X server sets `DISPLAY`
/// too -- but it catches the ordinary headless case, which is the one
/// somebody hits by accident.
fn has_a_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

/// Every flag this application reads. The list exists so that one it
/// does *not* read can be refused.
const FLAGS: [&str; 10] = [
    "--server",
    "--token",
    "--scenario",
    "--snapshot",
    "--data-dir",
    "--assets",
    "--speed",
    "--view",
    "--detail",
    "--measure",
];

/// Refuse an argument this build does not understand.
///
/// `flag` looks for the flags it is asked about and ignores everything
/// else, which means a flag that is not read is a flag that is silently
/// discarded. That is not hypothetical: measuring `--detail` against a
/// binary built before `--detail` existed produced four identical frame
/// rates and no complaint at all, and the conclusion drawn from them --
/// "decimating the terrain buys nothing" -- was about to be written
/// down. The binary had ignored the flag four times without a word.
///
/// A typo does the same thing to a person: `--detial 4` would draw at
/// full detail while they believed otherwise. So an unknown argument is
/// an error now, which is the only way a flag that does nothing can be
/// told from one that did something invisible.
fn refuse_unknown_arguments(args: &[String]) {
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        if !argument.starts_with("--") {
            // A value belonging to the flag before it, which the loop
            // has already stepped past, or a stray word. Either way it
            // is not a flag and is not this function's business.
            index += 1;
            continue;
        }
        if !FLAGS.contains(&argument.as_str()) {
            eprintln!(
                "`{argument}` is not an option this build knows. It reads {}.",
                FLAGS.join(", ")
            );
            usage()
        }
        // Step over the flag and the value it takes.
        index += 2;
    }
}

/// The island, kept where Bevy's systems can reach it.
#[derive(Resource)]
struct TheIsland(Island);

/// The last snapshot, copied out of the poller once a frame so every
/// system in that frame sees the same island.
#[derive(Resource, Default)]
struct Latest(Snapshot);

/// The camera's state, from the tested arithmetic in `camera.rs`.
#[derive(Resource, Default)]
struct View(Orbit);

/// Where the estate patch's corner is, in domain metres: the floating
/// origin of the estate frame.
#[derive(Resource, Default)]
struct EstateOrigin((f64, f64));

/// What the panels are showing and what somebody has typed into them.
#[derive(Resource, Default)]
struct Panels {
    selected: Option<String>,
    said: Option<String>,
    show_conversations: bool,
    show_estate: bool,
    show_lineage: bool,
    show_industry_town: bool,
    /// The cell under the view, as the backend last described it.
    under_view: UnderView,
    /// What a click on the estate last picked, if anything.
    picked: Option<estate::Picked>,
    /// The chosen person, as the backend last described them.
    person: PersonReading,
    /// The foundry window: making somebody new.
    foundry: Foundry,
    /// The founders' portraits, by agent id, as egui textures.
    portraits: Vec<(&'static str, egui::TextureId)>,
}

/// The foundry's state across frames. The creator's options are asked
/// for when the window first opens, and again if asking failed; a creation
/// is sent and followed on a thread of its own until the island says what
/// became of it, and no second one can be sent until then.
#[derive(Default)]
struct Foundry {
    open: bool,
    options: Slot<Result<mk_island_api::CreatorOptions, String>>,
    asked_for_options: bool,
    form: Option<island_ui::foundry::Form>,
    following: Slot<Followed>,
    /// A creation is out and the island has not yet said what became of it.
    pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The person last created, once selected, so they are chosen once and
    /// not again every frame after.
    selected_once: Option<String>,
}

/// A value another thread fills in.
type Slot<T> = std::sync::Arc<std::sync::Mutex<Option<T>>>;

/// What became of a creation, in words, and who it made if it made anyone.
#[derive(Clone)]
struct Followed {
    said: String,
    created: Option<String>,
}

/// Send `request` and follow its command until the island has applied or
/// refused it, off the render thread, so a slow or unreachable backend
/// never stops the window. `pending` is cleared once the outcome is known.
fn create_and_follow(
    island: &Island,
    request: mk_island_api::CreateHumanRequest,
    slot: Slot<Followed>,
    pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    let client = island.client().clone();
    pending.store(true, std::sync::atomic::Ordering::Release);
    std::thread::spawn(move || {
        // Lowered however this ends, a panic included, so a failed
        // creation never leaves the Create button disabled for good.
        let _done = ClearOnDrop(pending);
        let say = |said: Followed| {
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(said);
            }
        };
        let id = match client.create_human(&request) {
            Ok(accepted) => accepted.command,
            Err(e) => {
                say(Followed {
                    said: format!("Nobody was created: {e}"),
                    created: None,
                });
                return;
            }
        };
        say(Followed {
            said: format!("Queued as command {id}; following it…"),
            created: None,
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let said = loop {
            match client.outcome(id) {
                Ok(mk_island_api::Outcome::Queued) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                Ok(mk_island_api::Outcome::Queued) => {
                    break Followed {
                        said: format!(
                            "Command {id} is still queued after a minute; the island may be busy."
                        ),
                        created: None,
                    };
                }
                Ok(mk_island_api::Outcome::Created {
                    agent_id, space, ..
                }) => {
                    break Followed {
                        said: match space {
                            Some(space) => format!("{agent_id} exists, in the {space}."),
                            None => format!("{agent_id} exists."),
                        },
                        created: Some(agent_id),
                    };
                }
                Ok(mk_island_api::Outcome::Refused { problems }) => {
                    break Followed {
                        said: format!("The island refused: {}", problems.join(" ")),
                        created: None,
                    };
                }
                Ok(other) => {
                    break Followed {
                        said: format!("The island answered {other:?}."),
                        created: None,
                    };
                }
                Err(e) => {
                    break Followed {
                        said: format!("Following command {id} failed: {e}"),
                        created: None,
                    };
                }
            }
        };
        say(said);
    });
}

/// The foundry window: the creator's request, field for field.
fn foundry_window(
    ctx: &egui::Context,
    island: &Island,
    snapshot: &Snapshot,
    panels: &mut Panels,
    cell_under_view: Option<(usize, usize)>,
) {
    use island_ui::foundry::{Form, Place};
    let foundry = &mut panels.foundry;
    if !foundry.open {
        return;
    }
    if !foundry.asked_for_options {
        foundry.asked_for_options = true;
        let (client, slot) = (island.client().clone(), foundry.options.clone());
        std::thread::spawn(move || {
            let got = client.creator_options().map_err(|e| e.to_string());
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(got);
            }
        });
    }
    let options = foundry.options.lock().ok().and_then(|o| o.clone());
    let mut open = foundry.open;
    let mut chosen: Option<String> = None;
    egui::Window::new("Create somebody")
        .open(&mut open)
        .default_width(340.0)
        .show(ctx, |ui| {
            let options = match options {
                None => {
                    ui.label("Asking the island what the creator offers…");
                    return;
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 120, 120), e);
                    if ui.button("Try again").clicked() {
                        foundry.asked_for_options = false;
                        *foundry.options.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    }
                    return;
                }
                Some(Ok(options)) => options,
            };
            let form = foundry.form.get_or_insert_with(|| Form::new(&options));
            ui.small(
                "Everything else about them -- temperament, neurotype, the rest -- is worked out \
                 when they are made, and the inspector shows it once they exist.",
            );
            egui::Grid::new("foundry").num_columns(2).show(ui, |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut form.name);
                ui.end_row();
                let choose = |ui: &mut Ui, label: &str, value: &mut String, list: &[String]| {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(label)
                        .selected_text(value.clone())
                        .show_ui(ui, |ui| {
                            for item in list {
                                ui.selectable_value(value, item.clone(), item);
                            }
                        });
                    ui.end_row();
                };
                choose(ui, "Sex", &mut form.biological_sex, &options.biological_sex);
                ui.label("Born");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.birth_local)
                            .hint_text("1999-09-09T09:09")
                            .desired_width(130.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut form.birth_offset)
                            .hint_text("+13:00")
                            .desired_width(50.0),
                    );
                });
                ui.end_row();
                ui.label("Age, years");
                ui.add(
                    egui::DragValue::new(&mut form.age_years).range(0.0..=options.max_age_years),
                );
                ui.end_row();
                ui.label("Height, cm");
                ui.add(
                    egui::DragValue::new(&mut form.height_cm)
                        .range(options.height_cm.0..=options.height_cm.1),
                );
                ui.end_row();
                choose(ui, "Build", &mut form.build, &options.build);
                choose(ui, "Hair", &mut form.hair_color, &options.hair_color);
                choose(ui, "Eyes", &mut form.eye_color, &options.eye_color);
                choose(ui, "Skin", &mut form.skin_tone, &options.skin_tone);
            });

            ui.separator();
            ui.label("Where");
            let spaces = &snapshot.world.estate.spaces;
            ui.horizontal_wrapped(|ui| {
                for space in spaces {
                    let here = form.place == Some(Place::Space(space.id));
                    if ui.selectable_label(here, &space.label).clicked() {
                        form.place = Some(Place::Space(space.id));
                    }
                }
            });
            ui.horizontal(|ui| {
                let on_cell = matches!(form.place, Some(Place::Cell(..)));
                let clicked = ui
                    .add_enabled_ui(cell_under_view.is_some(), |ui| {
                        ui.selectable_label(on_cell, "The cell under the view")
                    })
                    .inner
                    .clicked();
                if clicked {
                    if let Some((row, col)) = cell_under_view {
                        form.place = Some(Place::Cell(row, col));
                    }
                }
                if let Some(Place::Cell(row, col)) = form.place {
                    ui.label(format!("{row}, {col}"));
                }
            });

            ui.separator();
            match form.request(&options) {
                Err(problems) => {
                    for problem in problems {
                        ui.colored_label(egui::Color32::from_rgb(220, 170, 110), problem);
                    }
                }
                Ok(request) => {
                    // One creation at a time: a second click before the
                    // island answers would make a second person.
                    let waiting = foundry.pending.load(std::sync::atomic::Ordering::Acquire);
                    let label = format!("Create {}", request.name);
                    if ui.add_enabled(!waiting, egui::Button::new(label)).clicked() {
                        *foundry.following.lock().unwrap_or_else(|p| p.into_inner()) =
                            Some(Followed {
                                said: format!("Sending {}…", request.name),
                                created: None,
                            });
                        create_and_follow(
                            island,
                            request,
                            foundry.following.clone(),
                            foundry.pending.clone(),
                        );
                    }
                }
            }
            if let Some(followed) = foundry.following.lock().ok().and_then(|f| f.clone()) {
                ui.label(&followed.said);
                if let Some(agent_id) = followed.created {
                    if foundry.selected_once.as_deref() != Some(&agent_id) {
                        foundry.selected_once = Some(agent_id.clone());
                        chosen = Some(agent_id);
                        // A fresh form for the next person.
                        foundry.form = Some(Form::new(&options));
                    }
                }
            }
        });
    // Closing the window after the options could not be read lets the
    // next opening ask again, rather than show the old failure.
    if !open
        && foundry
            .options
            .lock()
            .is_ok_and(|o| matches!(*o, Some(Err(_))))
    {
        foundry.asked_for_options = false;
        *foundry.options.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
    foundry.open = open;
    if let Some(agent_id) = chosen {
        panels.selected = Some(agent_id);
    }
}

/// Where the left button went down, so its release can tell a click from
/// the end of a drag that turned the camera.
#[derive(Resource, Default)]
struct Press {
    at: Option<Vec2>,
    travelled: f32,
}

/// The person inspector's state: who was asked about, when, and what came
/// back. Asked off the frame thread like the cell, and asked again every
/// [`PersonReading::EVERY`] while they stay chosen, because a person's
/// needs and feelings move while they are watched.
#[derive(Default)]
struct PersonReading {
    asked: Option<String>,
    asked_at: Option<std::time::Instant>,
    /// A request for this person is still out. A remote backend can take
    /// longer than [`Self::EVERY`] to answer, and two requests sharing one
    /// slot could land out of order, an older reading over a newer one;
    /// so a re-read waits for the last to finish.
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    answer: std::sync::Arc<
        std::sync::Mutex<Option<Result<island_ui::human_inspector::Person, String>>>,
    >,
}

/// Lowers a flag when dropped: at the end of a worker thread, whether it
/// returned or panicked.
struct ClearOnDrop(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for ClearOnDrop {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

impl PersonReading {
    const EVERY: std::time::Duration = std::time::Duration::from_secs(10);

    fn follow(&mut self, island: &Island, agent_id: Option<&str>) {
        let changed = agent_id != self.asked.as_deref();
        let stale = self.asked_at.is_none_or(|at| at.elapsed() >= Self::EVERY);
        if !changed && (!stale || self.busy.load(std::sync::atomic::Ordering::Acquire)) {
            return;
        }
        if changed {
            // A fresh slot and a fresh flag, so an answer about somebody no
            // longer chosen cannot land after the one about whoever is, and
            // a request still out for them does not hold up this one.
            self.answer = Default::default();
            self.busy = Default::default();
        }
        self.asked = agent_id.map(str::to_string);
        self.asked_at = Some(std::time::Instant::now());
        let Some(agent_id) = self.asked.clone() else {
            return;
        };
        let (client, slot, busy) = (
            island.client().clone(),
            self.answer.clone(),
            self.busy.clone(),
        );
        busy.store(true, std::sync::atomic::Ordering::Release);
        std::thread::spawn(move || {
            // Cleared however the thread ends, a panic included, so one
            // failed read cannot stop every later one.
            let _done = ClearOnDrop(busy);
            let got = client
                .human(&agent_id)
                .map_err(|e| e.to_string())
                .and_then(|reply| island_ui::human_inspector::read(&reply));
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(got);
            }
        });
    }

    fn answer(&self) -> Option<Result<island_ui::human_inspector::Person, String>> {
        self.answer.lock().ok().and_then(|a| a.clone())
    }
}

/// The cell inspector's state: which cell was asked about, and what came
/// back. Asked on a thread of its own, because a request is a round trip
/// and a frame cannot wait for one.
#[derive(Default)]
struct UnderView {
    asked: Option<(usize, usize)>,
    answer: std::sync::Arc<std::sync::Mutex<Option<Result<mk_island_api::Cell, String>>>>,
}

impl UnderView {
    /// Ask about `cell` if it is not the one already asked about.
    fn follow(&mut self, island: &Island, cell: Option<(usize, usize)>) {
        if cell == self.asked {
            return;
        }
        self.asked = cell;
        // A fresh slot, so an answer for a cell the view has left cannot
        // land after the one for the cell it is on.
        self.answer = Default::default();
        let Some((row, col)) = cell else {
            return;
        };
        let (client, slot) = (island.client().clone(), self.answer.clone());
        std::thread::spawn(move || {
            let got = client.cell(row, col).map_err(|e| e.to_string());
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(got);
            }
        });
    }

    fn lines(&self) -> Vec<String> {
        match self.answer.lock().ok().and_then(|a| a.clone()) {
            None if self.asked.is_some() => vec!["Asking…".into()],
            None => vec!["The view is off the island's grid.".into()],
            Some(Ok(cell)) => inspectors::cell_lines(&cell),
            Some(Err(e)) => vec![e],
        }
    }
}

/// Marks an entity that stands for an islander, so it can be moved rather
/// than respawned every frame.
#[derive(Component)]
struct Islander(String);

/// Marks the ground, so the estate view can hide it.
#[derive(Component)]
struct Ground;

/// Marks the woods beyond the estate (`forest::marks_in`), so a new cover
/// can replace them.
#[derive(Component)]
struct Woods;

/// The town's houses and the oil fields' derricks on the island view.
#[derive(Component)]
struct Places;

/// Marks everything on the estate, drawn in metres rather than in ten-
/// kilometre units, and hidden unless the estate is what is being looked
/// at.
#[derive(Component)]
struct OnTheEstate;

/// Which of the two frames is being shown.
///
/// Two views rather than one, because one scale cannot hold an island
/// 2,400 km across and a four-metre room: see `scene.rs`. Switching hides
/// one set of entities and shows the other, and moves the camera, rather
/// than rescaling anything -- a rescaled estate would still be measured
/// in six-figure metres and still lose millimetres to `f32`.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default)]
enum Showing {
    #[default]
    Island,
    Estate,
}

impl Showing {
    /// What `--view` was asked for, or the island when it was not asked.
    ///
    /// An unknown word is refused rather than quietly defaulting: a
    /// person who typed `--view estates` wants to be told, not to be
    /// shown the island and left wondering why the flag did nothing.
    fn asked_for(flag: Option<String>) -> Self {
        match flag.as_deref() {
            None | Some("island") => Showing::Island,
            Some("estate") => Showing::Estate,
            Some(other) => {
                eprintln!("--view takes `island` or `estate`, not `{other}`.");
                usage()
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "--help" | "-h" | "help"))
    {
        help();
    }
    refuse_unknown_arguments(&args);

    let island = match (
        flag(&args, "--server"),
        flag(&args, "--scenario"),
        flag(&args, "--snapshot"),
    ) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            eprintln!(
                "--server reads an island somewhere else; --scenario runs one here. Pick one.\n"
            );
            usage()
        }
        (Some(address), None, None) => {
            let token = flag(&args, "--token").or_else(|| std::env::var("ISLAND_TOKEN").ok());
            println!("Reading the island at {address}.");
            Island::remote(&address, token)
        }
        (None, None, None) => {
            eprintln!(
                "island-ui needs an island: --server to read one, or --scenario to run one.\n"
            );
            usage()
        }
        (None, scenario, snapshot) => {
            let data_dir = flag(&args, "--data-dir").unwrap_or_else(|| "island-data".to_string());
            let speed = match flag(&args, "--speed") {
                None => island::serve::sim::SimSpeed::default(),
                Some(text) => text.parse().unwrap_or_else(|e: String| {
                    eprintln!("{e}\n");
                    usage()
                }),
            };
            println!("Starting an island here. This takes a moment on the full one.");
            let local = LocalBackend::start(
                scenario.as_deref().map(std::path::Path::new),
                snapshot.as_deref().map(std::path::Path::new),
                std::path::Path::new(&data_dir),
                speed,
            )
            .unwrap_or_else(|err| {
                eprintln!("{err}");
                std::process::exit(1);
            });
            println!(
                "It is at {}, on loopback, for this process alone.",
                local.address
            );
            Island::embedded(local)
        }
    };

    let island = island.unwrap_or_else(|err| {
        eprintln!("{err}");
        std::process::exit(1);
    });

    if !island.capabilities().world {
        eprintln!(
            "That backend is not simulating an island -- it was started without --scenario, so it \
             has a stored population and nothing to draw. Start it with a scenario, or point this \
             at one that has been."
        );
        std::process::exit(1);
    }

    // Checked before Bevy is assembled, because without it winit panics
    // with a sixteen-frame backtrace about an event loop -- which is a
    // true statement and a useless one for somebody who has just run this
    // over SSH. Measured: that is exactly what happened on the machine
    // this was written on.
    //
    // After the island is read rather than before, deliberately: finding
    // out that the backend is reachable and has a world is useful even on
    // a machine that cannot draw it, and a headless operator checking a
    // connection gets a real answer before the refusal.
    if !has_a_display() {
        eprintln!(
            "island-ui draws a window and this machine has no display: neither DISPLAY nor \
             WAYLAND_DISPLAY is set. The island at {} is reachable and has a world -- it is \
             only the drawing that cannot happen here. Run this where there is a desktop, or \
             read the same island in a browser: `island serve --frontend-only --backend {}`.",
            island.address(),
            island.address()
        );
        std::process::exit(1);
    }

    let terrain = island.terrain().expect("an island has terrain").clone();
    let (width_m, height_m) = terrain.extent_m();
    println!(
        "{} x {} cells of {:.0} m: {:.0} x {:.0} km of island.",
        terrain.rows,
        terrain.cols,
        terrain.cell_size_m,
        width_m / 1000.0,
        height_m / 1000.0
    );

    let assets = asset_root(flag(&args, "--assets"));
    println!("Models from {}.", assets.display());

    // `--view estate` on an island that serves no estate layout would
    // hide the ground, find nothing to show in its place and leave the
    // camera where the island view had put it: a black window with no
    // explanation. The panel already refuses that switch -- its button is
    // disabled when there is no layout -- and a flag should not reach a
    // state the interface deliberately prevents.
    //
    // A backend with no world at all is caught further up and never gets
    // here. The case this is for is a backend that *has* an island and
    // does not serve `/api/world/estate/layout`: an older `island serve`,
    // or one whose layout fetch failed, which `source.rs` deliberately
    // treats as survivable. Seen for real against a backend built before
    // that endpoint existed, which logged "this island served no estate
    // layout" and drew nothing.
    let mut showing = Showing::asked_for(flag(&args, "--view"));
    if showing == Showing::Estate && island.estate().is_none() {
        eprintln!(
            "--view estate was asked for and {} serves no estate layout, so there is nothing \
             to open on. Showing the island instead.",
            island.address()
        );
        showing = Showing::Island;
    }

    // How long to draw for before reporting a frame rate, if anybody
    // asked. Rejected rather than ignored when it is not a number, for
    // the same reason `--view` refuses a word it does not know.
    let measure = flag(&args, "--measure").map(|asked| match asked.parse::<f32>() {
        Ok(seconds) if seconds > 0.0 => seconds,
        _ => {
            eprintln!("--measure takes a number of seconds, not `{asked}`.");
            usage()
        }
    });

    // Rejected rather than rounded when it is not a stride that keeps
    // the chunks closed: 3 draws an island with a crack through it every
    // 64 cells, and silently substituting 2 would hide a typo behind a
    // picture that looks almost right.
    let detail = flag(&args, "--detail").map_or(1, |asked| match asked.parse::<usize>() {
        Ok(stride) if terrain::stride_is_usable(stride) => stride,
        _ => {
            eprintln!(
                "--detail takes one of {:?}, not `{asked}`: it has to divide 64, which is \
                 where the ground's chunks meet.",
                terrain::strides()
            );
            usage()
        }
    });

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::render::RenderPlugin {
                render_creation: wants_the_best_gpu().into(),
                ..default()
            })
            .set(AssetPlugin {
                file_path: assets.to_string_lossy().into_owned(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: format!("Maer-Ken Island — {}", island.address()),
                    // Wider than Bevy's 1280x720 default, because two side
                    // panels and a map between them is what this draws, and
                    // at 1280 the map is the narrowest of the three.
                    resolution: bevy::window::WindowResolution::new(1600, 1000),
                    // A measurement asks what a frame costs, so it is not
                    // held to the display's refresh: under vsync a GPU
                    // reports the monitor's 60 Hz however little each frame
                    // takes (60.0 on an RX 470 for both views, 2026-10-15).
                    present_mode: if measure.is_some() {
                        bevy::window::PresentMode::AutoNoVsync
                    } else {
                        bevy::window::PresentMode::Fifo
                    },
                    ..default()
                }),
                ..default()
            }),
    )
    .add_plugins(EguiPlugin::default())
    .insert_resource(TheIsland(island))
    .insert_resource(Latest::default())
    .insert_resource(View::default())
    .insert_resource(EstateOrigin::default())
    .insert_resource(Panels::default())
    .insert_resource(Press::default())
    .insert_resource(showing)
    .insert_resource(Detail(detail))
    .insert_resource(ClearColor(Color::srgb(0.02, 0.04, 0.08)))
    // Spawning a glTF scene goes through `bevy_world_serialization`,
    // which looks every component up in the type registry and panics
    // on one it does not find. With Bevy's default features that
    // registration happens inside plugins this build leaves out, so
    // the types the models actually carry are registered here. The
    // alternative is turning features back on for the registry
    // alone, which would drag alsa and libudev back with them.
    .register_type::<Transform>()
    .register_type::<GlobalTransform>()
    .register_type::<Visibility>()
    .register_type::<InheritedVisibility>()
    .register_type::<ViewVisibility>()
    .register_type::<Name>()
    .register_type::<bevy::camera::primitives::Aabb>()
    .register_type::<Mesh3d>()
    .register_type::<Children>()
    .register_type::<ChildOf>()
    .register_type::<TransformTreeChanged>()
    // The glTF loader hangs these on the entities it makes, so a
    // model carries them whether or not this application reads them.
    .register_type::<bevy::gltf::GltfExtras>()
    .register_type::<bevy::gltf::GltfSceneExtras>()
    .register_type::<bevy::gltf::GltfSceneName>()
    .register_type::<bevy::gltf::GltfMeshExtras>()
    .register_type::<bevy::gltf::GltfMeshName>()
    .register_type::<bevy::gltf::GltfMaterialExtras>()
    .register_type::<bevy::gltf::GltfMaterialName>()
    .add_systems(
        Startup,
        (
            build_ground,
            build_the_estate,
            light_the_island,
            prepare_trunks,
            hang_the_portraits,
        ),
    )
    .add_systems(
        Update,
        (
            say_what_is_drawing,
            read_the_island,
            tint_the_ground,
            plant_the_forest,
            mark_the_places,
            grow_the_stems,
            lay_the_stands,
            pick_a_view,
            drive_the_camera,
            pick_on_the_estate,
            place_islanders,
            show_what_was_chosen,
            outline_the_interiors,
        )
            .chain(),
    )
    .add_systems(EguiPrimaryContextPass, panels);

    if let Some(seconds) = measure {
        // Sixty warm-up frames: the first ones carry shader compilation
        // and the terrain upload, and counting those would report a
        // number nobody experiences after the first second.
        app.insert_resource(Measure {
            seconds,
            warm: 60,
            seen: 0,
            started: None,
            frames: 0,
        })
        .add_systems(Update, measure_frames);
    }

    app.run();
}

/// Build the ground once. Terrain cannot change -- the island refuses
/// every terrain edit -- so this runs at startup and never again.
fn build_ground(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    island: Res<TheIsland>,
    detail: Res<Detail>,
) {
    let Some(ground) = island.0.terrain() else {
        return;
    };
    // The land's colour is per vertex, from what stands on each cell
    // (`tint_the_ground` redraws it as the cover changes), and the
    // material only lights it.
    let snapshot = island.0.snapshot();
    let cover = (*snapshot.cover).as_ref();
    let peak = cover.map_or(0.0, |cover| cover.peak_kgc_m2());
    let land = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.95,
        ..default()
    });
    let sea = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.17, 0.31),
        perceptual_roughness: 0.25,
        ..default()
    });

    let chunks = terrain::chunks_at(ground, detail.0);
    let count = chunks.len();
    let triangles: usize = chunks.iter().map(|chunk| chunk.triangles()).sum();
    for chunk in chunks {
        // A chunk is drawn twice: once as land and once as sea, each with
        // only its own triangles. Splitting by vertex would need one
        // material per vertex, which is not a thing; splitting the
        // triangles is, and it means a coastline is a real edge rather
        // than a blend between two colours.
        for (is_land, material) in [(true, land.clone()), (false, sea.clone())] {
            let Some(mut mesh) = chunk_mesh(&chunk, is_land) else {
                continue;
            };
            if !is_land {
                commands.spawn((
                    Ground,
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                ));
                continue;
            }
            let colours = match cover {
                Some(cover) => terrain::chunk_colours(&chunk, cover, peak),
                None => vec![BARE_LAND; chunk.positions.len()],
            };
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, linear_colours(colours));
            commands.spawn((
                Ground,
                LandTint {
                    rows: chunk.sampled_rows.clone(),
                    cols: chunk.sampled_cols.clone(),
                },
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material),
                Transform::IDENTITY,
            ));
        }
    }
    info!(
        "{count} chunks of ground, {triangles} triangles at detail {}",
        detail.0
    );
    println!(
        "Ground: {count} chunks, {triangles} triangles (every {} cell{}).",
        detail.0,
        if detail.0 == 1 { "" } else { "s" }
    );
}

/// The land's one green, from a server that serves no cover.
const BARE_LAND: [f32; 3] = [0.33, 0.42, 0.26];

/// A land chunk's sampled grid rows and columns, kept so its colours can
/// be redrawn from a new cover without rebuilding the mesh.
#[derive(Component)]
struct LandTint {
    rows: Vec<usize>,
    cols: Vec<usize>,
}

/// sRGB colours as the linear RGBA a mesh's colour attribute holds.
fn linear_colours(colours: Vec<[f32; 3]>) -> Vec<[f32; 4]> {
    colours
        .into_iter()
        .map(|[r, g, b]| Color::srgb(r, g, b).to_linear().to_f32_array())
        .collect()
}

/// Recolour the land when the poller brings a new cover: the forest grows
/// and is cut, and the ground beyond the yard should show it. Only the
/// colour attribute changes; the shape is the terrain's and never moves.
fn tint_the_ground(
    latest: Res<Latest>,
    mut drawn: Local<usize>,
    mut meshes: ResMut<Assets<Mesh>>,
    land: Query<(&LandTint, &Mesh3d)>,
) {
    let Some(cover) = (*latest.0.cover).as_ref() else {
        return;
    };
    // The poller replaces the whole read, so the pointer says whether it
    // is a new one.
    let read = std::sync::Arc::as_ptr(&latest.0.cover) as usize;
    if *drawn == read {
        return;
    }
    *drawn = read;
    let peak = cover.peak_kgc_m2();
    for (tint, mesh) in &land {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            let colours = terrain::sampled_colours(&tint.rows, &tint.cols, cover, peak);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, linear_colours(colours));
        }
    }
}

/// Immutable inputs shared by the forest system. Grouping them keeps
/// Bevy's injected system parameters within Clippy's argument limit.
#[derive(SystemParam)]
struct ForestScene<'w> {
    latest: Res<'w, Latest>,
    island: Res<'w, TheIsland>,
    showing: Res<'w, Showing>,
}

/// Stand marks up from the ground in proportion to its biomass, one merged
/// mesh per ground chunk, and replace them when the poller brings a new
/// cover. They go with the ground: shown on the island, hidden on the
/// estate.
fn plant_the_forest(
    mut commands: Commands,
    scene: ForestScene,
    mut drawn: Local<usize>,
    mut look: Local<Option<Handle<StandardMaterial>>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<Woods>>,
) {
    let (Some(ground), Some(cover)) = (scene.island.0.terrain(), (*scene.latest.0.cover).as_ref())
    else {
        return;
    };
    let read = std::sync::Arc::as_ptr(&scene.latest.0.cover) as usize;
    if *drawn == read {
        return;
    }
    *drawn = read;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let material = look
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(
                    terrain::CLOSED_STAND[0],
                    terrain::CLOSED_STAND[1],
                    terrain::CLOSED_STAND[2],
                ),
                perceptual_roughness: 0.9,
                ..default()
            })
        })
        .clone();
    let visibility = if *scene.showing == Showing::Island {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let peak = cover.peak_kgc_m2();
    let (chunk_rows, chunk_cols) = terrain::chunk_grid(ground);
    let mut total = 0;
    for chunk_row in 0..chunk_rows {
        for chunk_col in 0..chunk_cols {
            let (row0, col0) = (
                chunk_row * terrain::CHUNK_CELLS,
                chunk_col * terrain::CHUNK_CELLS,
            );
            let marks = forest::marks_in(
                ground,
                cover,
                peak,
                row0..row0 + terrain::CHUNK_CELLS,
                col0..col0 + terrain::CHUNK_CELLS,
            );
            if marks.is_empty() {
                continue;
            }
            total += marks.len();
            commands.spawn((
                Ground,
                Woods,
                Mesh3d(meshes.add(woods_mesh(&marks))),
                MeshMaterial3d(material.clone()),
                Transform::IDENTITY,
                visibility,
            ));
        }
    }
    info!("the island's woods: {total} marks from the standing biomass");
}

/// Draw the town's houses, the oil fields' derricks and the wildfires, again whenever what
/// they show has changed. They go with the ground, like the woods.
fn mark_the_places(
    mut commands: Commands,
    scene: ForestScene,
    mut drawn: Local<Vec<places::Symbol>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<Places>>,
) {
    let Some(ground) = scene.island.0.terrain() else {
        return;
    };
    let latest = &scene.latest.0;
    let symbols = places::symbols(
        ground,
        (*latest.town).as_ref(),
        &latest.oil_fields,
        &latest.world.fires,
    );
    if *drawn == symbols {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let visibility = if *scene.showing == Showing::Island {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for symbol in &symbols {
        let w = symbol.width;
        // A house is a block, a derrick a tall thin spire, a fire a low glow.
        let (mesh, lift, colour) = match symbol.kind {
            places::Kind::Home => (
                Mesh::from(Cuboid::new(w, 0.8 * w, w)),
                0.4 * w,
                Color::srgb(0.93, 0.86, 0.72),
            ),
            places::Kind::EmptyHome => (
                Mesh::from(Cuboid::new(w, 0.8 * w, w)),
                0.4 * w,
                Color::srgb(0.45, 0.43, 0.42),
            ),
            places::Kind::Derrick => (
                Mesh::from(Cone::new(0.5 * w, 3.0 * w)),
                1.5 * w,
                Color::srgb(0.72, 0.22, 0.14),
            ),
            places::Kind::SpentDerrick => (
                Mesh::from(Cone::new(0.5 * w, 3.0 * w)),
                1.5 * w,
                Color::srgb(0.35, 0.33, 0.32),
            ),
            places::Kind::Fire => (
                Mesh::from(Cone::new(0.7 * w, 1.6 * w)),
                0.8 * w,
                Color::srgb(1.0, 0.4, 0.05),
            ),
        };
        commands.spawn((
            Ground,
            Places,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: colour,
                emissive: if symbol.kind == places::Kind::Fire {
                    LinearRgba::rgb(4.0, 1.0, 0.1)
                } else {
                    LinearRgba::BLACK
                },
                perceptual_roughness: 0.8,
                ..default()
            })),
            Transform::from_xyz(symbol.base.x, symbol.base.y + lift, symbol.base.z),
            visibility,
        ));
    }
    info!("the island's places: {} symbols", symbols.len());
    *drawn = symbols;
}

/// Each mark as a four-sided spire, its base a quarter of its block wide
/// and its height half the block: a map symbol, not a tree to scale.
fn woods_mesh(marks: &[forest::Mark]) -> Mesh {
    let mut positions = Vec::with_capacity(marks.len() * 12);
    let mut normals = Vec::with_capacity(marks.len() * 12);
    for mark in marks {
        let (r, h) = (mark.block_units / 8.0, mark.block_units / 2.0);
        let b = Vec3::new(mark.base.x, mark.base.y, mark.base.z);
        let top = b + Vec3::Y * h;
        let corners = [
            b + Vec3::new(-r, 0.0, -r),
            b + Vec3::new(r, 0.0, -r),
            b + Vec3::new(r, 0.0, r),
            b + Vec3::new(-r, 0.0, r),
        ];
        for i in 0..4 {
            let (a, c) = (corners[i], corners[(i + 1) % 4]);
            let normal = (top - a).cross(c - a).normalize_or_zero();
            for p in [a, top, c] {
                positions.push(p.to_array());
                normals.push(normal.to_array());
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh
}

/// One chunk's triangles, kept to the land ones or the sea ones.
///
/// `None` when none of them qualify, so an all-sea chunk does not spawn an
/// empty land mesh and vice versa. An empty mesh is not free: it is a draw
/// call and an entity, and on 285 chunks that is 285 of each for nothing.
fn chunk_mesh(chunk: &terrain::Chunk, want_land: bool) -> Option<Mesh> {
    let kept: Vec<u32> = chunk
        .indices
        .chunks_exact(3)
        .filter(|tri| {
            // A triangle belongs to the land if any of its corners do, so
            // the coastline is drawn rather than falling in the gap
            // between the two meshes.
            tri.iter()
                .any(|i| chunk.land.get(*i as usize).copied().unwrap_or(false))
                == want_land
        })
        .flatten()
        .copied()
        .collect();
    if kept.is_empty() {
        return None;
    }
    // Land is recoloured as biomass changes, so its mesh must remain in
    // the main world after render extraction. Sea meshes are immutable.
    let usages = if want_land {
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD
    } else {
        RenderAssetUsages::RENDER_WORLD
    };
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, usages);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        chunk
            .positions
            .iter()
            .map(|p| [p.x, p.y, p.z])
            .collect::<Vec<[f32; 3]>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, chunk.normals.clone());
    mesh.insert_indices(Indices::U32(kept));
    Some(mesh)
}

/// The founders' estate, in metres, hidden until somebody asks for it.
///
/// Built once at startup: the buildings are placed when the island
/// bootstraps and nothing on this island moves one.
///
/// Every shape here is the simulation's own -- a building is its
/// footprint, a room is its rectangle, a thing is at the metres it stands
/// on. The models from `assets/` are hung on those shapes rather than
/// consulted for them: a model at the wrong scale makes an odd-looking
/// shed, and a footprint taken from a model would make the island
/// disagree with itself.
fn build_the_estate(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    island: Res<TheIsland>,
) {
    let Some(layout) = island.0.estate() else {
        warn!("this island served no estate layout, so there is nothing to draw of the estate");
        return;
    };

    let box_for = |size: (f32, f32, f32)| Cuboid::new(size.0, size.1, size.2).mesh().build();
    let colour = |r: f32, g: f32, b: f32, alpha: f32| StandardMaterial {
        base_color: Color::srgba(r, g, b, alpha),
        alpha_mode: if alpha < 1.0 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        },
        perceptual_roughness: 0.9,
        ..default()
    };

    // The cleared ground first, so everything else stands on something.
    let yard = estate::yard(layout);
    commands.spawn((
        OnTheEstate,
        Mesh3d(meshes.add(box_for(yard.size_m))),
        MeshMaterial3d(materials.add(colour(0.42, 0.44, 0.33, 1.0))),
        Transform::from_xyz(yard.at.x, yard.at.y, yard.at.z),
        Visibility::Hidden,
    ));

    // The floor of the wood the stems stand in: the box `stems.rs` asks
    // the island about, a little below the yard so the two never fight
    // for the same pixels. Without it a trunk beyond the yard stands on
    // nothing, and from the estate camera's angle a wood of trunks over
    // black reads as rain. Flat at the yard's level, as the yard is: the
    // layout serves no terrain heights to draw it otherwise.
    //
    // One flat green until the island's picture of its stand cover
    // arrives (`lay_the_stands`), then that picture: each corner carries
    // where it falls on the patch's image, so the wood's floor shows the
    // stand under the trunks at the island's own 5 m.
    let (west, south, east, north) = stems::neighbourhood(layout);
    let origin = (layout.patch.x0, layout.patch.y0);
    let corners = [
        scene::estate_of(origin, west, south, 0.0),
        scene::estate_of(origin, east, south, 0.0),
        scene::estate_of(origin, east, north, 0.0),
        scene::estate_of(origin, west, north, 0.0),
    ];
    const FLOOR_Y: f32 = -0.03;
    let mut floor = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    floor.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        corners.map(|p| [p.x, FLOOR_Y, p.z]).to_vec(),
    );
    floor.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4]);
    floor.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        corners.map(|p| stems::stand_uv(layout, p)).to_vec(),
    );
    // Wound so the face looks up: seen from above, with east to the right
    // and north (-z) at the top, south-west, south-east, north-east runs
    // anticlockwise. The other way round it is culled, which is how the
    // terrain first drew as nothing.
    floor.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    let floor_look = materials.add(colour(0.24, 0.30, 0.18, 1.0));
    commands.insert_resource(WoodFloor(floor_look.clone()));
    commands.spawn((
        OnTheEstate,
        Mesh3d(meshes.add(floor)),
        MeshMaterial3d(floor_look),
        Transform::IDENTITY,
        Visibility::Hidden,
    ));

    // Buildings as their real footprints, translucent so the rooms and
    // the things inside them can be seen without a cutaway.
    for building in estate::buildings(layout) {
        commands.spawn((
            OnTheEstate,
            Mesh3d(meshes.add(box_for(building.size_m))),
            MeshMaterial3d(materials.add(colour(0.72, 0.68, 0.58, 0.35))),
            Transform::from_xyz(building.at.x, building.at.y, building.at.z)
                .with_rotation(Quat::from_rotation_y(building.rotation_deg.to_radians())),
            Visibility::Hidden,
        ));
    }

    for room in estate::rooms(layout) {
        // The computer room gets its own colour, because it is the room
        // this application exists to be able to show.
        let is_computers = room.name.contains("Computer");
        commands.spawn((
            OnTheEstate,
            Mesh3d(meshes.add(box_for(room.size_m))),
            MeshMaterial3d(materials.add(if is_computers {
                colour(0.30, 0.42, 0.55, 1.0)
            } else {
                colour(0.55, 0.50, 0.44, 1.0)
            })),
            Transform::from_xyz(room.at.x, room.at.y, room.at.z),
            Visibility::Hidden,
        ));
    }

    let mut things = 0usize;
    let mut modelled = 0usize;
    for thing in estate::things(layout) {
        let at = Transform::from_xyz(thing.at.x, thing.at.y, thing.at.z);
        // A box at the size such a thing is, always: the model may be at
        // any scale, and a thing that is only a model is a thing that
        // vanishes when the model does not load.
        commands.spawn((
            OnTheEstate,
            Mesh3d(meshes.add(box_for(thing.size_m))),
            MeshMaterial3d(materials.add(match thing.kind.as_str() {
                "Computer" => colour(0.85, 0.87, 0.92, 1.0),
                "Vehicle" => colour(0.55, 0.35, 0.25, 1.0),
                _ => colour(0.62, 0.58, 0.50, 1.0),
            })),
            at,
            Visibility::Hidden,
        ));
        things += 1;
        if let Some(model) = thing.model {
            commands.spawn((
                OnTheEstate,
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model.path))),
                at,
                Visibility::Hidden,
            ));
            modelled += 1;
        }
    }
    info!(
        "the estate: {} buildings, {} rooms, {things} things ({modelled} with models of their own)",
        layout.buildings.len(),
        layout.spaces.len()
    );
}

/// Everything drawn in one frame, asked for by the marker that says which.
///
/// Three of these in one signature, and Bevy insists each excludes the
/// other two: without the `Without`s the borrow checker cannot know the
/// three sets are disjoint and the system will not build. Named rather
/// than written out because clippy is right that the written-out form is
/// unreadable, and because naming it puts the rule -- one marker, the
/// other two excluded -- in one place instead of three.
type OnlyIn<'w, 's, Marker, NotA, NotB> =
    Query<'w, 's, &'static mut Visibility, (With<Marker>, Without<NotA>, Without<NotB>)>;

/// How finely the ground is sampled: 1 is every cell, 2 every second.
///
/// A knob rather than a constant because the right answer depends on the
/// adapter, and the adapter is not known until the window opens. See
/// `--detail` and `docs/island/RENDER_STACK.md` for the measurements
/// that set the default.
#[derive(Resource, Clone, Copy)]
struct Detail(usize);

/// Ask for the best graphics adapter the machine has, in this
/// repository's own words.
///
/// `PowerPreference::HighPerformance` is already Bevy's default, so this
/// changes no behaviour today. It is here because a default is somebody
/// else's decision: a Bevy upgrade that changed it would quietly move
/// this application onto an integrated adapter on every laptop that has
/// both, and the only symptom would be a frame rate nobody could explain.
/// Asking out loud costs four lines and makes that a compile-time fact
/// of this crate rather than a property of a dependency.
///
/// What it cannot do is conjure hardware. On a machine with no GPU this
/// still resolves to a software rasteriser, which is what
/// `say_what_is_drawing` exists to announce.
fn wants_the_best_gpu() -> bevy::render::settings::WgpuSettings {
    bevy::render::settings::WgpuSettings {
        power_preference: bevy::render::settings::PowerPreference::HighPerformance,
        ..default()
    }
}

/// Say which graphics adapter this actually got, once, at startup.
///
/// `wants_the_best_gpu` asks for `PowerPreference::HighPerformance`, so
/// this application takes the best GPU a machine has. What it did not do
/// was *say* which one it ended up with -- and
/// the difference between a GPU and a software rasteriser is not subtle.
/// Measured on this island at 1600x1000 under lavapipe: 0.6 frames per
/// second on the island view and 10.8 on the estate. Somebody whose
/// driver is missing sees those numbers and no reason for them.
///
/// So it is said, and a CPU adapter is called what it is. Nothing in
/// this code is wrong when that fires -- the remedy is a driver, and the
/// message says so rather than leaving a reader to infer it from a frame
/// rate.
///
/// Two signals, because either alone misses a case.
///
/// `wgpu`'s `DeviceType` is not re-exported through Bevy's public
/// surface at this version -- `settings` re-exports `Backends`,
/// `PowerPreference` and a handful more, not this -- so the kind is read
/// as its printed name. That would be fragile as a bare `== "Cpu"`: a
/// change to `wgpu`'s `Debug` output would stop the warning firing and
/// say nothing, which is the worst way for a check to fail. So every
/// variant it can print is named and anything else is reported as
/// unrecognised, turning a drift into a message rather than a silence.
/// (The alternative, a direct `wgpu-types` pin here, buys compile-time
/// safety for a version coupling a window does not otherwise need.)
///
/// The adapter's *name* is checked as well, and not merely as a
/// backstop: a software rasteriser does not always admit to being one.
/// lavapipe reports `Cpu` honestly; SwiftShader and some virtualised
/// stacks report `VirtualGpu` or `Other` while rasterising on the CPU
/// just the same.
fn drawing_on_the_cpu(kind: &str, name: &str) -> bool {
    const SOFTWARE: [&str; 4] = ["llvmpipe", "lavapipe", "swiftshader", "softpipe"];
    let lowered = name.to_ascii_lowercase();
    kind == "Cpu" || SOFTWARE.iter().any(|known| lowered.contains(known))
}

fn say_what_is_drawing(
    adapter: Res<bevy::render::renderer::RenderAdapterInfo>,
    mut said: Local<bool>,
) {
    if *said {
        return;
    }
    *said = true;
    let info = &**adapter;
    let kind = format!("{:?}", info.device_type);
    if !matches!(
        kind.as_str(),
        "Cpu" | "DiscreteGpu" | "IntegratedGpu" | "VirtualGpu" | "Other"
    ) {
        warn!(
            "this adapter reports its kind as `{kind}`, which is not one this build knows. \
             The software-rasteriser check may be looking for the wrong word -- see \
             `drawing_on_the_cpu`."
        );
    }
    if drawing_on_the_cpu(&kind, &info.name) {
        warn!(
            "drawing on the CPU: `{}` ({}) is a software rasteriser, not a GPU. The island \
             view runs at about 0.6 frames a second this way, against 10.8 for the estate. \
             Nothing is misdrawn and nothing here needs fixing -- it is slow because no \
             graphics driver was found. Install one (on Linux, a Vulkan driver for your \
             card) and this goes away. Until then `--detail 4` draws the island at about \
             3.2 frames a second and still shows its relief, its coastline and the trench.",
            info.name, info.backend
        );
    } else {
        info!("drawing on {} ({kind} via {})", info.name, info.backend);
    }
    println!(
        "Drawing on {} — {kind}, {} backend.",
        info.name, info.backend
    );
}

/// Counting frames, when somebody asked for a frame rate.
///
/// Not a general diagnostic: it exists so that "what does this cost to
/// draw" has an answer measured on the machine asking, instead of a
/// claim. `warm` is skipped before counting starts, because the first
/// frames include shader compilation and the terrain upload and are not
/// what anybody means by a frame rate.
#[derive(Resource)]
struct Measure {
    seconds: f32,
    warm: u32,
    seen: u32,
    started: Option<std::time::Instant>,
    frames: u64,
}

/// Count frames for the asked-for span, say what it was, and stop.
fn measure_frames(
    mut measure: ResMut<Measure>,
    mut quit: MessageWriter<bevy::app::AppExit>,
    island: Res<TheIsland>,
) {
    if measure.seen < measure.warm {
        measure.seen += 1;
        return;
    }
    let started = *measure.started.get_or_insert_with(std::time::Instant::now);
    measure.frames += 1;
    let elapsed = started.elapsed().as_secs_f32();
    if elapsed < measure.seconds {
        return;
    }
    println!(
        "{:.1} frames per second: {} frames in {:.1} s, after {} warm-up frames, drawing {}.",
        measure.frames as f32 / elapsed,
        measure.frames,
        elapsed,
        measure.warm,
        island.0.address()
    );
    quit.write(bevy::app::AppExit::Success);
}

/// Marks a tree's trunk on the estate, so a fresh read can replace them.
#[derive(Component)]
struct Trunk;

/// One cylinder and two colours shared by every trunk: a wood is
/// thousands of the same mesh at different scales.
#[derive(Resource)]
struct TrunkLook {
    mesh: Handle<Mesh>,
    tree: Handle<StandardMaterial>,
    shrub: Handle<StandardMaterial>,
}

fn prepare_trunks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let bark = |r: f32, g: f32, b: f32| StandardMaterial {
        base_color: Color::srgb(r, g, b),
        perceptual_roughness: 0.95,
        ..default()
    };
    commands.insert_resource(TrunkLook {
        // Unit radius and height, scaled to each stem.
        mesh: meshes.add(Cylinder::new(1.0, 1.0)),
        tree: materials.add(bark(0.36, 0.27, 0.19)),
        shrub: materials.add(bark(0.33, 0.40, 0.24)),
    });
}

/// The estate's stems, redrawn whenever the poller brings a new read of
/// them (`stems::TREE_POLL`): each a trunk as tall and thick as the island
/// says it is, standing where it stands.
fn grow_the_stems(
    mut commands: Commands,
    latest: Res<Latest>,
    island: Res<TheIsland>,
    look: Option<Res<TrunkLook>>,
    showing: Res<Showing>,
    mut drawn: Local<usize>,
    old: Query<Entity, With<Trunk>>,
) {
    let (Some(look), Some(layout)) = (look, island.0.estate()) else {
        return;
    };
    let Some(trees) = latest.0.trees.as_ref() else {
        return;
    };
    // The poller replaces the whole read, so the pointer says whether it
    // is a new one.
    let read = std::sync::Arc::as_ptr(&latest.0.trees) as usize;
    if *drawn == read {
        return;
    }
    *drawn = read;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let visibility = if *showing == Showing::Estate {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let all = stems::stems(trees, (layout.patch.x0, layout.patch.y0));
    for stem in &all {
        commands.spawn((
            OnTheEstate,
            Trunk,
            Mesh3d(look.mesh.clone()),
            MeshMaterial3d(if stem.shrub {
                look.shrub.clone()
            } else {
                look.tree.clone()
            }),
            Transform::from_xyz(stem.base.x, stem.base.y + stem.height_m / 2.0, stem.base.z)
                .with_scale(Vec3::new(stem.radius_m, stem.height_m, stem.radius_m)),
            visibility,
        ));
    }
    info!(
        "the estate's wood: {} stems drawn of {} in view ({} in the patch)",
        all.len(),
        trees.in_box,
        trees.total
    );
}

/// The look of the wood's floor, which `lay_the_stands` textures with the
/// island's picture of its stand cover once that arrives.
#[derive(Resource)]
struct WoodFloor(Handle<StandardMaterial>);

/// The stand picture's request, off the frame thread like every other
/// read, and asked again every [`stems::STAND_POLL`].
#[derive(Default)]
struct StandRead {
    asked_at: Option<std::time::Instant>,
    answer: PngSlot,
}

/// A picture another thread fills in, or why it could not.
type PngSlot = std::sync::Arc<std::sync::Mutex<Option<Result<Vec<u8>, String>>>>;

/// Lay the island's picture of the patch's stand cover (`/api/patch.png`)
/// on the wood's floor, and refresh it as the stand changes.
///
/// A failed read or an undecodable picture leaves the floor as it was and
/// says so once; the trunks stand on plain ground rather than none.
fn lay_the_stands(
    island: Res<TheIsland>,
    floor: Option<Res<WoodFloor>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut read: Local<StandRead>,
) {
    let Some(floor) = floor else {
        return;
    };
    let got = read.answer.lock().ok().and_then(|mut slot| slot.take());
    match got {
        Some(Ok(png)) => {
            match Image::from_buffer(
                &png,
                bevy::image::ImageType::Extension("png"),
                bevy::image::CompressedImageFormats::NONE,
                true,
                // One stand cell per pixel, shown as cells rather than
                // blurred into a gradient the island never computed.
                bevy::image::ImageSampler::nearest(),
                RenderAssetUsages::RENDER_WORLD,
            ) {
                Ok(picture) => {
                    if let Some(mut look) = materials.get_mut(&floor.0) {
                        look.base_color = Color::WHITE;
                        look.base_color_texture = Some(images.add(picture));
                    }
                }
                Err(e) => warn!("the island's stand picture could not be read: {e}"),
            }
        }
        Some(Err(e)) => warn!("the island's stand picture was not served: {e}"),
        None => {}
    }
    if read
        .asked_at
        .is_some_and(|at| at.elapsed() < stems::STAND_POLL)
    {
        return;
    }
    read.asked_at = Some(std::time::Instant::now());
    let (client, slot) = (island.0.client().clone(), read.answer.clone());
    std::thread::spawn(move || {
        let got = client.patch_png().map_err(|e| e.to_string());
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(got);
        }
    });
}

/// The rooms' walls as outlines on their floors, and each door as an
/// upright line from the floor to its building's eaves, every frame the
/// estate is shown (gizmos are drawn afresh each frame). Lines, not
/// solids: the island says where a wall and a door are and nothing about
/// how thick or tall they are.
fn outline_the_interiors(mut gizmos: Gizmos, showing: Res<Showing>, island: Res<TheIsland>) {
    if *showing != Showing::Estate {
        return;
    }
    let Some(layout) = island.0.estate() else {
        return;
    };
    let wall = Color::srgb(0.85, 0.82, 0.74);
    let door = Color::srgb(0.95, 0.62, 0.25);
    let at = |p: Point| Vec3::new(p.x, p.y, p.z);
    for (_, corners) in estate::room_outlines(layout) {
        gizmos.linestrip(corners.iter().chain(corners.first()).map(|&p| at(p)), wall);
    }
    for (foot, eaves) in estate::door_marks(layout) {
        let foot = at(foot);
        gizmos.line(foot, foot + Vec3::Y * eaves, door);
    }
}

/// Show one frame and hide the other, and move the camera with it.
fn show_what_was_chosen(
    showing: Res<Showing>,
    island: Res<TheIsland>,
    mut view: ResMut<View>,
    mut ground: OnlyIn<Ground, OnTheEstate, Islander>,
    mut estate_parts: OnlyIn<OnTheEstate, Ground, Islander>,
    mut islanders: OnlyIn<Islander, Ground, OnTheEstate>,
) {
    if !showing.is_changed() {
        return;
    }
    let on_the_island = *showing == Showing::Island;
    let show = |visible: bool| {
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for mut visibility in &mut ground {
        *visibility = show(on_the_island);
    }
    for mut visibility in &mut islanders {
        *visibility = show(on_the_island);
    }
    for mut visibility in &mut estate_parts {
        *visibility = show(!on_the_island);
    }

    match *showing {
        Showing::Island => view.0.look_at(Point::new(0.0, 0.0, 0.0), 320.0),
        Showing::Estate => {
            if let Some((focus, distance)) = island.0.estate().and_then(estate::framing) {
                view.0.look_at(focus, distance);
                // Lower than the island view: a yard is read from an
                // angle, not from overhead.
                view.0.pitch = 0.6;
            }
        }
    }
}

/// The sun, and enough ambient light that a shaded slope is still legible.
fn light_the_island(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(60.0, 120.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // `GlobalAmbientLight` rather than `AmbientLight`: in 0.19 the latter
    // is a per-camera component and only the former is a resource.
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.7, 0.8, 1.0),
        brightness: 220.0,
        ..default()
    });
    commands.spawn((
        Camera3d::default(),
        // Bevy's default, TonyMcMapface, reads a KTX2 lookup table, and the
        // KTX2 loader is left out (see Cargo.toml). This one is computed
        // in the shader and is the closest of those in look: neutral in
        // the darks and mids, brights desaturating.
        bevy::core_pipeline::tonemapping::Tonemapping::SomewhatBoringDisplayTransform,
        Transform::from_xyz(0.0, 200.0, 240.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Copy what the poller last read, once a frame.
fn read_the_island(
    island: Res<TheIsland>,
    mut latest: ResMut<Latest>,
    mut origin: ResMut<EstateOrigin>,
) {
    latest.0 = island.0.snapshot();
    if origin.0 == (0.0, 0.0) && latest.0.ever_read {
        let land = &latest.0.world.land;
        origin.0 = (
            latest.0.world.estate.cell.1 as f64 * land.cell_size_m,
            latest.0.world.estate.cell.0 as f64 * land.cell_size_m,
        );
    }
}

/// `i` and `e` pick which frame to look at.
///
/// Its own system rather than two more branches inside
/// `drive_the_camera`, because picking a frame is not the camera's job
/// -- and because that system was already at seven parameters, which is
/// the number above which clippy stops accepting them and a reasonable
/// place to notice a function has grown a second subject. Adding the
/// keys there took it to nine and `-D warnings` refused it, which is the
/// lint doing exactly what it is for.
///
/// Keys work whether or not the pointer is over a panel: they are how
/// somebody gets back to a known view after losing themselves, and a
/// panel is the easiest thing to lose a pointer behind. `i` recentres
/// the island as well as selecting it, because pressing it while already
/// on the island is what somebody lost does.
fn pick_a_view(
    keys: Res<ButtonInput<KeyCode>>,
    mut showing: ResMut<Showing>,
    mut view: ResMut<View>,
    island: Res<TheIsland>,
) {
    if keys.just_pressed(KeyCode::KeyI) {
        *showing = Showing::Island;
        view.0.look_at(Point::new(0.0, 0.0, 0.0), 320.0);
    }
    // Ignored rather than obeyed when there is no estate, for the same
    // reason `--view estate` is refused: hiding the ground and finding
    // nothing to show in its place is a black window with no
    // explanation. The panel's own button is disabled in that case too.
    if keys.just_pressed(KeyCode::KeyE) && island.0.estate().is_some() {
        *showing = Showing::Estate;
    }
}

/// Mouse into the camera, through the tested arithmetic.
fn drive_the_camera(
    mut view: ResMut<View>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    mut motion: MessageReader<bevy::input::mouse::MouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut contexts: EguiContexts,
) {
    // A drag that started on a panel belongs to the panel. Without this
    // the island spins while somebody drags a slider.
    let over_ui = contexts
        .ctx_mut()
        .map(|ctx| ctx.egui_wants_pointer_input())
        .unwrap_or(false);

    let mut turn = Vec2::ZERO;
    for moved in motion.read() {
        turn += moved.delta;
    }
    let mut zoom = 0.0_f32;
    for scrolled in wheel.read() {
        zoom += scrolled.y;
    }

    if !over_ui {
        if buttons.pressed(MouseButton::Left) {
            view.0.turn(-turn.x * 0.005, turn.y * 0.005);
        }
        if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
            view.0.pan(-turn.x * 0.001, turn.y * 0.001);
        }
        if zoom != 0.0 {
            // Exponential, so one notch is the same proportion whether the
            // camera is over the island or over a bedroom.
            view.0.zoom(0.9_f32.powf(zoom));
        }
    }

    if let Ok(mut transform) = camera.single_mut() {
        let eye = view.0.eye();
        let focus = view.0.focus;
        *transform = Transform::from_xyz(eye.x, eye.y, eye.z)
            .looking_at(Vec3::new(focus.x, focus.y, focus.z), Vec3::Y);
    }
}

/// A click on the estate picks what is under the pointer, through the
/// tested geometry in `estate.rs`.
///
/// A click is a press and a release with the pointer nearly still: the
/// same button turns the camera when it is dragged, and the end of a
/// drag picking whatever it happened to finish over would make every turn
/// of the view change the inspector. Over a panel the click is the
/// panel's. On the island view nothing is pickable -- a building there is
/// a thousandth of a pixel -- so the pick is left as it was.
fn pick_on_the_estate(
    showing: Res<Showing>,
    // The island's layout and its latest read, whose trees can be picked.
    (island, latest): (Res<TheIsland>, Res<Latest>),
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<(&Camera, &Transform), With<Camera3d>>,
    // Together because they change together: what the press was, and what
    // its click picked.
    (mut press, mut panels): (ResMut<Press>, ResMut<Panels>),
    mut contexts: EguiContexts,
) {
    /// How far, in pixels, a press may wander and still be a click.
    const STILL_PX: f32 = 4.0;

    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    if buttons.just_pressed(MouseButton::Left) {
        let over_ui = contexts
            .ctx_mut()
            .map(|ctx| ctx.egui_wants_pointer_input())
            .unwrap_or(false);
        *press = Press {
            at: if over_ui { None } else { cursor },
            travelled: 0.0,
        };
        return;
    }
    if buttons.pressed(MouseButton::Left) {
        if let (Some(start), Some(now)) = (press.at, cursor) {
            press.travelled = press.travelled.max(start.distance(now));
        }
        return;
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let (Some(_), Some(cursor)) = (press.at.take(), cursor) else {
        return;
    };
    if press.travelled > STILL_PX || *showing != Showing::Estate {
        return;
    }
    let (Some(layout), Ok((camera, pose))) = (island.0.estate(), camera.single()) else {
        return;
    };
    // The pose `drive_the_camera` set this frame, not the `GlobalTransform`
    // Bevy propagates from it in `PostUpdate`: that is still last frame's,
    // and a ray from it would miss a small thing while the view moves. The
    // camera has no parent, so its own transform is its place in the world.
    let Ok(ray) = camera.viewport_to_world(&GlobalTransform::from(*pose), cursor) else {
        return;
    };
    let from = Point::new(ray.origin.x, ray.origin.y, ray.origin.z);
    let along = Point::new(ray.direction.x, ray.direction.y, ray.direction.z);
    // A click on nothing clears the pick, the way clicking empty desktop
    // deselects: a stale description of something no longer under
    // attention is worse than none.
    // The trunks as they are drawn, from the same read `grow_the_stems`
    // drew them from, so what is clicked is what is on screen.
    let trunks = (*latest.0.trees).as_ref().map_or_else(Vec::new, |trees| {
        stems::stems(trees, (layout.patch.x0, layout.patch.y0))
    });
    panels.picked = estate::pick(layout, &trunks, from, along);
}

/// Move the islanders to where the island says they are.
///
/// Moved rather than respawned: a person is the same person between
/// frames, and despawning and respawning them every frame would throw away
/// whatever the renderer had cached about them several times a second.
fn place_islanders(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    island: Res<TheIsland>,
    latest: Res<Latest>,
    origin: Res<EstateOrigin>,
    mut existing: Query<(Entity, &Islander, &mut Transform)>,
) {
    let Some(ground) = island.0.terrain() else {
        return;
    };
    let placed = scene::place_people(ground, &latest.0.world, origin.0);

    let mut seen: Vec<&str> = Vec::with_capacity(placed.len());
    for person in &placed {
        seen.push(&person.agent_id);
        let found = existing
            .iter_mut()
            .find(|(_, islander, _)| islander.0 == person.agent_id);
        let at = Vec3::new(person.regional.x, person.regional.y, person.regional.z);
        match found {
            Some((_, _, mut transform)) => transform.translation = at,
            None => {
                // A marker rather than a model, at this scale: one render
                // unit is ten kilometres, so a person at true size is a
                // fifth of a micrometre and would be invisible whatever
                // was drawn. The estate view draws them properly; this is
                // "somebody is here".
                let mesh = meshes.add(Sphere::new(0.6).mesh().build());
                let colour = if person.asleep {
                    Color::srgb(0.55, 0.45, 0.85)
                } else {
                    Color::srgb(1.0, 0.83, 0.3)
                };
                commands.spawn((
                    Islander(person.agent_id.clone()),
                    Mesh3d(mesh),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: colour,
                        emissive: LinearRgba::rgb(0.3, 0.25, 0.08),
                        ..default()
                    })),
                    Transform::from_translation(at),
                ));
            }
        }
    }

    // Anybody the island has stopped reporting -- removed, or dead and
    // cleared -- goes with them, rather than being left standing where
    // they last were.
    for (entity, islander, _) in existing.iter() {
        if !seen.contains(&islander.0.as_str()) {
            commands.entity(entity).despawn();
        }
    }
}

/// Load the founders' portraits and hand them to egui, which draws them in
/// the person inspector. Nobody else has one (`property::portrait`).
fn hang_the_portraits(
    assets: Res<AssetServer>,
    mut textures: ResMut<bevy_egui::EguiUserTextures>,
    mut panels: ResMut<Panels>,
) {
    for founder in ["Gem-D", "Gem-K"] {
        if let Some(path) = property::portrait(founder) {
            let id = textures.add_image(bevy_egui::EguiTextureHandle::Strong(assets.load(path)));
            panels.portraits.push((founder, id));
        }
    }
}

/// The panels: what the island is doing, and what can be done to it.
fn panels(
    mut contexts: EguiContexts,
    island: Res<TheIsland>,
    latest: Res<Latest>,
    mut panels: ResMut<Panels>,
    mut view: ResMut<View>,
    mut showing: ResMut<Showing>,
    origin: Res<EstateOrigin>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    // egui 0.36 folded `SidePanel` into one `Panel` that takes a `Ui`
    // rather than a `Context`, so the root `Ui` is built here. This is
    // exactly what `bevy_egui`'s own examples do.
    let ctx = ctx.clone();
    let mut viewport = Ui::new(
        ctx.clone(),
        "island-ui".into(),
        UiBuilder::new()
            .layer_id(LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let snapshot = &latest.0;
    let writes = island.0.capabilities().writes.clone();
    let may_write = writes != "disabled";

    egui::Panel::left("island")
        .default_size(320.0)
        .show(&mut viewport, |ui| {
            ui.heading("The island");
            ui.label(island.0.address().to_string());
            if island.0.is_local() {
                ui.label("Running in this process, on loopback.");
            }
            ui.separator();

            if let Some(trouble) = &snapshot.trouble {
                // Said rather than swallowed. An application that quietly
                // showed an island five minutes out of date would be worse
                // than one that said it had lost the connection.
                ui.colored_label(egui::Color32::from_rgb(220, 120, 120), trouble);
                ui.separator();
            }
            if !snapshot.ever_read {
                ui.label("Reading the island…");
                return;
            }

            let clock = &snapshot.world.clock;
            ui.label(format!("Tick {}", clock.tick));
            ui.label(inspectors::local_date_line(clock));
            ui.label(inspectors::earth_elapsed_line(clock.sim_time_s));
            match clock.achieved_speed {
                Some(achieved) => ui.label(format!(
                    "{} asked for, {achieved:.1}x achieved",
                    clock.requested_speed
                )),
                None => ui.label(format!("{} asked for", clock.requested_speed)),
            };
            ui.label(format!(
                "Digest {} at tick {}{}",
                snapshot.world.digest.value,
                snapshot.world.digest.at_tick,
                if snapshot.world.digest.current {
                    ""
                } else {
                    " (behind)"
                }
            ));

            ui.separator();
            ui.horizontal(|ui| {
                ui.add_enabled_ui(may_write, |ui| {
                    if ui.button("Pause").clicked() {
                        panels.said = Some(ask(&island.0, mk_island_api::ControlRequest::Pause));
                    }
                    if ui.button("Resume").clicked() {
                        panels.said = Some(ask(&island.0, mk_island_api::ControlRequest::Resume));
                    }
                    if ui.button("Step an hour").clicked() {
                        panels.said = Some(ask(
                            &island.0,
                            mk_island_api::ControlRequest::Step { ticks: 60 },
                        ));
                    }
                    // The backend refuses this when it was started without
                    // a snapshot directory, and says so in the reply.
                    if ui.button("Save").clicked() {
                        panels.said = Some(ask(&island.0, mk_island_api::ControlRequest::Snapshot));
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(may_write, |ui| {
                    for speed in inspectors::SPEEDS {
                        if ui
                            .selectable_label(
                                inspectors::is_speed(&clock.requested_speed, speed),
                                inspectors::speed_label(speed),
                            )
                            .clicked()
                        {
                            panels.said = Some(ask(
                                &island.0,
                                mk_island_api::ControlRequest::SetSpeed {
                                    speed: speed.to_string(),
                                },
                            ));
                        }
                    }
                });
            });
            if !may_write {
                ui.label("This backend takes no changes from here.");
            } else if writes == "token" && !island.0.client().has_token() {
                // Greyed-out buttons would be wrong -- the backend might
                // accept them -- and silence would be worse.
                ui.label("This backend wants a token for changes; none was given.");
            }
            if let Some(said) = &panels.said {
                ui.label(said.clone());
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Looking at");
                if ui
                    .selectable_label(*showing == Showing::Island, "the island")
                    .clicked()
                {
                    *showing = Showing::Island;
                }
                let has_estate = island.0.estate().is_some();
                ui.add_enabled_ui(has_estate, |ui| {
                    if ui
                        .selectable_label(*showing == Showing::Estate, "the estate")
                        .clicked()
                    {
                        *showing = Showing::Estate;
                    }
                });
            });
            if let Some(layout) = island.0.estate() {
                if *showing == Showing::Estate {
                    ui.label(format!(
                        "{} buildings, {} rooms, {} things",
                        layout.buildings.len(),
                        layout.spaces.len(),
                        layout.items.len()
                    ));
                    let machines = layout.items.iter().filter(|i| i.kind == "Computer").count();
                    ui.label(format!(
                        "{machines} machines in the computer room, drawn from Maer-Ken's models"
                    ));
                }
            }

            ui.separator();
            ui.heading("Under the view");
            let cell = match *showing {
                // In the estate frame the camera's focus is in metres from
                // the patch corner, so the cell is the estate's own.
                Showing::Estate => Some(snapshot.world.estate.cell),
                Showing::Island => island
                    .0
                    .terrain()
                    .and_then(|ground| inspectors::cell_under(&view.0, ground)),
            };
            panels.under_view.follow(&island.0, cell);
            for line in panels.under_view.lines() {
                ui.label(line);
            }

            ui.separator();
            ui.heading("People");
            let current_detail = panels.person.answer().and_then(|res| res.ok());
            for person in &snapshot.world.people {
                let detail_for_row = (panels.selected.as_deref() == Some(&person.agent_id))
                    .then_some(current_detail.as_ref())
                    .flatten();
                let badge = civilisation_inspector::classify_provider_badge(person, detail_for_row);
                let label = format!(
                    "[{}] {}{}{}",
                    badge.label,
                    person.agent_id,
                    if person.alive { "" } else { " (dead)" },
                    if person.asleep { " — asleep" } else { "" }
                );
                if ui
                    .selectable_label(panels.selected.as_deref() == Some(&person.agent_id), label)
                    .clicked()
                {
                    panels.selected = Some(person.agent_id.clone());
                    if let Some(ground) = island.0.terrain() {
                        if let Some(at) = scene::place_people(ground, &snapshot.world, origin.0)
                            .into_iter()
                            .find(|p| p.agent_id == person.agent_id)
                        {
                            view.0.look_at(at.regional, 2.0);
                        }
                    }
                }
            }
            ui.add_enabled_ui(may_write, |ui| {
                if ui.button("Create somebody…").clicked() {
                    panels.foundry.open = true;
                }
            });

            ui.separator();
            ui.checkbox(&mut panels.show_industry_town, "Industry & town");
            if panels.show_industry_town {
                for cat in civilisation_inspector::summarize_industry_and_town(
                    &snapshot.world,
                    &snapshot.economy,
                    &snapshot.properties,
                ) {
                    egui::CollapsingHeader::new(format!("{} ({})", cat.title, cat.status))
                        .id_salt(("industry_cat", cat.title))
                        .default_open(false)
                        .show(ui, |ui| {
                            for line in cat.lines {
                                ui.small(line);
                            }
                        });
                }
            }
        });

    let cell_under_view = match *showing {
        Showing::Estate => Some(snapshot.world.estate.cell),
        Showing::Island => island
            .0
            .terrain()
            .and_then(|ground| inspectors::cell_under(&view.0, ground)),
    };
    foundry_window(&ctx, &island.0, snapshot, &mut panels, cell_under_view);

    egui::Panel::right("detail")
        .default_size(340.0)
        .show(&mut viewport, |ui| {
            let selected = panels.selected.clone();
            match selected.as_ref().and_then(|id| {
                snapshot
                    .world
                    .people
                    .iter()
                    .find(|person| &person.agent_id == id)
            }) {
                None => {
                    panels.person.follow(&island.0, None);
                    ui.heading("Nobody chosen");
                    ui.label("Pick somebody on the left to read them.");
                }
                Some(person) => {
                    ui.heading(&person.agent_id);
                    if let Some((_, id)) = panels
                        .portraits
                        .iter()
                        .find(|(who, _)| *who == person.agent_id)
                    {
                        // 480 × 322 on disk; drawn at the panel's width.
                        let width = ui.available_width().min(240.0);
                        ui.add(egui::Image::new((
                            *id,
                            egui::vec2(width, width * 322.0 / 480.0),
                        )));
                    }
                    let selected_detail = panels.person.answer().and_then(|res| res.ok());
                    let badge = civilisation_inspector::classify_provider_badge(
                        person,
                        selected_detail.as_ref(),
                    );
                    ui.label(format!("[{}] {}", badge.label, badge.detail));
                    ui.label(format!("{:.1} years old", person.age_years));
                    ui.label(if person.asleep { "Asleep" } else { "Awake" });
                    if let Some(space) = &person.space {
                        ui.label(format!("In the {space}"));
                    }
                    if let Some((x, y)) = person.position_m {
                        ui.label(format!("At {x:.1}, {y:.1} m"));
                    }
                    if let Some((row, col)) = person.cell {
                        ui.label(format!("Cell {row}, {col}"));
                    }
                    if let Some(carbon) = person.body_carbon_kg {
                        ui.label(format!("{carbon:.2} kg of body carbon"));
                    }
                    let model = property::human(&person.agent_id, true);
                    if !model.is_really_this {
                        ui.label(
                        "Drawn with a founder's model: nobody created later has one of their own.",
                    );
                    }
                    panels.person.follow(&island.0, Some(&person.agent_id));
                    match panels.person.answer() {
                        None => {
                            ui.label("Reading them…");
                        }
                        Some(Err(e)) => {
                            ui.colored_label(egui::Color32::from_rgb(220, 120, 120), e);
                        }
                        Some(Ok(read)) => {
                            if let Some(said) = island_ui::human_inspector::freshness(&read) {
                                ui.small(said);
                            }
                            // Most of the panel, leaving the two checkboxes
                            // below it in view, and on the estate what a
                            // click picked as well.
                            let below = if *showing == Showing::Estate {
                                220.0
                            } else {
                                90.0
                            };
                            let room = (ui.available_height() - below).max(160.0);
                            egui::ScrollArea::vertical()
                                .id_salt("person")
                                .max_height(room)
                                .show(ui, |ui| {
                                    for section in &read.sections {
                                        egui::CollapsingHeader::new(&section.title)
                                            .id_salt(&section.id)
                                            .default_open(matches!(
                                                section.id.as_str(),
                                                "needs" | "feeling" | "choosing"
                                            ))
                                            .show(ui, |ui| {
                                                if !section.blurb.is_empty() {
                                                    ui.small(&section.blurb);
                                                }
                                                for reading in &section.readings {
                                                    let line = reading_line(ui, reading);
                                                    if let Some(detail) = &reading.detail {
                                                        line.on_hover_text(detail);
                                                    }
                                                }
                                            });
                                    }
                                });
                        }
                    }
                }
            }

            if *showing == Showing::Estate {
                ui.separator();
                ui.heading("On the estate");
                match panels
                    .picked
                    .zip(island.0.estate())
                    .and_then(|(picked, layout)| match picked {
                        estate::Picked::Tree(id) => (*snapshot.trees).as_ref().and_then(|trees| {
                            stems::describe(trees, id, (layout.patch.x0, layout.patch.y0))
                        }),
                        _ => estate::describe(layout, picked),
                    }) {
                    None => {
                        ui.label("Click a building, a room, a thing or a tree to read it.");
                    }
                    Some(lines) => {
                        for line in lines {
                            ui.label(line);
                        }
                        ui.horizontal(|ui| {
                            // Up close: for a room or a building, the
                            // interior view, its contents seen through the
                            // translucent walls.
                            if ui.button("Look at it").clicked() {
                                let trunks = (*snapshot.trees)
                                    .as_ref()
                                    .zip(island.0.estate())
                                    .map_or_else(Vec::new, |(trees, layout)| {
                                        stems::stems(trees, (layout.patch.x0, layout.patch.y0))
                                    });
                                if let Some((focus, distance)) = panels
                                    .picked
                                    .zip(island.0.estate())
                                    .and_then(|(picked, layout)| {
                                        estate::framing_of(layout, &trunks, picked)
                                    })
                                {
                                    view.0.look_at(focus, distance);
                                }
                            }
                            // The interior camera: stand in the room and
                            // look level across it; dragging turns the
                            // view about the room's middle.
                            if let Some(estate::Picked::Room(room)) = panels.picked {
                                if ui.button("Step inside").clicked() {
                                    if let Some((focus, distance)) = island
                                        .0
                                        .estate()
                                        .and_then(|layout| estate::inside(layout, room))
                                    {
                                        view.0.look_at(focus, distance);
                                        view.0.pitch = 0.0;
                                    }
                                }
                            }
                            if ui.button("Clear").clicked() {
                                panels.picked = None;
                            }
                        });
                    }
                }
            }

            ui.separator();
            ui.checkbox(&mut panels.show_estate, "The estate's things");
            if panels.show_estate {
                for property in snapshot.properties.iter().filter(|p| p.on_this_island) {
                    ui.label(format!(
                        "{} — {} buildings",
                        property.name,
                        property.buildings.len()
                    ));
                    for building in &property.buildings {
                        ui.label(format!(
                            "  {} ({}){}",
                            building.name,
                            building.kind,
                            if property::building(&building.kind).is_some() {
                                ""
                            } else {
                                " — drawn at its real size, no model"
                            }
                        ));
                    }
                    for item in property.items.iter().filter(|i| i.kind == "Computer") {
                        ui.label(format!(
                            "  {} — {}",
                            item.name,
                            property::item(&item.kind, &item.name)
                                .map_or("drawn at its real size, no model", |m| m.path)
                        ));
                    }
                }
            }

            ui.separator();
            ui.checkbox(&mut panels.show_conversations, "What they are saying");
            if panels.show_conversations {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for talk in snapshot.conversations.iter().take(12) {
                        // A conversation is the whole exchange between a
                        // pair, so it spans ticks and the island sends the
                        // last few lines of it. Say both, or twelve lines of
                        // a thousand read as the whole conversation.
                        let when = if talk.last_tick > talk.tick {
                            format!("ticks {}-{}", talk.tick, talk.last_tick)
                        } else {
                            format!("tick {}", talk.tick)
                        };
                        ui.label(format!("{when} — {}", talk.relationship));
                        if talk.lines_said > talk.lines.len() {
                            ui.label(format!(
                                "  the last {} of {} lines",
                                talk.lines.len(),
                                talk.lines_said
                            ));
                        }
                        for line in &talk.lines {
                            ui.label(format!("  {}: {}", line.speaker_name, line.text));
                        }
                    }
                });
            }

            ui.separator();
            ui.checkbox(&mut panels.show_lineage, "Family & lineage tree");
            if panels.show_lineage {
                let selected_id_owned = panels.selected.clone();
                let selected_detail_owned = selected_id_owned
                    .as_deref()
                    .zip(panels.person.answer().and_then(|res| res.ok()));
                let selected_ref = selected_detail_owned
                    .as_ref()
                    .map(|(id, detail)| (*id, detail));
                let tree = civilisation_inspector::build_lineage_tree(
                    &snapshot.world.people,
                    selected_ref,
                    &snapshot.conversations,
                );
                egui::ScrollArea::vertical()
                    .id_salt("lineage_tree")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for node in tree {
                            let header = format!(
                                "[{}] {} ({:.1} y{})",
                                node.badge.label(),
                                node.agent_id,
                                node.age_years,
                                if node.alive { "" } else { ", dead" }
                            );
                            if ui
                                .selectable_label(
                                    panels.selected.as_deref() == Some(&node.agent_id),
                                    header,
                                )
                                .clicked()
                            {
                                panels.selected = Some(node.agent_id.clone());
                            }
                            if !node.parents.is_empty() {
                                ui.small(format!("  Parents: {}", node.parents.join(", ")));
                            }
                            if !node.children.is_empty() {
                                ui.small(format!("  Children: {}", node.children.join(", ")));
                            }
                            if !node.siblings.is_empty() {
                                ui.small(format!("  Siblings: {}", node.siblings.join(", ")));
                            }
                            for note in &node.relationship_notes {
                                ui.small(format!("  {note}"));
                            }
                        }
                    });
            }
        });
}

/// One reading in the person inspector: a meter where it is a proportion,
/// the value beside its label where it is short, and the value under its
/// label, wrapped, where it is a sentence -- a thought on one line would
/// push the panel off the screen.
fn reading_line(ui: &mut Ui, reading: &island_ui::human_inspector::Reading) -> egui::Response {
    const ONE_LINE: usize = 28;
    match reading.meter {
        Some(meter) => {
            ui.horizontal(|ui| {
                ui.label(&reading.label);
                ui.add(
                    egui::ProgressBar::new(meter as f32)
                        .text(&reading.value)
                        .desired_width(140.0),
                );
            })
            .response
        }
        None if reading.value.chars().count() <= ONE_LINE => {
            ui.horizontal(|ui| {
                ui.label(&reading.label);
                ui.strong(&reading.value);
            })
            .response
        }
        None => {
            ui.vertical(|ui| {
                ui.label(&reading.label);
                ui.add(egui::Label::new(egui::RichText::new(&reading.value).strong()).wrap());
            })
            .response
        }
    }
}

/// Send a control command and give back a sentence about what happened.
///
/// Synchronous, unlike the reads: a button press is a thing somebody is
/// waiting on, it is one small request, and queueing it through the poller
/// would mean a press with no answer until the next tick.
fn ask(island: &Island, request: mk_island_api::ControlRequest) -> String {
    match island.client().control(&request) {
        Ok(accepted) => format!("Asked; command {}.", accepted.command),
        Err(err) => err.to_string(),
    }
}

#[cfg(test)]
mod adapter_tests {
    use super::{drawing_on_the_cpu, wants_the_best_gpu};

    /// The point of asking out loud is that the ask is this crate's, not
    /// a dependency's default. A test is the only thing that keeps it
    /// that way: without one, a later edit could drop the setting and
    /// nothing would fail until somebody wondered why their laptop was
    /// slow.
    #[test]
    fn this_application_asks_for_the_best_adapter_the_machine_has() {
        assert_eq!(
            wants_the_best_gpu().power_preference,
            bevy::render::settings::PowerPreference::HighPerformance,
            "the renderer must ask for the high-performance adapter"
        );
    }

    #[test]
    fn a_software_rasteriser_is_recognised_however_it_describes_itself() {
        // The honest case: lavapipe says `Cpu`, which is what this
        // container reports and what every frame rate in
        // `RENDER_STACK.md` was measured on.
        assert!(drawing_on_the_cpu(
            "Cpu",
            "llvmpipe (LLVM 20.1.2, 256 bits)"
        ));
        // The case the device kind alone would miss: a software stack
        // calling itself a virtual GPU, which SwiftShader does.
        assert!(drawing_on_the_cpu("VirtualGpu", "SwiftShader Device"));
        assert!(drawing_on_the_cpu("Other", "lavapipe"));
    }

    #[test]
    fn a_real_gpu_is_not_warned_about() {
        assert!(!drawing_on_the_cpu(
            "DiscreteGpu",
            "NVIDIA GeForce RTX 4080"
        ));
        assert!(!drawing_on_the_cpu("IntegratedGpu", "AMD Radeon Graphics"));
        assert!(!drawing_on_the_cpu("DiscreteGpu", "Apple M3 Max"));
    }

    #[test]
    fn a_renamed_variant_does_not_silently_pass_as_a_gpu() {
        // If `wgpu` renamed `Cpu`, the kind check stops matching and the
        // name check is what keeps the warning firing. That is the whole
        // reason there are two of them rather than one.
        assert!(drawing_on_the_cpu("SomeNewVariant", "llvmpipe (LLVM 20)"));
    }
}

#[cfg(test)]
mod argument_tests {
    use super::{flag, FLAGS};

    #[test]
    fn every_flag_the_usage_text_offers_is_one_this_build_reads() {
        // The two lists drifting apart is how `--detail` came to be
        // accepted-and-ignored in the first place. This pins them
        // together: anything `--help` offers must be in `FLAGS`, or
        // `refuse_unknown_arguments` will reject a flag the help text
        // just told somebody to use.
        for line in super::USAGE.lines() {
            let trimmed = line.trim_start();
            let Some(rest) = trimmed.strip_prefix("--") else {
                continue;
            };
            let name = format!("--{}", rest.split_whitespace().next().unwrap_or(""));
            assert!(
                FLAGS.contains(&name.as_str()),
                "`--help` offers {name}, which this build does not read"
            );
        }
    }

    #[test]
    fn a_flag_still_finds_its_value() {
        let args: Vec<String> = ["--detail", "4", "--speed", "60"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(flag(&args, "--detail"), Some("4".to_string()));
        assert_eq!(flag(&args, "--speed"), Some("60".to_string()));
        assert_eq!(flag(&args, "--view"), None);
    }
}
