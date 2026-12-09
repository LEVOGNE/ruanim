//! Animation, smooth-scroll and gesture core in pure, safe Rust.
//!
//! The core knows no platform. The host sends [`Command`]s and timestamps into a
//! [`World`] through [`World::dispatch`] and reads numbers back from
//! [`World::values`], [`World::changed`] and the engines, and events from [`World::drain`].
//!
//! ```
//! use ruanim::prelude::{Command, ScrollCommand, World};
//! use ruanim::scroll::{Dimensions, Options, Request, Scope, Target};
//!
//! let page = Dimensions::new(800.0, 600.0, 800.0, 3000.0);
//! let mut world = World::new(Options::default(), page, 0.0)?;
//! let goal = Target::Value(1000.0);
//! world.dispatch(ScrollCommand::ScrollTo(Scope::Root, goal, Request::default()));
//! let mut time = 0.0;
//! while world.needs_frame() && time < 5000.0 {
//!     world.dispatch(Command::Frame(time));
//!     time += 1000.0 / 60.0;
//! }
//! assert_eq!(world.root().scroll(), 1000.0);
//! # Ok::<(), ruanim::base::Invalid>(())
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod base;
pub mod drag;
pub mod form;
pub mod scroll;
pub mod tween;

/// The small set of names most hosts need: the world, its commands and events,
/// the remote text interface, replies, handles, easings and the per-area commands.
/// Everything else lives in its area module.
pub mod prelude {
    pub use crate::base::{Easing, Handle, LaneCommand, Reply, TempoCommand};
    pub use crate::drag::{DragCommand, RecognizerCommand};
    pub use crate::form::FormCommand;
    pub use crate::scroll::{ScrollCommand, WatchCommand};
    pub use crate::tween::{ClipCommand, FollowCommand, GroupCommand};
    pub use crate::{Command, Event, Remote, World};
}

use base::*;
use drag::*;
use form::*;
use scroll::*;
use tween::*;

use drag::{Drags, Recognizers};
use form::Forms;
use scroll::{Scrollers, WatchOrder, Watches};
use tween::Clips;

/// Every operation the host can trigger. Each one has a name `area.verb` ([`Command::name`])
/// and runs through [`World::dispatch`]. Commands with non-finite numbers are rejected there.
#[derive(Clone, Copy, Debug)]
pub enum Command<'a> {
    /// Advances the world to the host time in milliseconds (`requestAnimationFrame`).
    Frame(f64),
    /// Input, targets, sizes and snap for the root and nested scroll areas.
    Scroll(ScrollCommand<'a>),
    /// Creates, writes and removes lanes, the output channels read by the host.
    Lane(LaneCommand<'a>),
    /// Time-driven clips and timelines.
    Clip(ClipCommand<'a>),
    /// Followers that chase a lane with a spring or damping.
    Follow(FollowCommand<'a>),
    /// Pauses, resumes, reverts or removes everything tagged with a group.
    Group(GroupCommand),
    /// Scroll-linked watches that scrub clips or write lanes.
    Watch(WatchCommand<'a>),
    /// Draggable elements with throw, snap and edge scrolling.
    Drag(DragCommand<'a>),
    /// Gesture recognizers for tap, double tap, long press, swipe, pinch and turn.
    Recognizer(RecognizerCommand),
    /// Paths, morphs, strokes, flips and text forms.
    Form(FormCommand<'a>),
    /// Records the last `n` commands with reply and clock in a ring, `0` stops.
    /// Rejected above [`Trace::LIMIT`].
    Trace(usize),
    /// When `true`, learns the display period and smooths jittery frame times.
    Pace(bool),
    /// Pause, speed, hidden page and frame rate of time-driven motion.
    Tempo(TempoCommand),
}

impl Command<'_> {
    /// The stable name `area.verb`, for example `world.frame`.
    pub fn name(&self) -> &'static str {
        match self {
            Command::Frame(_) => "world.frame",
            Command::Scroll(command) => command.name(),
            Command::Lane(command) => command.name(),
            Command::Clip(command) => command.name(),
            Command::Follow(command) => command.name(),
            Command::Group(command) => command.name(),
            Command::Watch(command) => command.name(),
            Command::Drag(command) => command.name(),
            Command::Recognizer(command) => command.name(),
            Command::Form(command) => command.name(),
            Command::Trace(_) => "trace.set",
            Command::Pace(_) => "world.pace",
            Command::Tempo(command) => command.name(),
        }
    }

    fn finite(&self) -> bool {
        match self {
            Command::Frame(time) => time.is_finite(),
            Command::Lane(command) => command.finite(),
            Command::Clip(command) => command.finite(),
            Command::Follow(command) => command.finite(),
            Command::Watch(command) => command.finite(),
            Command::Drag(command) => command.finite(),
            Command::Recognizer(command) => command.finite(),
            Command::Form(command) => command.finite(),
            Command::Tempo(command) => command.finite(),
            Command::Scroll(command) => command.finite(),
            Command::Group(_) | Command::Trace(_) | Command::Pace(_) => true,
        }
    }
}

impl<'a> From<ScrollCommand<'a>> for Command<'a> {
    fn from(command: ScrollCommand<'a>) -> Self {
        Command::Scroll(command)
    }
}

impl<'a> From<LaneCommand<'a>> for Command<'a> {
    fn from(command: LaneCommand<'a>) -> Self {
        Command::Lane(command)
    }
}

impl<'a> From<FollowCommand<'a>> for Command<'a> {
    fn from(command: FollowCommand<'a>) -> Self {
        Command::Follow(command)
    }
}

impl<'a> From<WatchCommand<'a>> for Command<'a> {
    fn from(command: WatchCommand<'a>) -> Self {
        Command::Watch(command)
    }
}

impl<'a> From<DragCommand<'a>> for Command<'a> {
    fn from(command: DragCommand<'a>) -> Self {
        Command::Drag(command)
    }
}

impl From<RecognizerCommand> for Command<'_> {
    fn from(command: RecognizerCommand) -> Self {
        Command::Recognizer(command)
    }
}

impl<'a> From<FormCommand<'a>> for Command<'a> {
    fn from(command: FormCommand<'a>) -> Self {
        Command::Form(command)
    }
}

impl From<TempoCommand> for Command<'_> {
    fn from(command: TempoCommand) -> Self {
        Command::Tempo(command)
    }
}

impl From<GroupCommand> for Command<'_> {
    fn from(command: GroupCommand) -> Self {
        Command::Group(command)
    }
}

impl<'a> From<ClipCommand<'a>> for Command<'a> {
    fn from(command: ClipCommand<'a>) -> Self {
        Command::Clip(command)
    }
}

/// Everything the world reports back, read with [`World::drain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Scroll movement, start, completion, interruption and snap.
    Scroll(ScrollEvent),
    /// Clip began, looped, marker, paused, completed and cancelled.
    Clip(ClipEvent),
    /// Watch enter, leave, progress and done.
    Watch(WatchEvent),
    /// Drag grabbed, moved, snapped, released and settled.
    Drag(DragEvent),
    /// Recognized tap, double tap, long press, swipe, pinch and turn.
    Recognizer(RecognizerEvent),
    /// Number of oldest events dropped because the host did not drain in time.
    Lost(u64),
}

impl Event {
    /// The scroll event, if this is one.
    pub fn scroll(self) -> Option<ScrollEvent> {
        match self {
            Event::Scroll(event) => Some(event),
            Event::Clip(_)
            | Event::Watch(_)
            | Event::Drag(_)
            | Event::Recognizer(_)
            | Event::Lost(_) => None,
        }
    }

    /// The clip event, if this is one.
    pub fn clip(self) -> Option<ClipEvent> {
        match self {
            Event::Clip(event) => Some(event),
            Event::Scroll(_)
            | Event::Watch(_)
            | Event::Drag(_)
            | Event::Recognizer(_)
            | Event::Lost(_) => None,
        }
    }

    /// The watch event, if this is one.
    pub fn watch(self) -> Option<WatchEvent> {
        match self {
            Event::Watch(event) => Some(event),
            Event::Scroll(_)
            | Event::Clip(_)
            | Event::Drag(_)
            | Event::Recognizer(_)
            | Event::Lost(_) => None,
        }
    }

    /// The drag event, if this is one.
    pub fn drag(self) -> Option<DragEvent> {
        match self {
            Event::Drag(event) => Some(event),
            Event::Scroll(_)
            | Event::Clip(_)
            | Event::Watch(_)
            | Event::Recognizer(_)
            | Event::Lost(_) => None,
        }
    }

    /// The gesture, if this is one.
    pub fn recognizer(self) -> Option<RecognizerEvent> {
        match self {
            Event::Recognizer(event) => Some(event),
            Event::Scroll(_)
            | Event::Clip(_)
            | Event::Watch(_)
            | Event::Drag(_)
            | Event::Lost(_) => None,
        }
    }

    /// The number of dropped events, if this reports a loss.
    pub fn lost(self) -> Option<u64> {
        match self {
            Event::Lost(count) => Some(count),
            Event::Scroll(_)
            | Event::Clip(_)
            | Event::Watch(_)
            | Event::Drag(_)
            | Event::Recognizer(_) => None,
        }
    }
}

/// The switchboard. Owns every area, routes each [`Command`] to it and collects the answers.
#[derive(Debug)]
pub struct World {
    scroll: Scrollers,
    lanes: Lanes,
    clips: Clips,
    watches: Watches,
    drags: Drags,
    recognizers: Recognizers,
    forms: Forms,
    trace: Trace,
    clock: Ticks,
    pace: Option<Pace>,
    tempo: Tempo,
    spill: Spill,
}

impl World {
    /// Most nested scroll areas alive at once; when full, the least recently used area at rest makes room, and a new area is rejected only while all are moving.
    pub const NESTED_LIMIT: usize = Scrollers::NESTED_LIMIT;

    /// Creates a world for a root scroll area with the given options, sizes and current scroll
    /// position. Fails with [`Invalid`] on non-finite numbers.
    pub fn new(options: Options, dimensions: Dimensions, actual: f64) -> Result<Self, Invalid> {
        Ok(Self {
            scroll: Scrollers::new(options, dimensions, actual)?,
            lanes: Lanes::new(),
            clips: Clips::new(),
            watches: Watches::new(),
            drags: Drags::new(),
            recognizers: Recognizers::new(),
            forms: Forms::new(),
            trace: Trace::default(),
            clock: Ticks::ZERO,
            pace: None,
            tempo: Tempo::new(),
            spill: Spill::default(),
        })
    }

    /// Runs one command and answers with a [`Reply`]. Commands with non-finite numbers are
    /// rejected without effect.
    pub fn dispatch<'a>(&mut self, command: impl Into<Command<'a>>) -> Reply {
        let command = command.into();
        let reply = if command.finite() {
            self.run(command)
        } else {
            Reply::REJECTED
        };
        self.contain();
        if self.trace.active() {
            self.trace.record(TraceEntry {
                name: command.name(),
                reply,
                time: self.clock,
            });
        }
        reply
    }

    fn run(&mut self, command: Command<'_>) -> Reply {
        match command {
            Command::Frame(time) => {
                let time = self.pace.as_mut().map_or(time, |pace| pace.steady(time));
                if let Some(clock) = self.tempo.advance(time) {
                    self.clock = clock;
                }
                self.lanes.begin_frame();
                let push = self.drags.frame(time);
                self.drags.carry(self.scroll.push(push));
                self.recognizers.frame(time);
                let reply = self.scroll.frame(time);
                self.watches.frame(time, &self.scroll);
                for order in self.watches.orders() {
                    match order {
                        WatchOrder::Scrub(clip, progress) => {
                            self.clips.scrub(clip, progress, &mut self.lanes)
                        }
                        WatchOrder::Cue(clip, cue) => self.clips.cue(clip, cue, &mut self.lanes),
                        WatchOrder::Put(lane, channel, value) => {
                            self.lanes.put(lane, usize::from(channel), value)
                        }
                    }
                }
                self.clips.frame(self.clock, &mut self.lanes);
                self.forms.frame(&mut self.lanes);
                self.lanes.end_frame();
                reply
            }
            Command::Scroll(command) => self.scroll.dispatch(command),
            Command::Lane(command) => self.lanes.dispatch(command),
            Command::Clip(command) => self.clips.dispatch(command, &mut self.lanes),
            Command::Follow(command) => self.clips.follow(command, &mut self.lanes),
            Command::Group(command) => {
                let reply = self.clips.group(command, &mut self.lanes);
                if reply.is_none() {
                    match command {
                        GroupCommand::Pause(group) => {
                            self.watches.pause(group, true);
                            self.drags.pause(group, true);
                            self.recognizers.pause(group, true);
                        }
                        GroupCommand::Resume(group) => {
                            self.watches.pause(group, false);
                            self.drags.pause(group, false);
                            self.recognizers.pause(group, false);
                        }
                        GroupCommand::Revert(group) => {
                            self.watches.discard(group);
                            self.drags.discard(group, true);
                            self.recognizers.discard(group);
                        }
                        GroupCommand::Remove(group) => {
                            self.watches.discard(group);
                            self.drags.discard(group, false);
                            self.recognizers.discard(group);
                        }
                    }
                }
                reply
            }
            Command::Watch(command) => self.watches.dispatch(command),
            Command::Drag(command) => self.drags.dispatch(command),
            Command::Recognizer(command) => self.recognizers.dispatch(command),
            Command::Form(command) => self.forms.dispatch(command, &mut self.lanes),
            Command::Trace(capacity) => self.trace.set(capacity),
            Command::Pace(on) => {
                self.pace = on.then(Pace::new);
                Reply::NONE
            }
            Command::Tempo(command) => self.tempo.dispatch(command),
        }
    }

    /// Takes every event reported since the last drain. Undrained events are bounded; the loss is
    /// reported once as [`Event::Lost`].
    pub fn drain(&mut self) -> impl Iterator<Item = Event> + '_ {
        self.drags
            .drain()
            .map(Event::Drag)
            .chain(self.recognizers.drain().map(Event::Recognizer))
            .chain(self.scroll.drain().map(Event::Scroll))
            .chain(self.watches.drain().map(Event::Watch))
            .chain(self.clips.drain().map(Event::Clip))
            .chain(self.spill.take().map(Event::Lost))
    }

    fn contain(&mut self) {
        self.drags.spill(&mut self.spill);
        self.recognizers.spill(&mut self.spill);
        self.scroll.spill(&mut self.spill);
        self.watches.spill(&mut self.spill);
        self.clips.spill(&mut self.spill);
    }

    /// The root scroll engine.
    pub fn root(&self) -> &Engine {
        self.scroll.root()
    }

    /// A nested scroll engine by id.
    pub fn nested(&self, id: u64) -> Option<&Engine> {
        self.scroll.nested(id)
    }

    /// Ids of all nested scroll areas.
    pub fn nested_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.scroll.nested_ids()
    }

    /// The snap setup of the root, if any.
    pub fn snap(&self) -> Option<&Snap> {
        self.scroll.snap()
    }

    /// The anchor the last click scrolled to, empty if none.
    pub fn anchor(&self) -> &str {
        self.scroll.anchor()
    }

    /// Width and height of the window, the root size until the host names one.
    pub fn viewport(&self) -> (f64, f64) {
        self.scroll.viewport()
    }

    /// All lanes.
    pub fn lanes(&self) -> &Lanes {
        &self.lanes
    }

    /// The tempo of time-driven motion.
    pub fn tempo(&self) -> &Tempo {
        &self.tempo
    }

    /// The values of all lanes, indexed by [`Handle::index`] and channel.
    pub fn values(&self) -> &[f64] {
        self.lanes.values()
    }

    /// Lane indices whose visible value changed in the last frame.
    pub fn changed(&self) -> &[u32] {
        self.lanes.changed()
    }

    /// A clip by handle.
    pub fn clip(&self, handle: Handle) -> Option<&Clip> {
        self.clips.get(handle)
    }

    /// A watch by handle.
    pub fn watch(&self, handle: Handle) -> Option<&Watch> {
        self.watches.get(handle)
    }

    /// A drag by handle.
    pub fn drag(&self, handle: Handle) -> Option<&Drag> {
        self.drags.get(handle)
    }

    /// A gesture recognizer by handle.
    pub fn recognizer(&self, handle: Handle) -> Option<&Recognizer> {
        self.recognizers.get(handle)
    }

    /// A follower by handle.
    pub fn follower(&self, handle: Handle) -> Option<&Follower> {
        self.clips.follower(handle)
    }

    /// Slots currently reserved by clips, watches, drags, recognizers and forms.
    pub fn capacity(&self) -> usize {
        self.clips.capacity()
            + self.watches.capacity()
            + self.drags.capacity()
            + self.recognizers.capacity()
            + self.forms.capacity()
    }

    /// A parsed path by handle.
    pub fn path(&self, handle: Handle) -> Option<&Path> {
        self.forms.path(handle)
    }

    /// A form by handle.
    pub fn form(&self, handle: Handle) -> Option<&Form> {
        self.forms.get(handle)
    }

    /// The current points of a form as `x, y` pairs, empty if unknown.
    pub fn points(&self, handle: Handle) -> &[f64] {
        self.forms.get(handle).map_or(&[], Form::points)
    }

    /// The current text of a form, empty if unknown.
    pub fn text(&self, handle: Handle) -> &str {
        self.forms.get(handle).map_or("", Form::text)
    }

    /// The recorded commands, see [`Command::Trace`].
    pub fn trace(&self) -> &Trace {
        &self.trace
    }

    /// The world clock, counted from the first frame.
    pub fn clock(&self) -> Ticks {
        self.clock
    }

    /// Whether anything still moves. When `false` the host may stop requesting frames.
    pub fn needs_frame(&self) -> bool {
        self.drags.needs_frame()
            || self.recognizers.needs_frame()
            || self.scroll.needs_frame()
            || self.watches.needs_frame(&self.scroll)
            || (self.clips.running() && self.tempo.flowing())
            || self.forms.stale(&self.lanes)
    }
}

/// Text commands: one JSON object per line in, one JSON object per line out.
///
/// A line names its command in `"command"` with the same `area.verb` as [`Command::name`],
/// for example `{"command":"scroll.to","value":1000}`. Handles travel as decimal strings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Remote;

impl Remote {
    /// Every `"command"` a line can carry.
    pub const NAMES: [&'static str; 101] = [
        "anchor.go",
        "clip.add",
        "clip.cancel",
        "clip.complete",
        "clip.create",
        "clip.label",
        "clip.marker",
        "clip.open",
        "clip.pause",
        "clip.play",
        "clip.rate",
        "clip.refresh",
        "clip.remove",
        "clip.restart",
        "clip.resume",
        "clip.reverse",
        "clip.revert",
        "clip.seal",
        "clip.seek",
        "clip.stretch",
        "drag.add",
        "drag.bounds",
        "drag.cancel",
        "drag.down",
        "drag.enable",
        "drag.in_view",
        "drag.move",
        "drag.remove",
        "drag.reset",
        "drag.set",
        "drag.stop",
        "drag.up",
        "follow.motion",
        "follow.remove",
        "follow.set",
        "form.flip",
        "form.lines",
        "form.morph",
        "form.remove",
        "form.scramble",
        "form.stroke",
        "form.trail",
        "gesture.add",
        "gesture.cancel",
        "gesture.down",
        "gesture.move",
        "gesture.remove",
        "gesture.up",
        "group.pause",
        "group.remove",
        "group.resume",
        "group.revert",
        "lane.add",
        "lane.precision",
        "lane.remove",
        "lane.remove_many",
        "lane.set",
        "link.click",
        "motion.reduce",
        "nested.detach",
        "overflow.set",
        "path.add",
        "path.remove",
        "pointer.down",
        "scroll.input",
        "scroll.lock",
        "scroll.measure",
        "scroll.native",
        "scroll.reset",
        "scroll.resize",
        "scroll.shown",
        "scroll.start",
        "scroll.stop",
        "scroll.to",
        "scroll.unlock",
        "scroll.viewport",
        "selection.set",
        "snap.add",
        "snap.element",
        "snap.go",
        "snap.init",
        "snap.next",
        "snap.previous",
        "snap.remove",
        "snap.start",
        "snap.stop",
        "snap.update",
        "state.define",
        "state.go",
        "trace.set",
        "watch.add",
        "watch.link",
        "watch.remove",
        "watch.update",
        "world.fps",
        "world.frame",
        "world.hidden",
        "world.pace",
        "world.pause",
        "world.resume",
        "world.speed",
    ];
    /// The command name is not one of [`Remote::NAMES`].
    pub const UNKNOWN_COMMAND: Invalid = Invalid("unknown command");
    /// A field is missing or has the wrong type.
    pub const BAD_FIELD: Invalid = Invalid("missing or invalid field");
    const EXACT: f64 = 9_007_199_254_740_992.0;

    /// Runs one line. Answers `{"ok":true}`, with `"handle"` when the reply names one and
    /// `"flags"` when it carries any, or `{"ok":false,"error":…,"field":…}`.
    pub fn run(world: &mut World, line: &str) -> String {
        let answer = Json::parse(line)
            .map_err(|invalid| (invalid, None))
            .and_then(|json| Self::send(world, &json));
        match answer {
            Ok(reply) => Self::reply(reply),
            Err((invalid, field)) => Self::failure(invalid, field),
        }
        .written()
    }

    /// A snapshot as one JSON line: clock, whether frames are still needed, root scroll, lane
    /// values, changed lanes and every event since the last read. Reading drains the events.
    pub fn read(world: &mut World) -> String {
        let root = world.root();
        let scroll = Json::Object(vec![
            ("value".into(), Json::Number(root.scroll())),
            ("target".into(), Json::Number(root.target())),
            ("limit".into(), Json::Number(root.limit())),
        ]);
        let mut fields = vec![
            ("clock_ms".into(), Json::Number(world.clock().ms())),
            ("needs_frame".into(), Json::Bool(world.needs_frame())),
            ("scroll".into(), scroll),
            (
                "values".into(),
                Json::List(world.values().iter().copied().map(Json::Number).collect()),
            ),
            (
                "changed".into(),
                Json::List(
                    world
                        .changed()
                        .iter()
                        .map(|&index| Json::Number(f64::from(index)))
                        .collect(),
                ),
            ),
        ];
        let events = world.drain().map(Self::event).collect();
        fields.push(("events".into(), Json::List(events)));
        Json::Object(fields).written()
    }

    fn event(event: Event) -> Json {
        let text = |value: &str| Json::Text(value.into());
        let handle = |handle: Handle| Json::Text(handle.raw().to_string());
        let pair = |pair: [f64; 2]| Json::List(vec![Json::Number(pair[0]), Json::Number(pair[1])]);
        let (area, signal, mut fields): (&str, &str, Vec<(&str, Json)>) = match event {
            Event::Scroll(ScrollEvent { source, signal }) => {
                let mut fields = vec![(
                    "source",
                    text(match source {
                        Source::Root => "root",
                        Source::Nested(_) => "nested",
                        Source::Snap => "snap",
                    }),
                )];
                if let Source::Nested(id) = source {
                    fields.push(("nested", Json::Text(id.to_string())));
                }
                let flight = |fields: &mut Vec<(&str, Json)>, id: Option<u32>, data: UserData| {
                    if let Some(id) = id {
                        fields.push(("id", Json::Number(f64::from(id))));
                    }
                    match data {
                        UserData::Empty => {}
                        UserData::Snap => fields.push(("data", text("snap"))),
                        UserData::Custom(custom) => {
                            fields.push(("data", Json::Text(custom.to_string())))
                        }
                    }
                };
                let name = match signal {
                    Signal::Scroll => "scroll",
                    Signal::SetScroll(value) => {
                        fields.push(("value", Json::Number(value)));
                        "set_scroll"
                    }
                    Signal::Virtual { dx, dy } => {
                        fields.push(("dx", Json::Number(dx)));
                        fields.push(("dy", Json::Number(dy)));
                        "virtual"
                    }
                    Signal::Start { id, data } => {
                        flight(&mut fields, id, data);
                        "start"
                    }
                    Signal::Complete { id, data } => {
                        flight(&mut fields, id, data);
                        "complete"
                    }
                    Signal::Interrupted { id, data } => {
                        flight(&mut fields, id, data);
                        "interrupted"
                    }
                    Signal::ScrollEnd => "scroll_end",
                    Signal::Flags(flags) => {
                        let names = [
                            (Flags::AUTO_TOGGLE, "auto_toggle"),
                            (Flags::STOPPED, "stopped"),
                            (Flags::LOCKED, "locked"),
                            (Flags::SCROLLING, "scrolling"),
                            (Flags::SMOOTH, "smooth"),
                        ]
                        .into_iter()
                        .filter(|(flag, _)| flags.contains(*flag))
                        .map(|(_, name)| text(name))
                        .collect();
                        fields.push(("flags", Json::List(names)));
                        "flags"
                    }
                    Signal::Overflow(value) => {
                        fields.push(("value", Json::Bool(value)));
                        "overflow"
                    }
                    Signal::SnapStart { index, value } => {
                        fields.push(("index", Json::Number(index as f64)));
                        fields.push(("value", Json::Number(value)));
                        "snap_start"
                    }
                    Signal::SnapComplete { index, value } => {
                        fields.push(("index", Json::Number(index as f64)));
                        fields.push(("value", Json::Number(value)));
                        "snap_complete"
                    }
                    Signal::Shift(value) => {
                        fields.push(("value", Json::Number(value)));
                        "shift"
                    }
                    Signal::Stretch(value) => {
                        fields.push(("value", Json::Number(value)));
                        "stretch"
                    }
                };
                ("scroll", name, fields)
            }
            Event::Clip(ClipEvent { clip, signal }) => {
                let mut fields = vec![("clip", handle(clip))];
                let name = match signal {
                    ClipSignal::Began => "began",
                    ClipSignal::Looped(count) => {
                        fields.push(("count", Json::Number(count as f64)));
                        "looped"
                    }
                    ClipSignal::Marker(marker) => {
                        fields.push(("marker", Json::Number(f64::from(marker))));
                        "marker"
                    }
                    ClipSignal::Paused => "paused",
                    ClipSignal::Completed => "completed",
                    ClipSignal::Cancelled => "cancelled",
                };
                ("clip", name, fields)
            }
            Event::Watch(WatchEvent { watch, signal }) => {
                let mut fields = vec![("watch", handle(watch))];
                let name = match signal {
                    WatchSignal::Enter { backward } => {
                        fields.push(("backward", Json::Bool(backward)));
                        "enter"
                    }
                    WatchSignal::Leave { backward } => {
                        fields.push(("backward", Json::Bool(backward)));
                        "leave"
                    }
                    WatchSignal::Progress(value) => {
                        fields.push(("value", Json::Number(value)));
                        "progress"
                    }
                    WatchSignal::SyncComplete => "sync_complete",
                    WatchSignal::Done => "done",
                };
                ("watch", name, fields)
            }
            Event::Drag(DragEvent { drag, signal }) => {
                let mut fields = vec![("drag", handle(drag))];
                let name = match signal {
                    DragSignal::Grabbed => "grabbed",
                    DragSignal::Moved(position) => {
                        fields.push(("position", pair(position)));
                        "moved"
                    }
                    DragSignal::Snapped(position) => {
                        fields.push(("position", pair(position)));
                        "snapped"
                    }
                    DragSignal::Released { velocity } => {
                        fields.push(("velocity", pair(velocity)));
                        "released"
                    }
                    DragSignal::Settled(position) => {
                        fields.push(("position", pair(position)));
                        "settled"
                    }
                };
                ("drag", name, fields)
            }
            Event::Recognizer(RecognizerEvent { recognizer, signal }) => {
                let mut fields = vec![("gesture", handle(recognizer))];
                let name = match signal {
                    RecognizerSignal::Tap(point) => {
                        fields.push(("point", pair(point)));
                        "tap"
                    }
                    RecognizerSignal::DoubleTap(point) => {
                        fields.push(("point", pair(point)));
                        "double_tap"
                    }
                    RecognizerSignal::LongPress(point) => {
                        fields.push(("point", pair(point)));
                        "long_press"
                    }
                    RecognizerSignal::Swipe { heading, velocity } => {
                        fields.push((
                            "heading",
                            text(match heading {
                                Heading::Left => "left",
                                Heading::Right => "right",
                                Heading::Up => "up",
                                Heading::Down => "down",
                            }),
                        ));
                        fields.push(("velocity", pair(velocity)));
                        "swipe"
                    }
                    RecognizerSignal::Pinch { scale, center } => {
                        fields.push(("scale", Json::Number(scale)));
                        fields.push(("center", pair(center)));
                        "pinch"
                    }
                    RecognizerSignal::Turn { degrees, center } => {
                        fields.push(("degrees", Json::Number(degrees)));
                        fields.push(("center", pair(center)));
                        "turn"
                    }
                };
                ("gesture", name, fields)
            }
            Event::Lost(count) => ("world", "lost", vec![("count", Json::Number(count as f64))]),
        };
        fields.insert(0, ("signal", text(signal)));
        fields.insert(0, ("area", text(area)));
        Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    fn send(world: &mut World, json: &Json) -> Result<Reply, (Invalid, Option<&'static str>)> {
        let name = json
            .get("command")
            .and_then(Json::text)
            .ok_or((Self::BAD_FIELD, Some("command")))?;
        let command: Command<'_> = match name {
            "world.frame" => Command::Frame(Self::number(json, "time")?),
            "world.pause" => Command::Tempo(TempoCommand::Pause),
            "world.resume" => Command::Tempo(TempoCommand::Resume),
            "world.speed" => Command::Tempo(TempoCommand::Speed(Self::number(json, "value")?)),
            "world.hidden" => Command::Tempo(TempoCommand::Hidden(Self::flag(json, "value")?)),
            "world.fps" => Command::Tempo(TempoCommand::Fps(Self::optional(json, "value")?)),
            "world.pace" => Command::Pace(Self::flag(json, "value")?),
            "trace.set" => {
                Command::Trace(Self::whole(json, "capacity", Some(0), u64::MAX)? as usize)
            }
            "scroll.to" => {
                let request = Request {
                    offset: Self::number_or(json, "offset", 0.0)?,
                    immediate: Self::flag_or(json, "immediate", false)?,
                    lock: Self::flag_or(json, "lock", false)?,
                    force: Self::flag_or(json, "force", false)?,
                    ..Request::default()
                };
                ScrollCommand::ScrollTo(Self::scope(json)?, Self::target(json)?, request).into()
            }
            "scroll.resize" => ScrollCommand::Resize(
                Self::scope(json)?,
                Dimensions::new(
                    Self::number(json, "width")?,
                    Self::number(json, "height")?,
                    Self::number(json, "scroll_width")?,
                    Self::number(json, "scroll_height")?,
                ),
            )
            .into(),
            "scroll.viewport" => {
                ScrollCommand::Viewport(Self::number(json, "width")?, Self::number(json, "height")?)
                    .into()
            }
            "scroll.start" => ScrollCommand::Start(Self::scope(json)?).into(),
            "scroll.stop" => ScrollCommand::Stop(Self::scope(json)?).into(),
            "scroll.reset" => ScrollCommand::Reset(Self::scope(json)?).into(),
            "scroll.lock" => ScrollCommand::Lock(Self::scope(json)?).into(),
            "scroll.unlock" => ScrollCommand::Unlock(Self::scope(json)?).into(),
            "lane.add" => {
                let kind = Self::kind(json)?;
                LaneCommand::Add {
                    target: Self::whole(json, "target", Some(0), u64::from(u32::MAX))? as u32,
                    property: Self::whole(json, "property", Some(0), u64::from(u32::MAX))? as u32,
                    kind,
                    start: Self::values(json, "start", false, kind.width())?,
                }
                .into()
            }
            "lane.set" => LaneCommand::Set(
                Self::handle(json, "lane")?,
                Self::values(json, "value", true, 4)?,
            )
            .into(),
            "lane.remove" => LaneCommand::Remove(Self::handle(json, "lane")?).into(),
            "lane.precision" => LaneCommand::Precision(match json.get("decimals") {
                None | Some(Json::Null) => None,
                Some(_) => Some(Self::whole(json, "decimals", None, u64::from(u8::MAX))? as u8),
            })
            .into(),
            "clip.create" => return Self::create(world, json),
            "clip.play" => ClipCommand::Play(Self::handle(json, "clip")?).into(),
            "clip.pause" => ClipCommand::Pause(Self::handle(json, "clip")?).into(),
            "clip.resume" => ClipCommand::Resume(Self::handle(json, "clip")?).into(),
            "clip.restart" => ClipCommand::Restart(Self::handle(json, "clip")?).into(),
            "clip.reverse" => ClipCommand::Reverse(Self::handle(json, "clip")?).into(),
            "clip.seek" => {
                ClipCommand::Seek(Self::handle(json, "clip")?, Self::number(json, "time")?).into()
            }
            "clip.rate" => {
                ClipCommand::Rate(Self::handle(json, "clip")?, Self::number(json, "value")?).into()
            }
            "clip.stretch" => {
                ClipCommand::Stretch(Self::handle(json, "clip")?, Self::number(json, "duration")?)
                    .into()
            }
            "clip.refresh" => ClipCommand::Refresh(Self::handle(json, "clip")?).into(),
            "clip.complete" => ClipCommand::Complete(Self::handle(json, "clip")?).into(),
            "clip.cancel" => ClipCommand::Cancel(Self::handle(json, "clip")?).into(),
            "clip.revert" => ClipCommand::Revert(Self::handle(json, "clip")?).into(),
            "clip.remove" => ClipCommand::Remove(Self::handle(json, "clip")?).into(),
            "group.pause" => Command::Group(GroupCommand::Pause(Self::group(json)?)),
            "group.resume" => Command::Group(GroupCommand::Resume(Self::group(json)?)),
            "group.revert" => Command::Group(GroupCommand::Revert(Self::group(json)?)),
            "group.remove" => Command::Group(GroupCommand::Remove(Self::group(json)?)),
            "follow.remove" => {
                Command::Follow(FollowCommand::Remove(Self::handle(json, "follower")?))
            }
            "watch.remove" => Command::Watch(WatchCommand::Remove(Self::handle(json, "watch")?)),
            "drag.remove" => Command::Drag(DragCommand::Remove(Self::handle(json, "drag")?)),
            "gesture.remove" => {
                Command::Recognizer(RecognizerCommand::Remove(Self::handle(json, "gesture")?))
            }
            "form.remove" => Command::Form(FormCommand::Remove(Self::handle(json, "form")?)),
            "scroll.input" => {
                let input = Self::input(json)?;
                let layers = Self::layers(json)?;
                return Self::dispatch(world, name, ScrollCommand::Input(input, &layers).into());
            }
            "scroll.native" => {
                ScrollCommand::NativeScroll(Self::scope(json)?, Self::number(json, "value")?).into()
            }
            "scroll.shown" => {
                ScrollCommand::Shown(Self::scope(json)?, Self::number(json, "value")?).into()
            }
            "scroll.measure" => {
                ScrollCommand::Measure(Self::scope(json)?, Self::dimensions(json)?).into()
            }
            "motion.reduce" => ScrollCommand::ReducedMotion(Self::flag(json, "value")?).into(),
            "selection.set" => ScrollCommand::Selection(match json.get("selection") {
                None | Some(Json::Null) => None,
                Some(selection) => Some(Selection {
                    start_x: Self::number(selection, "start_x")?,
                    start_y: Self::number(selection, "start_y")?,
                    end_x: Self::number(selection, "end_x")?,
                    end_y: Self::number(selection, "end_y")?,
                }),
            })
            .into(),
            "overflow.set" => ScrollCommand::Overflow(Self::flag(json, "value")?).into(),
            "pointer.down" => {
                let button = Self::whole(json, "button", Some(0), u64::from(u16::MAX))? as u16;
                let layers = Self::layers(json)?;
                return Self::dispatch(world, name, ScrollCommand::Pointer(button, &layers).into());
            }
            "link.click" => {
                let current = json
                    .get("current")
                    .and_then(Json::text)
                    .ok_or((Self::BAD_FIELD, Some("current")))?;
                let links = Self::texts(json, "links")?;
                return Self::dispatch(world, name, ScrollCommand::Click(current, &links).into());
            }
            "anchor.go" => ScrollCommand::Anchor(Self::target(json)?).into(),
            "nested.detach" => {
                ScrollCommand::Detach(Self::whole(json, "nested", None, u64::MAX)?).into()
            }
            "snap.init" => ScrollCommand::SnapInit(Self::snap(json)?).into(),
            "snap.add" => ScrollCommand::SnapAdd(Self::number(json, "value")?).into(),
            "snap.element" => {
                let rect = Self::rect(json)?;
                let aligns = Self::aligns(json)?;
                return Self::dispatch(
                    world,
                    name,
                    ScrollCommand::SnapAddElement(rect, &aligns).into(),
                );
            }
            "snap.update" => {
                ScrollCommand::SnapUpdate(Self::index(json, "id")?, Self::rect(json)?).into()
            }
            "snap.remove" => ScrollCommand::SnapRemove(Self::index(json, "id")?).into(),
            "snap.go" => ScrollCommand::SnapGoTo(Self::signed(json, "index")?).into(),
            "snap.next" => ScrollCommand::SnapNext.into(),
            "snap.previous" => ScrollCommand::SnapPrevious.into(),
            "snap.start" => ScrollCommand::SnapStart.into(),
            "snap.stop" => ScrollCommand::SnapStop.into(),
            "lane.remove_many" => {
                let lanes = Self::handles(json, "lanes")?;
                return Self::dispatch(world, name, LaneCommand::RemoveMany(&lanes).into());
            }
            "clip.open" => ClipCommand::Open(Self::playback(json)?).into(),
            "clip.add" => {
                let clip = Self::handle(json, "clip")?;
                let position = Self::position(json)?;
                return match (json.get("open"), json.get("sync")) {
                    (Some(_), None) => Self::dispatch(
                        world,
                        name,
                        ClipCommand::Add(clip, Piece::Open(Self::handle(json, "open")?), position)
                            .into(),
                    ),
                    (None, Some(_)) => Self::dispatch(
                        world,
                        name,
                        ClipCommand::Add(clip, Piece::Sync(Self::handle(json, "sync")?), position)
                            .into(),
                    ),
                    (None, None) => Self::spec(json, |spec| {
                        Self::dispatch(
                            world,
                            name,
                            ClipCommand::Add(clip, Piece::Spec(spec), position).into(),
                        )
                    }),
                    (Some(_), Some(_)) => Err((Self::BAD_FIELD, Some("sync"))),
                };
            }
            "clip.label" => ClipCommand::Label(
                Self::handle(json, "clip")?,
                Self::index(json, "label")?,
                Self::position(json)?,
            )
            .into(),
            "clip.marker" => ClipCommand::Marker(
                Self::handle(json, "clip")?,
                Self::index(json, "marker")?,
                Self::position(json)?,
            )
            .into(),
            "clip.seal" => ClipCommand::Seal(Self::handle(json, "clip")?).into(),
            "follow.motion" => Command::Follow(FollowCommand::Motion {
                lane: Self::handle(json, "lane")?,
                channel: Self::whole(json, "channel", Some(0), u64::from(u8::MAX))? as u8,
                motion: Self::motion(json)?,
                group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
            }),
            "follow.set" => Command::Follow(FollowCommand::Set(
                Self::handle(json, "follower")?,
                Self::number(json, "value")?,
            )),
            "state.define" => {
                let state = Self::index(json, "state")?;
                let targets = json
                    .get("values")
                    .and_then(Json::list)
                    .ok_or((Self::BAD_FIELD, Some("values")))?
                    .iter()
                    .map(|pair| match pair.list() {
                        Some([lane, value]) => Self::raw(lane)
                            .map(Handle::from_raw)
                            .zip(value.number())
                            .ok_or((Self::BAD_FIELD, Some("values"))),
                        _ => Err((Self::BAD_FIELD, Some("values"))),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                return Self::dispatch(
                    world,
                    name,
                    Command::Follow(FollowCommand::Define(state, &targets)),
                );
            }
            "state.go" => Command::Follow(FollowCommand::Go(Self::index(json, "state")?)),
            "watch.add" => {
                let spec = Self::watch(json)?;
                return Self::dispatch(world, name, Command::Watch(WatchCommand::Add(&spec)));
            }
            "watch.update" => Command::Watch(WatchCommand::Update(
                Self::handle(json, "watch")?,
                Self::number(json, "start")?,
                Self::number(json, "size")?,
            )),
            "watch.link" => Command::Watch(WatchCommand::Link(
                Self::handle(json, "watch")?,
                Self::link(json)?,
            )),
            "drag.add" => {
                let points = [Self::points(json, "snap_x")?, Self::points(json, "snap_y")?];
                let spec = Self::drag(json, &points)?;
                return Self::dispatch(world, name, Command::Drag(DragCommand::Add(&spec)));
            }
            "drag.bounds" => Command::Drag(DragCommand::Bounds(
                Self::handle(json, "drag")?,
                Self::bounds(json, "bounds")?,
            )),
            "drag.down" => Command::Drag(DragCommand::Down(
                Self::handle(json, "drag")?,
                Self::contact(json)?,
            )),
            "drag.move" => {
                let drag = Self::handle(json, "drag")?;
                let contact = Self::contact(json)?;
                let layers = Self::layers(json)?;
                return Self::dispatch(
                    world,
                    name,
                    Command::Drag(DragCommand::Move(drag, contact, &layers)),
                );
            }
            "drag.up" => Command::Drag(DragCommand::Up(
                Self::handle(json, "drag")?,
                Self::contact(json)?,
            )),
            "drag.cancel" => Command::Drag(DragCommand::Cancel(Self::handle(json, "drag")?)),
            "drag.enable" => Command::Drag(DragCommand::Enable(
                Self::handle(json, "drag")?,
                Self::flag(json, "value")?,
            )),
            "drag.set" => Command::Drag(DragCommand::Set(
                Self::handle(json, "drag")?,
                [Self::optional(json, "x")?, Self::optional(json, "y")?],
            )),
            "drag.stop" => Command::Drag(DragCommand::Stop(Self::handle(json, "drag")?)),
            "drag.reset" => Command::Drag(DragCommand::Reset(Self::handle(json, "drag")?)),
            "drag.in_view" => Command::Drag(DragCommand::InView(
                Self::handle(json, "drag")?,
                Self::bounds(json, "bounds")?.ok_or((Self::BAD_FIELD, Some("bounds")))?,
            )),
            "gesture.add" => {
                let standard = RecognizerSpec::default();
                Command::Recognizer(RecognizerCommand::Add(RecognizerSpec {
                    press_ms: Self::number_or(json, "press_ms", standard.press_ms)?,
                    double_ms: Self::number_or(json, "double_ms", standard.double_ms)?,
                    swipe_distance: Self::number_or(
                        json,
                        "swipe_distance",
                        standard.swipe_distance,
                    )?,
                    swipe_speed: Self::number_or(json, "swipe_speed", standard.swipe_speed)?,
                    group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
                }))
            }
            "gesture.down" => Command::Recognizer(RecognizerCommand::Down(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            "gesture.move" => Command::Recognizer(RecognizerCommand::Move(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            "gesture.up" => Command::Recognizer(RecognizerCommand::Up(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            "gesture.cancel" => {
                Command::Recognizer(RecognizerCommand::Cancel(Self::handle(json, "gesture")?))
            }
            "path.add" => {
                let text = json
                    .get("d")
                    .and_then(Json::text)
                    .ok_or((Self::BAD_FIELD, Some("d")))?;
                Command::Form(FormCommand::Path(
                    text,
                    Self::number_or(json, "tolerance", Path::TOLERANCE)?,
                ))
            }
            "path.remove" => Command::Form(FormCommand::Discard(Self::handle(json, "path")?)),
            "form.trail" => Command::Form(FormCommand::Trail(
                TrailSpec::new(
                    Self::handle(json, "path")?,
                    Self::feed(json, "progress")?,
                    Self::handle(json, "out")?,
                )
                .shifted(Self::number_or(json, "offset", 0.0)?),
            )),
            "form.morph" => Command::Form(FormCommand::Morph(
                MorphSpec::new(
                    Self::handle(json, "from")?,
                    Self::handle(json, "to")?,
                    Self::feed(json, "progress")?,
                )
                .sampled(Self::whole(
                    json,
                    "points",
                    Some(MorphSpec::POINTS as u64),
                    u64::MAX,
                )? as usize),
            )),
            "form.stroke" => {
                let mut spec = StrokeSpec::new(
                    Self::number(json, "length")?,
                    Self::feed(json, "to")?,
                    Self::handle(json, "out")?,
                );
                if json.get("from").is_some() {
                    spec = spec.starting(Self::feed(json, "from")?);
                }
                if let Some(scale) = Self::optional(json, "scale")? {
                    spec = spec.scaled(scale);
                }
                Command::Form(FormCommand::Stroke(spec))
            }
            "form.scramble" => {
                let word = |key: &'static str| {
                    json.get(key)
                        .and_then(Json::text)
                        .ok_or((Self::BAD_FIELD, Some(key)))
                };
                let mut spec =
                    ScrambleSpec::new(word("start")?, word("end")?, Self::feed(json, "progress")?)
                        .seeded(Self::whole(json, "seed", Some(0), u64::from(u32::MAX))? as u32)
                        .settling(
                            Self::number_or(json, "settle", ScrambleSpec::SETTLE)?,
                            Self::whole(
                                json,
                                "churn",
                                Some(u64::from(ScrambleSpec::CHURN)),
                                u64::from(u32::MAX),
                            )? as u32,
                        )
                        .revealed(match json.get("reveal").map(Json::text) {
                            None | Some(Some("left")) => Reveal::Left,
                            Some(Some("right")) => Reveal::Right,
                            Some(Some("center")) => Reveal::Center,
                            Some(Some("random")) => Reveal::Random,
                            Some(_) => return Err((Self::BAD_FIELD, Some("reveal"))),
                        });
                if json.get("pool").is_some() {
                    spec = spec.drawn_from(word("pool")?);
                }
                return Self::dispatch(world, name, Command::Form(FormCommand::Scramble(&spec)));
            }
            "form.lines" => {
                let blocks = Self::blocks(json)?;
                return Self::dispatch(world, name, Command::Form(FormCommand::Lines(&blocks)));
            }
            "form.flip" => {
                let before = Self::nodes(json, "before")?;
                let after = Self::nodes(json, "after")?;
                let mut spec = FlipSpec::new(&before, &after, Self::feed(json, "progress")?);
                if json.get("previous").is_some() {
                    spec = spec.continuing(Self::handle(json, "previous")?);
                }
                return Self::dispatch(world, name, Command::Form(FormCommand::Flip(&spec)));
            }
            _ => return Err((Self::UNKNOWN_COMMAND, Some("command"))),
        };
        Self::dispatch(world, name, command)
    }

    fn dispatch(
        world: &mut World,
        name: &str,
        command: Command<'_>,
    ) -> Result<Reply, (Invalid, Option<&'static str>)> {
        if command.name() == name {
            Ok(world.dispatch(command))
        } else {
            Err((Self::UNKNOWN_COMMAND, Some("command")))
        }
    }

    fn create(world: &mut World, json: &Json) -> Result<Reply, (Invalid, Option<&'static str>)> {
        Self::spec(json, |spec| {
            Self::dispatch(world, "clip.create", ClipCommand::Create(spec).into())
        })
    }

    fn spec(
        json: &Json,
        then: impl FnOnce(&ClipSpec<'_>) -> Result<Reply, (Invalid, Option<&'static str>)>,
    ) -> Result<Reply, (Invalid, Option<&'static str>)> {
        let tracks = json
            .get("tracks")
            .and_then(Json::list)
            .ok_or((Self::BAD_FIELD, Some("tracks")))?;
        let mut lanes = Vec::with_capacity(tracks.len());
        let mut keys = Vec::with_capacity(tracks.len());
        for track in tracks {
            lanes.push(Self::handles(track, "lanes")?);
            keys.push(Self::keys(track)?);
        }
        let mut specs = Vec::with_capacity(tracks.len());
        for ((track, lanes), keys) in tracks.iter().zip(&lanes).zip(&keys) {
            let mut spec = TrackSpec::new(lanes, keys).channel(Self::whole(
                track,
                "channel",
                Some(0),
                u64::from(u8::MAX),
            )? as u8);
            if let Some(duration) = Self::optional(track, "duration")? {
                spec = spec.lasting(duration);
            }
            if let Some(delay) = Self::optional(track, "delay")? {
                spec = spec.after(delay);
            }
            if let Some(easing) = Self::easing(track)? {
                spec = spec.eased(easing);
            }
            specs.push(spec);
        }
        then(&ClipSpec {
            tracks: &specs,
            playback: Self::playback(json)?,
        })
    }

    fn playback(json: &Json) -> Result<Playback, (Invalid, Option<&'static str>)> {
        let standard = Playback::default();
        Ok(Playback {
            repeat: match json.get("loop") {
                None | Some(Json::Null) | Some(Json::Bool(false)) => standard.repeat,
                Some(Json::Bool(true)) => Repeat::Endless,
                Some(_) => {
                    Repeat::Times(Self::whole(json, "loop", None, u64::from(u32::MAX))? as u32)
                }
            },
            gap: Self::number_or(json, "gap", standard.gap)?,
            alternate: Self::flag_or(json, "alternate", standard.alternate)?,
            reversed: Self::flag_or(json, "reversed", standard.reversed)?,
            speed: Self::number_or(json, "speed", standard.speed)?,
            easing: Self::easing(json)?,
            autoplay: Self::flag_or(json, "autoplay", standard.autoplay)?,
            duration: Self::number_or(json, "duration", standard.duration)?,
            group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
            muted: Self::flag_or(json, "muted", standard.muted)?,
            frame_rate: match json.get("frame_rate") {
                None | Some(Json::Null) => standard.frame_rate,
                Some(_) => Some(Self::number(json, "frame_rate")?),
            },
        })
    }

    fn position(json: &Json) -> Result<Position, (Invalid, Option<&'static str>)> {
        if let Some(at) = Self::optional(json, "at")? {
            return Ok(Position::At(at));
        }
        let nudge = match (
            Self::optional(json, "plus")?,
            Self::optional(json, "minus")?,
            Self::optional(json, "times")?,
        ) {
            (None, None, None) => Nudge::None,
            (Some(plus), None, None) => Nudge::Plus(plus),
            (None, Some(minus), None) => Nudge::Minus(minus),
            (None, None, Some(times)) => Nudge::Times(times),
            _ => return Err((Self::BAD_FIELD, Some("plus"))),
        };
        match json.get("place").map(Json::text) {
            None | Some(Some("end")) => Ok(Position::End(nudge)),
            Some(Some("with_previous")) => Ok(Position::WithPrevious(nudge)),
            Some(Some("after_previous")) => Ok(Position::AfterPrevious(nudge)),
            Some(Some("label")) => Ok(Position::Label(Self::index(json, "at_label")?, nudge)),
            Some(_) => Err((Self::BAD_FIELD, Some("place"))),
        }
    }

    fn input(json: &Json) -> Result<Input, (Invalid, Option<&'static str>)> {
        match json.get("kind").and_then(Json::text) {
            Some("wheel") => Ok(Input::Wheel {
                dx: Self::number_or(json, "dx", 0.0)?,
                dy: Self::number_or(json, "dy", 0.0)?,
                mode: match json.get("mode").map(Json::text) {
                    None | Some(Some("pixel")) => DeltaMode::Pixel,
                    Some(Some("line")) => DeltaMode::Line,
                    Some(Some("page")) => DeltaMode::Page,
                    Some(_) => return Err((Self::BAD_FIELD, Some("mode"))),
                },
                ctrl: Self::flag_or(json, "ctrl", false)?,
            }),
            Some("touch_start") => Ok(Input::TouchStart {
                x: Self::number(json, "x")?,
                y: Self::number(json, "y")?,
            }),
            Some("touch_move") => Ok(Input::TouchMove {
                x: Self::number(json, "x")?,
                y: Self::number(json, "y")?,
                cancelable: Self::flag_or(json, "cancelable", true)?,
            }),
            Some("touch_end") => Ok(Input::TouchEnd),
            _ => Err((Self::BAD_FIELD, Some("kind"))),
        }
    }

    fn layers(json: &Json) -> Result<Vec<Layer>, (Invalid, Option<&'static str>)> {
        let items = match json.get("layers") {
            None | Some(Json::Null) => return Ok(Vec::new()),
            Some(value) => value.list().ok_or((Self::BAD_FIELD, Some("layers")))?,
        };
        items
            .iter()
            .map(|item| {
                Ok(Layer {
                    id: Self::whole(item, "id", Some(0), u64::MAX)?,
                    bits: Self::whole(item, "bits", Some(0), u64::from(u16::MAX))? as u16,
                    scroll_width: Self::number_or(item, "scroll_width", 0.0)?,
                    scroll_height: Self::number_or(item, "scroll_height", 0.0)?,
                    client_width: Self::number_or(item, "client_width", 0.0)?,
                    client_height: Self::number_or(item, "client_height", 0.0)?,
                    scroll_left: Self::number_or(item, "scroll_left", 0.0)?,
                    scroll_top: Self::number_or(item, "scroll_top", 0.0)?,
                })
            })
            .collect()
    }

    fn dimensions(json: &Json) -> Result<Dimensions, (Invalid, Option<&'static str>)> {
        Ok(Dimensions::new(
            Self::number(json, "width")?,
            Self::number(json, "height")?,
            Self::number(json, "scroll_width")?,
            Self::number(json, "scroll_height")?,
        ))
    }

    fn texts<'j>(
        json: &'j Json,
        key: &'static str,
    ) -> Result<Vec<&'j str>, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            None | Some(Json::Null) => Ok(Vec::new()),
            Some(value) => value
                .list()
                .and_then(|items| items.iter().map(Json::text).collect())
                .ok_or((Self::BAD_FIELD, Some(key))),
        }
    }

    fn rect(json: &Json) -> Result<SnapRect, (Invalid, Option<&'static str>)> {
        Ok(SnapRect {
            top: Self::number(json, "top")?,
            left: Self::number_or(json, "left", 0.0)?,
            width: Self::number_or(json, "width", 0.0)?,
            height: Self::number(json, "height")?,
        })
    }

    fn aligns(json: &Json) -> Result<Vec<Align>, (Invalid, Option<&'static str>)> {
        Self::texts(json, "align")?
            .into_iter()
            .map(|align| match align {
                "start" => Ok(Align::Start),
                "center" => Ok(Align::Center),
                "end" => Ok(Align::End),
                _ => Err((Self::BAD_FIELD, Some("align"))),
            })
            .collect()
    }

    fn snap(json: &Json) -> Result<SnapOptions, (Invalid, Option<&'static str>)> {
        let standard = SnapOptions::default();
        Ok(SnapOptions {
            kind: match json.get("kind").map(Json::text) {
                None => standard.kind,
                Some(Some("mandatory")) => SnapKind::Mandatory,
                Some(Some("proximity")) => SnapKind::Proximity,
                Some(Some("lock")) => SnapKind::Lock,
                Some(_) => return Err((Self::BAD_FIELD, Some("kind"))),
            },
            motion: Self::motion(json)?,
            threshold: match json.get("threshold") {
                None | Some(Json::Null) => standard.threshold,
                Some(Json::Text(text)) if text == "viewport" => Threshold::Viewport,
                Some(threshold) => match (threshold.get("percent"), threshold.get("absolute")) {
                    (Some(Json::Number(percent)), None) => Threshold::Percent(*percent),
                    (None, Some(Json::Number(absolute))) => Threshold::Absolute(*absolute),
                    _ => return Err((Self::BAD_FIELD, Some("threshold"))),
                },
            },
            debounce: Self::number_or(json, "debounce", standard.debounce)?,
            landing: Self::flag_or(json, "landing", standard.landing)?,
        })
    }

    fn motion(json: &Json) -> Result<Motion, (Invalid, Option<&'static str>)> {
        Ok(Motion {
            lerp: Self::optional(json, "lerp")?,
            duration: Self::optional(json, "duration")?,
            easing: Self::easing(json)?,
        })
    }

    fn contact(json: &Json) -> Result<Contact, (Invalid, Option<&'static str>)> {
        Ok(Contact {
            pointer: Self::whole(json, "pointer", Some(0), u64::from(u32::MAX))? as u32,
            time: Self::number(json, "time")?,
            x: Self::number(json, "x")?,
            y: Self::number(json, "y")?,
            kind: match json.get("pointer_kind").map(Json::text) {
                None | Some(Some("mouse")) => ContactKind::Mouse,
                Some(Some("touch")) => ContactKind::Touch,
                Some(_) => return Err((Self::BAD_FIELD, Some("pointer_kind"))),
            },
        })
    }

    fn pair(json: &Json, key: &'static str) -> Result<[f64; 2], (Invalid, Option<&'static str>)> {
        match json.get(key).and_then(Json::list) {
            Some([x, y]) => x
                .number()
                .zip(y.number())
                .map(|(x, y)| [x, y])
                .ok_or((Self::BAD_FIELD, Some(key))),
            _ => Err((Self::BAD_FIELD, Some(key))),
        }
    }

    fn bounds(
        json: &Json,
        key: &'static str,
    ) -> Result<Option<DragBounds>, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(bounds) => Ok(Some(DragBounds {
                min: Self::pair(bounds, "min")?,
                max: Self::pair(bounds, "max")?,
            })),
        }
    }

    fn points(json: &Json, key: &'static str) -> Result<Vec<f64>, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            Some(Json::List(items)) => items
                .iter()
                .map(Json::number)
                .collect::<Option<Vec<f64>>>()
                .ok_or((Self::BAD_FIELD, Some(key))),
            _ => Ok(Vec::new()),
        }
    }

    fn drag<'p>(
        json: &Json,
        points: &'p [Vec<f64>; 2],
    ) -> Result<DragSpec<'p>, (Invalid, Option<&'static str>)> {
        let standard = DragSpec::new([0.0, 0.0]);
        let throw = Throw::default();
        let snap = |key: &'static str,
                    points: &'p [f64]|
         -> Result<DragSnap<'p>, (Invalid, Option<&'static str>)> {
            match json.get(key) {
                None | Some(Json::Null) => Ok(DragSnap::Free),
                Some(Json::List(_)) => Ok(DragSnap::Points(points)),
                Some(grid) => Ok(DragSnap::Grid {
                    step: Self::number(grid, "step")?,
                    origin: Self::number_or(grid, "origin", 0.0)?,
                }),
            }
        };
        Ok(DragSpec {
            start: match json.get("start") {
                None | Some(Json::Null) => standard.start,
                Some(_) => Self::pair(json, "start")?,
            },
            axis: match json.get("axis").map(Json::text) {
                None | Some(Some("both")) => DragAxis::Both,
                Some(Some("horizontal")) => DragAxis::Horizontal,
                Some(Some("vertical")) => DragAxis::Vertical,
                Some(Some("dominant")) => DragAxis::Dominant,
                Some(_) => return Err((Self::BAD_FIELD, Some("axis"))),
            },
            bounds: Self::bounds(json, "bounds")?,
            rubber: match json.get("rubber") {
                None | Some(Json::Null) => standard.rubber,
                Some(rubber) => Rubber::new(
                    Self::number(rubber, "factor")?,
                    Self::number(rubber, "limit")?,
                )
                .ok_or((Self::BAD_FIELD, Some("rubber")))?,
            },
            snap: [snap("snap_x", &points[0])?, snap("snap_y", &points[1])?],
            throw: Throw {
                fastest: Self::number_or(json, "fastest", throw.fastest)?,
                slowest: Self::number_or(json, "slowest", throw.slowest)?,
                multiplier: Self::number_or(json, "multiplier", throw.multiplier)?,
                decay: match json.get("decay") {
                    None | Some(Json::Null) => throw.decay,
                    Some(decay) => Some(match (decay.get("exponential"), decay.get("brake")) {
                        (Some(Json::Number(rate)), None) => Decay::Exponential(*rate),
                        (None, Some(Json::Number(rate))) => Decay::Brake(*rate),
                        _ => return Err((Self::BAD_FIELD, Some("decay"))),
                    })
                    .filter(|decay| decay.valid())
                    .ok_or((Self::BAD_FIELD, Some("decay")))?,
                },
                spring: match json.get("spring") {
                    None | Some(Json::Null) => throw.spring,
                    Some(spring) if spring.get("bounce").is_some() => Spring::tuned(
                        Self::number(spring, "bounce")?,
                        Self::number(spring, "duration")?,
                    )
                    .ok_or((Self::BAD_FIELD, Some("spring")))?,
                    Some(spring) => Spring::new(
                        Self::number_or(spring, "mass", 1.0)?,
                        Self::number(spring, "stiffness")?,
                        Self::number(spring, "damping")?,
                        Self::number_or(spring, "velocity", 0.0)?,
                    )
                    .ok_or((Self::BAD_FIELD, Some("spring")))?,
                },
            },
            edge: match json.get("edge") {
                None | Some(Json::Null) => None,
                Some(edge) => Some(DragEdge {
                    min: Self::pair(edge, "min")?,
                    max: Self::pair(edge, "max")?,
                    zone: Self::number(edge, "zone")?,
                    speed: Self::number(edge, "speed")?,
                }),
            },
            group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
            ..standard
        })
    }

    fn watch(json: &Json) -> Result<WatchSpec, (Invalid, Option<&'static str>)> {
        let standard = WatchSpec::new(Self::number(json, "start")?, Self::number(json, "size")?);
        Ok(WatchSpec {
            scope: Self::scope(json)?,
            enter: Self::edge(json, "enter", standard.enter)?,
            leave: Self::edge(json, "leave", standard.leave)?,
            coupling: match json.get("coupling").map(Json::text) {
                None => standard.coupling,
                Some(Some("off")) => Coupling::Off,
                Some(Some("direct")) => Coupling::Direct,
                Some(Some("smooth")) => Coupling::Smooth(Self::motion(json)?),
                Some(Some("eased")) => {
                    Coupling::Eased(Self::easing(json)?.ok_or((Self::BAD_FIELD, Some("easing")))?)
                }
                Some(_) => return Err((Self::BAD_FIELD, Some("coupling"))),
            },
            once: Self::flag_or(json, "once", standard.once)?,
            group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
            ..standard
        })
    }

    fn edge(
        json: &Json,
        key: &'static str,
        standard: Edge,
    ) -> Result<Edge, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            None | Some(Json::Null) => Ok(standard),
            Some(edge) => Self::mark(edge.get("container"))
                .zip(Self::mark(edge.get("target")))
                .map(|(container, target)| Edge { container, target })
                .ok_or((Self::BAD_FIELD, Some(key))),
        }
    }

    fn mark(value: Option<&Json>) -> Option<Mark> {
        let value = value?;
        let side = |value: &Json| match value {
            Json::Text(text) => match text.as_str() {
                "start" => Some(Side::Start),
                "center" => Some(Side::Center),
                "end" => Some(Side::End),
                "min" => Some(Side::Min),
                "max" => Some(Side::Max),
                _ => None,
            },
            Json::Object(_) => match (value.get("percent"), value.get("pixels")) {
                (Some(Json::Number(percent)), None) => Some(Side::Percent(*percent)),
                (None, Some(Json::Number(pixels))) => Some(Side::Pixels(*pixels)),
                _ => None,
            },
            _ => None,
        };
        match value.get("side") {
            None => side(value).map(Mark::at),
            Some(inner) => {
                let offset = match (value.get("plus"), value.get("minus"), value.get("times")) {
                    (None, None, None) => Offset::None,
                    (Some(Json::Number(plus)), None, None) => Offset::Plus(*plus),
                    (None, Some(Json::Number(minus)), None) => Offset::Minus(*minus),
                    (None, None, Some(Json::Number(times))) => Offset::Times(*times),
                    _ => return None,
                };
                side(inner).map(|side| Mark::at(side).shifted(offset))
            }
        }
    }

    fn link(json: &Json) -> Result<Option<Link>, (Invalid, Option<&'static str>)> {
        let Some(link) = json.get("link").filter(|link| **link != Json::Null) else {
            return Ok(None);
        };
        if link.get("lane").is_some() {
            return Ok(Some(Link::Lane {
                lane: Self::handle(link, "lane")?,
                channel: Self::whole(link, "channel", Some(0), u64::from(u8::MAX))? as u8,
                from: Self::number(link, "from")?,
                to: Self::number(link, "to")?,
            }));
        }
        let clip = Self::handle(link, "clip")?;
        let Some(cues) = link.get("cues") else {
            return Ok(Some(Link::Clip(clip)));
        };
        let mut chosen = [Cue::None; 4];
        let names = cues.list().filter(|names| names.len() == 4);
        for (slot, name) in chosen
            .iter_mut()
            .zip(names.ok_or((Self::BAD_FIELD, Some("cues")))?)
        {
            *slot = match name.text() {
                Some("none") => Cue::None,
                Some("play") => Cue::Play,
                Some("pause") => Cue::Pause,
                Some("resume") => Cue::Resume,
                Some("restart") => Cue::Restart,
                Some("reverse") => Cue::Reverse,
                Some("complete") => Cue::Complete,
                Some("revert") => Cue::Revert,
                _ => return Err((Self::BAD_FIELD, Some("cues"))),
            };
        }
        Ok(Some(Link::Cues(clip, chosen)))
    }

    fn feed(json: &Json, key: &'static str) -> Result<Feed, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            Some(Json::Number(fixed)) => Ok(Feed::Fixed(*fixed)),
            Some(feed @ Json::Object(_)) => Ok(Feed::Lane(
                Self::handle(feed, "lane")?,
                Self::whole(feed, "channel", Some(0), u64::from(u8::MAX))? as u8,
            )),
            _ => Err((Self::BAD_FIELD, Some(key))),
        }
    }

    fn blocks(json: &Json) -> Result<Vec<Block>, (Invalid, Option<&'static str>)> {
        json.get("blocks")
            .and_then(Json::list)
            .ok_or((Self::BAD_FIELD, Some("blocks")))?
            .iter()
            .map(Self::block)
            .collect()
    }

    fn block(json: &Json) -> Result<Block, (Invalid, Option<&'static str>)> {
        Ok(Block {
            x: Self::number(json, "x")?,
            y: Self::number(json, "y")?,
            width: Self::number(json, "width")?,
            height: Self::number(json, "height")?,
        })
    }

    fn nodes(json: &Json, key: &'static str) -> Result<Vec<Node>, (Invalid, Option<&'static str>)> {
        json.get(key)
            .and_then(Json::list)
            .ok_or((Self::BAD_FIELD, Some(key)))?
            .iter()
            .map(|node| {
                Ok(Node {
                    id: Self::index(node, "id")?,
                    parent: match node.get("parent") {
                        None | Some(Json::Null) => None,
                        Some(_) => Some(Self::index(node, "parent")?),
                    },
                    block: Self::block(node)?,
                })
            })
            .collect()
    }

    fn index(json: &Json, key: &'static str) -> Result<u32, (Invalid, Option<&'static str>)> {
        Ok(Self::whole(json, key, None, u64::from(u32::MAX))? as u32)
    }

    fn signed(json: &Json, key: &'static str) -> Result<i64, (Invalid, Option<&'static str>)> {
        Self::optional(json, key)?
            .filter(|number| number.fract() == 0.0 && number.abs() <= Self::EXACT)
            .map(|number| number as i64)
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    fn keys(track: &Json) -> Result<Vec<Key>, (Invalid, Option<&'static str>)> {
        match track.get("keys") {
            None => Ok(vec![Self::key(track)?]),
            Some(Json::List(items)) => items.iter().map(Self::key).collect(),
            Some(_) => Err((Self::BAD_FIELD, Some("keys"))),
        }
    }

    fn key(item: &Json) -> Result<Key, (Invalid, Option<&'static str>)> {
        let mut key = Key::to(Self::number(item, "to")?);
        if let Some(from) = Self::optional(item, "from")? {
            key = key.from(from);
        }
        if let Some(duration) = Self::optional(item, "duration")? {
            key = key.lasting(duration);
        }
        if let Some(delay) = Self::optional(item, "delay")? {
            key = key.after(delay);
        }
        if let Some(easing) = Self::easing(item)? {
            key = key.eased(easing);
        }
        Ok(key)
    }

    fn easing(json: &Json) -> Result<Option<Easing>, (Invalid, Option<&'static str>)> {
        match json.get("easing") {
            None | Some(Json::Null) => Ok(None),
            Some(value) => value
                .text()
                .and_then(Easing::named)
                .map(Some)
                .ok_or((Self::BAD_FIELD, Some("easing"))),
        }
    }

    fn kind(json: &Json) -> Result<Kind, (Invalid, Option<&'static str>)> {
        match json.get("kind").map(Json::text) {
            None | Some(Some("scalar")) => Ok(Kind::Scalar),
            Some(Some("angle")) => Ok(Kind::Angle),
            Some(Some("vector")) => {
                Ok(Kind::Vector(
                    Self::whole(json, "width", None, u64::from(u8::MAX))? as u8,
                ))
            }
            Some(_) => Err((Self::BAD_FIELD, Some("kind"))),
        }
    }

    fn values(
        json: &Json,
        key: &'static str,
        required: bool,
        most: usize,
    ) -> Result<[f64; 4], (Invalid, Option<&'static str>)> {
        let bad = (Self::BAD_FIELD, Some(key));
        let mut values = [0.0; 4];
        match json.get(key) {
            None if !required => {}
            Some(Json::Number(number)) => values[0] = *number,
            Some(Json::List(items)) if items.len() <= most.min(values.len()) => {
                for (slot, item) in values.iter_mut().zip(items) {
                    *slot = item.number().ok_or(bad)?;
                }
            }
            _ => return Err(bad),
        }
        Ok(values)
    }

    fn scope(json: &Json) -> Result<Scope, (Invalid, Option<&'static str>)> {
        Ok(match json.get("nested") {
            None | Some(Json::Null) => Scope::Root,
            Some(_) => Scope::Nested(Self::whole(json, "nested", None, u64::MAX)?),
        })
    }

    fn target(json: &Json) -> Result<Target, (Invalid, Option<&'static str>)> {
        match json.get("value") {
            Some(Json::Number(number)) => Ok(Target::Value(*number)),
            Some(Json::Text(text)) if text == "start" => Ok(Target::Start),
            Some(Json::Text(text)) if text == "end" => Ok(Target::End),
            _ => Err((Self::BAD_FIELD, Some("value"))),
        }
    }

    fn group(json: &Json) -> Result<u32, (Invalid, Option<&'static str>)> {
        Ok(Self::whole(json, "group", None, u64::from(u32::MAX))? as u32)
    }

    fn handle(json: &Json, key: &'static str) -> Result<Handle, (Invalid, Option<&'static str>)> {
        json.get(key)
            .and_then(Self::raw)
            .map(Handle::from_raw)
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    fn handles(
        json: &Json,
        key: &'static str,
    ) -> Result<Vec<Handle>, (Invalid, Option<&'static str>)> {
        json.get(key)
            .and_then(Json::list)
            .and_then(|items| {
                items
                    .iter()
                    .map(|item| Self::raw(item).map(Handle::from_raw))
                    .collect()
            })
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    fn raw(value: &Json) -> Option<u64> {
        match value {
            Json::Text(text) => text.parse().ok(),
            Json::Number(number)
                if number.fract() == 0.0 && (0.0..=Self::EXACT).contains(number) =>
            {
                Some(*number as u64)
            }
            _ => None,
        }
    }

    fn whole(
        json: &Json,
        key: &'static str,
        default: Option<u64>,
        most: u64,
    ) -> Result<u64, (Invalid, Option<&'static str>)> {
        let bad = (Self::BAD_FIELD, Some(key));
        match json.get(key) {
            None | Some(Json::Null) => default.ok_or(bad),
            Some(value) => Self::raw(value).filter(|&whole| whole <= most).ok_or(bad),
        }
    }

    fn number(json: &Json, key: &'static str) -> Result<f64, (Invalid, Option<&'static str>)> {
        json.get(key)
            .and_then(Json::number)
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    fn optional(
        json: &Json,
        key: &'static str,
    ) -> Result<Option<f64>, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(value) => value.number().map(Some).ok_or((Self::BAD_FIELD, Some(key))),
        }
    }

    fn number_or(
        json: &Json,
        key: &'static str,
        default: f64,
    ) -> Result<f64, (Invalid, Option<&'static str>)> {
        Ok(Self::optional(json, key)?.unwrap_or(default))
    }

    fn flag(json: &Json, key: &'static str) -> Result<bool, (Invalid, Option<&'static str>)> {
        json.get(key)
            .and_then(Json::boolean)
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    fn flag_or(
        json: &Json,
        key: &'static str,
        default: bool,
    ) -> Result<bool, (Invalid, Option<&'static str>)> {
        match json.get(key) {
            None | Some(Json::Null) => Ok(default),
            Some(_) => Self::flag(json, key),
        }
    }

    fn reply(reply: Reply) -> Json {
        let flags: Vec<Json> = [
            (Reply::PREVENT, "prevent"),
            (Reply::STOP, "stop"),
            (Reply::REJECTED, "rejected"),
            (Reply::UNKNOWN, "unknown"),
            (Reply::ANCHOR, "anchor"),
        ]
        .into_iter()
        .filter(|(flag, _)| reply.contains(*flag))
        .map(|(_, name)| Json::Text(name.into()))
        .collect();
        let ok = !reply.contains(Reply::REJECTED) && !reply.contains(Reply::UNKNOWN);
        let mut fields = vec![("ok".into(), Json::Bool(ok))];
        if !flags.is_empty() {
            fields.push(("flags".into(), Json::List(flags)));
        }
        if let Some(id) = reply.id() {
            fields.push(("handle".into(), Json::Text(id.to_string())));
        }
        Json::Object(fields)
    }

    fn failure(invalid: Invalid, field: Option<&'static str>) -> Json {
        let mut fields = vec![
            ("ok".into(), Json::Bool(false)),
            ("error".into(), Json::Text(invalid.to_string())),
        ];
        if let Some(field) = field {
            fields.push(("field".into(), Json::Text(field.into())));
        }
        Json::Object(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_reads_as_fixed_json_fields() {
        let h = Handle::from_raw(4_294_967_301);
        let root = |signal| {
            Event::Scroll(ScrollEvent {
                source: Source::Root,
                signal,
            })
        };
        let clip = |signal| Event::Clip(ClipEvent { clip: h, signal });
        let watch = |signal| Event::Watch(WatchEvent { watch: h, signal });
        let drag = |signal| Event::Drag(DragEvent { drag: h, signal });
        let gesture = |signal| {
            Event::Recognizer(RecognizerEvent {
                recognizer: h,
                signal,
            })
        };
        let s = "{\"area\":\"scroll\",\"signal\":";
        let c = "{\"area\":\"clip\",\"signal\":";
        let w = "{\"area\":\"watch\",\"signal\":";
        let d = "{\"area\":\"drag\",\"signal\":";
        let g = "{\"area\":\"gesture\",\"signal\":";
        let cases: Vec<(Event, String)> = vec![
            (
                root(Signal::Scroll),
                format!("{s}\"scroll\",\"source\":\"root\"}}"),
            ),
            (
                Event::Scroll(ScrollEvent {
                    source: Source::Nested(7),
                    signal: Signal::SetScroll(1.5),
                }),
                format!("{s}\"set_scroll\",\"source\":\"nested\",\"nested\":\"7\",\"value\":1.5}}"),
            ),
            (
                Event::Scroll(ScrollEvent {
                    source: Source::Snap,
                    signal: Signal::Virtual { dx: 1.0, dy: -2.0 },
                }),
                format!("{s}\"virtual\",\"source\":\"snap\",\"dx\":1,\"dy\":-2}}"),
            ),
            (
                root(Signal::Start {
                    id: Some(3),
                    data: UserData::Snap,
                }),
                format!("{s}\"start\",\"source\":\"root\",\"id\":3,\"data\":\"snap\"}}"),
            ),
            (
                root(Signal::Complete {
                    id: None,
                    data: UserData::Custom(u64::MAX),
                }),
                format!("{s}\"complete\",\"source\":\"root\",\"data\":\"18446744073709551615\"}}"),
            ),
            (
                root(Signal::Interrupted {
                    id: Some(4),
                    data: UserData::Empty,
                }),
                format!("{s}\"interrupted\",\"source\":\"root\",\"id\":4}}"),
            ),
            (
                root(Signal::ScrollEnd),
                format!("{s}\"scroll_end\",\"source\":\"root\"}}"),
            ),
            (
                root(Signal::Flags(Flags::STOPPED.with(Flags::SMOOTH, true))),
                format!("{s}\"flags\",\"source\":\"root\",\"flags\":[\"stopped\",\"smooth\"]}}"),
            ),
            (
                root(Signal::Overflow(true)),
                format!("{s}\"overflow\",\"source\":\"root\",\"value\":true}}"),
            ),
            (
                root(Signal::SnapStart {
                    index: 2,
                    value: 600.0,
                }),
                format!("{s}\"snap_start\",\"source\":\"root\",\"index\":2,\"value\":600}}"),
            ),
            (
                root(Signal::SnapComplete {
                    index: 2,
                    value: 600.0,
                }),
                format!("{s}\"snap_complete\",\"source\":\"root\",\"index\":2,\"value\":600}}"),
            ),
            (
                root(Signal::Shift(-3.0)),
                format!("{s}\"shift\",\"source\":\"root\",\"value\":-3}}"),
            ),
            (
                root(Signal::Stretch(0.25)),
                format!("{s}\"stretch\",\"source\":\"root\",\"value\":0.25}}"),
            ),
            (
                clip(ClipSignal::Began),
                format!("{c}\"began\",\"clip\":\"4294967301\"}}"),
            ),
            (
                clip(ClipSignal::Looped(2)),
                format!("{c}\"looped\",\"clip\":\"4294967301\",\"count\":2}}"),
            ),
            (
                clip(ClipSignal::Marker(9)),
                format!("{c}\"marker\",\"clip\":\"4294967301\",\"marker\":9}}"),
            ),
            (
                clip(ClipSignal::Paused),
                format!("{c}\"paused\",\"clip\":\"4294967301\"}}"),
            ),
            (
                clip(ClipSignal::Completed),
                format!("{c}\"completed\",\"clip\":\"4294967301\"}}"),
            ),
            (
                clip(ClipSignal::Cancelled),
                format!("{c}\"cancelled\",\"clip\":\"4294967301\"}}"),
            ),
            (
                watch(WatchSignal::Enter { backward: false }),
                format!("{w}\"enter\",\"watch\":\"4294967301\",\"backward\":false}}"),
            ),
            (
                watch(WatchSignal::Leave { backward: true }),
                format!("{w}\"leave\",\"watch\":\"4294967301\",\"backward\":true}}"),
            ),
            (
                watch(WatchSignal::Progress(0.5)),
                format!("{w}\"progress\",\"watch\":\"4294967301\",\"value\":0.5}}"),
            ),
            (
                watch(WatchSignal::SyncComplete),
                format!("{w}\"sync_complete\",\"watch\":\"4294967301\"}}"),
            ),
            (
                watch(WatchSignal::Done),
                format!("{w}\"done\",\"watch\":\"4294967301\"}}"),
            ),
            (
                drag(DragSignal::Grabbed),
                format!("{d}\"grabbed\",\"drag\":\"4294967301\"}}"),
            ),
            (
                drag(DragSignal::Moved([1.0, 2.0])),
                format!("{d}\"moved\",\"drag\":\"4294967301\",\"position\":[1,2]}}"),
            ),
            (
                drag(DragSignal::Snapped([3.0, 4.0])),
                format!("{d}\"snapped\",\"drag\":\"4294967301\",\"position\":[3,4]}}"),
            ),
            (
                drag(DragSignal::Released {
                    velocity: [0.5, -0.5],
                }),
                format!("{d}\"released\",\"drag\":\"4294967301\",\"velocity\":[0.5,-0.5]}}"),
            ),
            (
                drag(DragSignal::Settled([5.0, 6.0])),
                format!("{d}\"settled\",\"drag\":\"4294967301\",\"position\":[5,6]}}"),
            ),
            (
                gesture(RecognizerSignal::Tap([1.0, 1.0])),
                format!("{g}\"tap\",\"gesture\":\"4294967301\",\"point\":[1,1]}}"),
            ),
            (
                gesture(RecognizerSignal::DoubleTap([2.0, 2.0])),
                format!("{g}\"double_tap\",\"gesture\":\"4294967301\",\"point\":[2,2]}}"),
            ),
            (
                gesture(RecognizerSignal::LongPress([3.0, 3.0])),
                format!("{g}\"long_press\",\"gesture\":\"4294967301\",\"point\":[3,3]}}"),
            ),
            (
                gesture(RecognizerSignal::Swipe {
                    heading: Heading::Left,
                    velocity: [-2.0, 0.0],
                }),
                format!(
                    "{g}\"swipe\",\"gesture\":\"4294967301\",\"heading\":\"left\",\"velocity\":[-2,0]}}"
                ),
            ),
            (
                gesture(RecognizerSignal::Pinch {
                    scale: 1.5,
                    center: [10.0, 20.0],
                }),
                format!(
                    "{g}\"pinch\",\"gesture\":\"4294967301\",\"scale\":1.5,\"center\":[10,20]}}"
                ),
            ),
            (
                gesture(RecognizerSignal::Turn {
                    degrees: 45.0,
                    center: [10.0, 20.0],
                }),
                format!(
                    "{g}\"turn\",\"gesture\":\"4294967301\",\"degrees\":45,\"center\":[10,20]}}"
                ),
            ),
            (
                Event::Lost(12),
                "{\"area\":\"world\",\"signal\":\"lost\",\"count\":12}".into(),
            ),
        ];
        for (event, expected) in cases {
            assert_eq!(Remote::event(event).written(), expected, "{event:?}");
        }
        for heading in [
            (Heading::Right, "right"),
            (Heading::Up, "up"),
            (Heading::Down, "down"),
        ] {
            let event = gesture(RecognizerSignal::Swipe {
                heading: heading.0,
                velocity: [0.0, 0.0],
            });
            assert_eq!(
                Remote::event(event).get("heading"),
                Some(&Json::Text(heading.1.into()))
            );
        }
    }
}
