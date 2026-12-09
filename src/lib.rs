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

    use std::hint::black_box;

    use std::time::Instant;

    struct Dice {
        state: u64,
    }

    impl Dice {
        const SEED_ENV: &'static str = "RUANIM_FUZZ_SEED";
        const ROUNDS_ENV: &'static str = "RUANIM_FUZZ_ROUNDS";

        fn seed(basis: u64) -> Self {
            let extra = std::env::var(Self::SEED_ENV)
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            Self {
                state: basis ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03,
            }
        }

        fn fixed(state: u64) -> Self {
            Self { state }
        }

        fn rounds(basis: usize) -> usize {
            let basis = if cfg!(miri) {
                (basis / 50).max(1)
            } else {
                basis
            };
            match std::env::var(Self::ROUNDS_ENV) {
                Ok(value) => match value.strip_prefix("1/") {
                    Some(divisor) => basis / divisor.parse::<usize>().unwrap_or(1).max(1),
                    None => basis * value.parse::<usize>().unwrap_or(1).max(1),
                },
                Err(_) => basis,
            }
            .max(1)
        }

        fn next(&mut self) -> u64 {
            self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn unit(&mut self) -> f64 {
            (self.next() >> 11) as f64 / (1u64 << 53) as f64
        }

        fn below(&mut self, bound: u64) -> u64 {
            self.next() % bound
        }

        fn chance(&mut self, probability: f64) -> bool {
            self.unit() < probability
        }

        fn range(&mut self, low: f64, high: f64) -> f64 {
            low + (high - low) * self.unit()
        }

        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[self.below(items.len() as u64) as usize]
        }

        fn delta(&mut self) -> f64 {
            if self.chance(0.2) {
                self.pick(&[
                    0.0,
                    -0.0,
                    0.01,
                    -0.01,
                    1e6,
                    -1e6,
                    1e12,
                    -1e12,
                    1e308,
                    -1e308,
                    f64::MIN_POSITIVE,
                ])
            } else {
                self.range(-400.0, 400.0)
            }
        }

        fn size(&mut self) -> f64 {
            self.pick(&[0.0, 1.0, 600.0, 1000.0, 1e6])
        }

        fn layer(&mut self, id: u64) -> Layer {
            let client_width = self.range(1.0, 1500.0);
            let client_height = self.range(1.0, 1500.0);
            let scroll_width = client_width + self.size();
            let scroll_height = client_height + self.size();
            Layer {
                id,
                bits: (self.next() as u16) & 0x3FF,
                scroll_width,
                scroll_height,
                client_width,
                client_height,
                scroll_left: self.range(0.0, scroll_width - client_width),
                scroll_top: self.range(0.0, scroll_height - client_height),
            }
        }

        fn json(&mut self, handles: &[String], depth: u32) -> Json {
            const WORDS: [&str; 6] = [
                "start",
                "end",
                "outQuad",
                "vector",
                "x\"\\\u{1}\u{e9}\u{1F600}",
                "lane",
            ];
            const NUMBERS: [f64; 8] =
                [0.0, -1.0, 1.5, 1e300, -0.0, 5e-324, 4_294_967_296.0, 1000.0];
            let choices = if depth == 0 { 5 } else { 7 };
            match self.below(choices) {
                0 => Json::Null,
                1 => Json::Bool(self.chance(0.5)),
                2 => Json::Number(self.pick(&NUMBERS)),
                3 if !handles.is_empty() && self.chance(0.5) => {
                    Json::Text(handles[self.below(handles.len() as u64) as usize].clone())
                }
                3 => Json::Text(self.pick(&WORDS).into()),
                4 => Json::Number(self.range(-1e4, 1e4)),
                5 => {
                    let mut items = Vec::new();
                    for _ in 0..self.below(4) {
                        items.push(self.json(handles, depth - 1));
                    }
                    Json::List(items)
                }
                _ => {
                    let mut fields = Vec::new();
                    for _ in 0..self.below(4) {
                        let key = self.pick(&WORDS).to_owned();
                        fields.push((key, self.json(handles, depth - 1)));
                    }
                    Json::Object(fields)
                }
            }
        }
    }

    struct Rig {
        world: World,
        now: f64,
    }

    impl Rig {
        const FRAME: f64 = 1000.0 / 60.0;
        const QUIET_LIMIT: usize = 6000;

        fn quiet_limit(options: &Options) -> usize {
            const WIDEST: f64 = 713.0;
            if !options.infinite {
                return Self::QUIET_LIMIT;
            }
            let slowest = options.motion.lerp.map_or(options.sync_touch_lerp, |lerp| {
                lerp.min(options.sync_touch_lerp)
            });
            Self::QUIET_LIMIT + (WIDEST / slowest).ceil() as usize
        }

        fn new(options: Options) -> Self {
            Self::sized(options, Dimensions::new(800.0, 1000.0, 800.0, 11000.0))
        }

        fn sized(options: Options, dimensions: Dimensions) -> Self {
            let mut world = World::new(options, dimensions, 0.0).expect("gültige Optionen");
            world.drain().for_each(drop);
            Self { world, now: 0.0 }
        }

        fn send<'a>(&mut self, command: impl Into<Command<'a>>) -> Reply {
            self.world.dispatch(command)
        }

        fn wheel(&mut self, dy: f64) -> Reply {
            self.send(ScrollCommand::Input(Input::wheel(0.0, dy), &[]))
        }

        fn root(&self) -> &Engine {
            self.world.root()
        }

        fn events(&mut self) -> Vec<ScrollEvent> {
            self.world.drain().filter_map(Event::scroll).collect()
        }

        fn frames(&mut self, count: usize) -> Vec<ScrollEvent> {
            let mut events = Vec::new();
            for _ in 0..count {
                self.now += Self::FRAME;
                self.world.dispatch(Command::Frame(self.now));
                events.extend(self.world.drain().filter_map(Event::scroll));
            }
            events
        }

        fn quiet(&mut self) -> Vec<ScrollEvent> {
            let mut events = Vec::new();
            for _ in 0..Self::QUIET_LIMIT {
                events.extend(self.frames(1));
                if !self.world.needs_frame() {
                    return events;
                }
            }
            panic!(
                "World kommt nach {} Frames nicht zur Ruhe",
                Self::QUIET_LIMIT
            );
        }

        fn has(events: &[ScrollEvent], signal: Signal) -> bool {
            events.iter().any(|event| event.signal == signal)
        }
    }

    fn carousel(id: u64) -> Layer {
        Layer {
            id,
            bits: Layer::OVERFLOW_X | Layer::OVERSCROLL_AUTO_X | Layer::OVERSCROLL_AUTO_Y,
            scroll_width: 3000.0,
            scroll_height: 400.0,
            client_width: 1000.0,
            client_height: 400.0,
            scroll_left: 0.0,
            scroll_top: 0.0,
        }
    }

    fn panel(id: u64, scroll_top: f64, bits: u16) -> Layer {
        Layer {
            id,
            bits: Layer::OVERFLOW_Y | bits,
            scroll_width: 500.0,
            scroll_height: 2000.0,
            client_width: 500.0,
            client_height: 500.0,
            scroll_left: 0.0,
            scroll_top,
        }
    }

    struct Edgewise {
        rig: Rig,
        seen: Vec<f64>,
    }

    impl Edgewise {
        const LIMIT: f64 = 10_000.0;

        fn options() -> Options {
            Options {
                rubber: Rubber::new(0.5, 100.0),
                sync_touch: true,
                pixel: 0.0,
                ..Options::default()
            }
        }

        fn new(options: Options, at: f64) -> Self {
            let mut rig = Rig::new(options);
            rig.send(ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(at),
                Request {
                    immediate: true,
                    ..Request::default()
                },
            ));
            rig.quiet();
            Self {
                rig,
                seen: Vec::new(),
            }
        }

        fn note(&mut self, events: Vec<ScrollEvent>) {
            for event in events {
                if let Signal::Stretch(stretch) = event.signal {
                    assert_ne!(Some(&stretch), self.seen.last(), "nur bei Änderung");
                    self.seen.push(stretch);
                }
            }
        }

        fn stretch(&mut self) -> f64 {
            let events = self.rig.events();
            self.note(events);
            let stretch = self.rig.root().stretch();
            assert_eq!(self.seen.last().copied().unwrap_or(0.0), stretch);
            stretch
        }

        fn wheel(&mut self, dy: f64) -> f64 {
            self.rig.wheel(dy);
            self.stretch()
        }

        fn touch(&mut self, input: Input) -> f64 {
            self.rig.send(ScrollCommand::Input(input, &[]));
            self.stretch()
        }

        fn finger(&mut self, y: f64) -> f64 {
            self.touch(Input::TouchMove {
                x: 0.0,
                y,
                cancelable: true,
            })
        }

        fn frame(&mut self) -> f64 {
            let events = self.rig.frames(1);
            self.note(events);
            self.stretch()
        }

        fn settle(&mut self) -> Vec<(f64, f64)> {
            let mut path = Vec::new();
            while self.rig.world.needs_frame() {
                let stretch = self.frame();
                path.push((self.rig.root().animated(), stretch));
                assert!(path.len() < Rig::QUIET_LIMIT, "keine Ruhe");
            }
            path
        }
    }

    #[test]
    fn every_area_is_a_public_module_and_the_prelude_drives_a_world() {
        use crate::prelude::{Command, Event, Remote, ScrollCommand, World};

        let page = crate::scroll::Dimensions::new(800.0, 600.0, 800.0, 3000.0);
        let mut world = World::new(crate::scroll::Options::default(), page, 0.0).unwrap();
        let goal = crate::scroll::Target::Value(500.0);
        let request = crate::scroll::Request::default();
        world.dispatch(ScrollCommand::ScrollTo(
            crate::scroll::Scope::Root,
            goal,
            request,
        ));
        let mut time = 0.0;
        while world.needs_frame() && time < 5000.0 {
            world.dispatch(Command::Frame(time));
            time += 1000.0 / 60.0;
        }
        assert_eq!(world.root().scroll(), 500.0);
        let _events: Vec<Event> = world.drain().collect();
        let mut remote = Remote;
        let _ = &mut remote;
        let _ = crate::base::Easing::Linear;
        let _: Option<crate::tween::Stagger> = None;
        let _: Option<crate::drag::Contact> = None;
        let _: Option<crate::form::Form> = None;
        let _: Option<crate::prelude::Reply> = None;
        let _: Option<crate::prelude::Handle> = None;
    }

    #[test]
    fn a_resize_under_a_pulling_finger_keeps_the_rubber_in_hand() {
        for (at, from, to, height) in [
            (0.0, 100.0, 160.0, 940.0),
            (Edgewise::LIMIT, 500.0, 440.0, 1060.0),
            (0.0, 100.0, 160.0, 1060.0),
        ] {
            let mut edge = Edgewise::new(Edgewise::options(), at);
            edge.touch(Input::TouchStart { x: 0.0, y: from });
            let mut pulled = 0.0;
            for step in 1..=6 {
                pulled = edge.finger(from + (to - from) * f64::from(step) / 6.0);
            }
            assert_ne!(pulled, 0.0);
            edge.rig.send(ScrollCommand::Resize(
                Scope::Root,
                Dimensions::new(800.0, height, 800.0, 11000.0),
            ));
            let kept = edge.stretch();
            assert_eq!(kept, pulled, "{at} {height}: Griff verloren");
            let further = edge.finger(to + (to - from) / 6.0);
            assert!(
                further.abs() > kept.abs(),
                "{at} {height}: {kept} -> {further}"
            );
            edge.touch(Input::TouchEnd);
            edge.settle();
            assert_eq!(edge.rig.root().stretch(), 0.0);
        }
    }

    #[test]
    fn without_rubber_the_end_stays_hard() {
        let mut edge = Edgewise::new(
            Options {
                rubber: None,
                ..Edgewise::options()
            },
            9900.0,
        );
        edge.wheel(1000.0);
        edge.settle();
        edge.wheel(500.0);
        edge.touch(Input::TouchStart { x: 0.0, y: 500.0 });
        edge.finger(100.0);
        edge.touch(Input::TouchEnd);
        edge.settle();
        assert!(edge.seen.is_empty());
        assert_eq!(edge.rig.root().animated(), Edgewise::LIMIT);
        assert!(Options::default().rubber.is_none());
    }

    #[test]
    fn a_flight_into_the_end_carries_its_speed_into_the_rubber() {
        let peak = |start: f64, dy: f64| {
            let mut edge = Edgewise::new(Edgewise::options(), start);
            assert_eq!(edge.wheel(dy), 0.0, "erst an der Grenze");
            let path = edge.settle();
            let end = if dy > 0.0 { Edgewise::LIMIT } else { 0.0 };
            for (animated, stretch) in &path {
                assert!((0.0..=Edgewise::LIMIT).contains(animated));
                assert!(*stretch == 0.0 || *animated == end, "{animated} {stretch}");
                assert!(*stretch * dy >= 0.0 && stretch.abs() <= 100.0, "{stretch}");
            }
            assert_eq!(path.last(), Some(&(end, 0.0)), "Landung exakt");
            assert_eq!(edge.rig.root().target(), end);
            assert_eq!(edge.rig.root().scrolling(), Scrolling::Idle);
            path.iter().map(|(_, s)| s.abs()).fold(0.0, f64::max)
        };
        let soft = peak(9900.0, 150.0);
        let hard = peak(9900.0, 600.0);
        assert!(soft > 1.0 && hard > soft * 1.5, "{soft} {hard}");
        assert!((peak(100.0, -600.0) - hard).abs() < 1e-6);
    }

    #[test]
    fn a_wheel_against_the_end_pushes_and_springs_back() {
        let mut edge = Edgewise::new(Edgewise::options(), Edgewise::LIMIT);
        assert_eq!(edge.wheel(60.0), 30.0);
        assert_eq!(edge.wheel(60.0), 60.0);
        assert_eq!(edge.wheel(1e6), 100.0, "Obergrenze");
        let path = edge.settle();
        assert!(path.windows(2).all(|pair| pair[1].1 <= pair[0].1));
        assert_eq!(path.last(), Some(&(Edgewise::LIMIT, 0.0)));
        let mut edge = Edgewise::new(Edgewise::options(), 0.0);
        assert_eq!(edge.wheel(-60.0), -30.0);
        edge.settle();
        assert_eq!(edge.stretch(), 0.0);
    }

    #[test]
    fn a_finger_reverses_out_of_the_rubber_exactly() {
        let mut edge = Edgewise::new(Edgewise::options(), 0.0);
        edge.touch(Input::TouchStart { x: 0.0, y: 500.0 });
        assert_eq!(edge.finger(600.0), -50.0);
        edge.frame();
        assert_eq!(edge.stretch(), -50.0, "gehalten federt nichts");
        assert!(!edge.rig.world.needs_frame() || edge.rig.root().is_smooth());
        assert_eq!(edge.finger(560.0), -30.0);
        assert_eq!(edge.rig.root().target(), 0.0);
        assert_eq!(edge.finger(450.0), 0.0);
        assert_eq!(edge.rig.root().target(), 50.0, "Rest scrollt");
        edge.frame();
        assert_eq!(edge.finger(600.0), -50.0);
        assert_eq!(edge.rig.root().target(), 0.0);
        let held = edge.stretch();
        edge.touch(Input::TouchEnd);
        let path = edge.settle();
        assert!(
            path.iter().all(|(_, s)| (held..=0.0).contains(s)),
            "{path:?}"
        );
        assert_eq!(path.last(), Some(&(0.0, 0.0)));
    }

    #[test]
    fn a_finger_catches_the_spring_without_a_jump() {
        let mut edge = Edgewise::new(Edgewise::options(), 0.0);
        edge.touch(Input::TouchStart { x: 0.0, y: 500.0 });
        edge.finger(640.0);
        edge.touch(Input::TouchEnd);
        for _ in 0..6 {
            edge.frame();
        }
        let caught = edge.stretch();
        assert!(caught < -1.0 && caught > -70.0, "{caught}");
        edge.touch(Input::TouchStart { x: 0.0, y: 300.0 });
        for _ in 0..30 {
            assert_eq!(edge.frame(), caught);
        }
        assert!((edge.finger(310.0) - (caught - 5.0)).abs() < 1e-9);
        edge.rig.wheel(0.0);
        edge.wheel(-1.0);
        edge.settle();
        assert_eq!(edge.stretch(), 0.0, "das Rad löst einen vergessenen Griff");
    }

    #[test]
    fn a_wheel_back_inwards_drops_the_aim() {
        let mut edge = Edgewise::new(Edgewise::options(), 9900.0);
        edge.wheel(600.0);
        edge.frame();
        edge.wheel(-300.0);
        let path = edge.settle();
        assert_eq!(path.last(), Some(&(9700.0, 0.0)));
        assert!(edge.seen.is_empty());
        let mut edge = Edgewise::new(Edgewise::options(), 9900.0);
        edge.wheel(300.0);
        edge.frame();
        edge.wheel(300.0);
        let path = edge.settle();
        assert_eq!(path.last(), Some(&(Edgewise::LIMIT, 0.0)));
        assert!(!edge.seen.is_empty(), "weiteres Drehen hält das Ziel");
        let mut edge = Edgewise::new(Edgewise::options(), 9900.0);
        edge.wheel(300.0);
        edge.rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::End,
            Request::default(),
        ));
        edge.settle();
        assert!(edge.seen.is_empty(), "Programme federn nicht");
        assert_eq!(edge.rig.root().animated(), Edgewise::LIMIT);
    }

    #[test]
    fn rubber_rests_where_the_end_may_not_give() {
        for (options, dimensions) in [
            (
                Options {
                    infinite: true,
                    ..Edgewise::options()
                },
                Dimensions::new(800.0, 1000.0, 800.0, 11_000.0),
            ),
            (
                Edgewise::options(),
                Dimensions::new(800.0, 1000.0, 800.0, 1000.0),
            ),
        ] {
            let mut rig = Rig::sized(options, dimensions);
            rig.wheel(-400.0);
            rig.quiet();
            assert_eq!(rig.root().stretch(), 0.0);
        }
        let mut edge = Edgewise::new(Edgewise::options(), 0.0);
        edge.rig.send(ScrollCommand::ReducedMotion(true));
        assert_eq!(edge.wheel(-400.0), 0.0);
        edge.rig.send(ScrollCommand::ReducedMotion(false));
        for command in [
            ScrollCommand::ReducedMotion(true),
            ScrollCommand::Reset(Scope::Root),
            ScrollCommand::Stop(Scope::Root),
            ScrollCommand::Resize(Scope::Root, Dimensions::new(800.0, 1000.0, 800.0, 9000.0)),
        ] {
            edge.rig.send(ScrollCommand::ReducedMotion(false));
            edge.rig.send(ScrollCommand::Start(Scope::Root));
            assert!(edge.wheel(-80.0) < 0.0);
            let name = command.name();
            edge.rig.send(command);
            assert_eq!(edge.stretch(), 0.0, "{name}");
        }
    }

    #[test]
    fn the_rubber_peak_is_alike_at_every_frame_rate() {
        let peaks = [60.0, 120.0, 144.0].map(|hertz| {
            let mut edge = Edgewise::new(Edgewise::options(), 9900.0);
            edge.wheel(600.0);
            let mut peak: f64 = 0.0;
            while edge.rig.world.needs_frame() {
                edge.rig.now += 1000.0 / hertz;
                edge.rig.world.dispatch(Command::Frame(edge.rig.now));
                let events = edge.rig.events();
                edge.note(events);
                peak = peak.max(edge.stretch());
            }
            peak
        });
        for peak in peaks {
            assert!((peak - peaks[0]).abs() <= peaks[0] * 0.15, "{peaks:?}");
        }
    }

    #[test]
    fn taking_the_rubber_away_leaves_no_flight_past_the_end() {
        for kind in 0..3 {
            let mut edge = Edgewise::new(Edgewise::options(), 9900.0);
            edge.wheel(900.0);
            edge.frame();
            match kind {
                0 => {
                    edge.rig.send(ScrollCommand::ReducedMotion(true));
                }
                1 => {
                    edge.rig.send(ScrollCommand::Input(
                        Input::TouchStart { x: 0.0, y: 500.0 },
                        &[],
                    ));
                }
                _ => {
                    edge.rig.send(ScrollCommand::ScrollTo(
                        Scope::Root,
                        Target::End,
                        Request::default(),
                    ));
                }
            }
            for (animated, _) in edge.settle() {
                assert!(animated <= Edgewise::LIMIT, "{kind}: {animated}");
            }
        }
    }

    #[test]
    fn fuzz_rubber_stays_bounded_and_comes_home() {
        let mut seen = [0usize; 3];
        for round in 0..Dice::rounds(150) {
            let mut dice = Dice::seed(0x57 + round as u64 * 0x1_0001);
            let reach = dice.pick(&[0.0, 1.0, 100.0, Rubber::WIDEST]);
            let mut options = Options::new(Axis::Vertical);
            options.rubber = Rubber::new(dice.pick(&[0.0, 0.2, 1.0]), reach);
            options.sync_touch = dice.chance(0.7);
            options.inertia = dice.pick(&[Inertia::Lenis, Inertia::Timed]);
            options.contained = dice.chance(0.3);
            options.pixel = dice.pick(&[0.0, 1.0, 0.5]);
            options.glide = dice.pick(&[0.0, 1.0]);
            options.motion = dice.pick(&[
                Motion::damped(0.1),
                Motion::damped(1.0),
                Motion::timed(0.4, Easing::Lenis),
            ]);
            let height = dice.pick(&[1000.0, 1001.0, 1600.0, 11_000.0]);
            let mut rig = Rig::sized(options, Dimensions::new(800.0, 1000.0, 800.0, height));
            for step in 0..300u32 {
                let limit = rig.root().limit().max(0.0);
                match dice.below(16) {
                    0..=3 => {
                        rig.wheel(dice.delta());
                    }
                    4 => {
                        rig.send(ScrollCommand::Input(
                            Input::TouchStart {
                                x: 0.0,
                                y: dice.range(0.0, 900.0),
                            },
                            &[],
                        ));
                    }
                    5..=6 => {
                        rig.send(ScrollCommand::Input(
                            Input::TouchMove {
                                x: 0.0,
                                y: dice.range(-900.0, 900.0),
                                cancelable: dice.chance(0.8),
                            },
                            &[],
                        ));
                    }
                    7 => {
                        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
                    }
                    8 => {
                        rig.send(ScrollCommand::ScrollTo(
                            Scope::Root,
                            Target::Value(dice.range(-500.0, 12_000.0)),
                            Request {
                                immediate: dice.chance(0.3),
                                ..Request::default()
                            },
                        ));
                    }
                    9 if dice.chance(0.2) => {
                        let command = dice.pick(&[
                            ScrollCommand::Reset(Scope::Root),
                            ScrollCommand::Stop(Scope::Root),
                            ScrollCommand::Start(Scope::Root),
                            ScrollCommand::ReducedMotion(true),
                            ScrollCommand::ReducedMotion(false),
                            ScrollCommand::Resize(
                                Scope::Root,
                                Dimensions::new(800.0, 1000.0, 800.0, 1200.0),
                            ),
                        ]);
                        rig.send(command);
                    }
                    _ => {
                        rig.now += dice.pick(&[0.0, 1.0, Rig::FRAME, Rig::FRAME, 33.0, 1e5]);
                        rig.send(Command::Frame(rig.now));
                    }
                }
                let context = format!("Runde {round}, Schritt {step}");
                let engine = rig.root();
                let stretch = engine.stretch();
                assert!(
                    stretch.is_finite() && stretch.abs() <= reach,
                    "{context}: {stretch}"
                );
                let ceiling = limit.max(engine.limit().max(0.0));
                assert!(
                    (-1e-6..=ceiling + 1e-6).contains(&engine.animated()),
                    "{context}: {} {engine:?}",
                    engine.animated()
                );
                if stretch > 0.0 {
                    seen[0] += 1;
                }
                if stretch < 0.0 {
                    seen[1] += 1;
                }
            }
            rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
            rig.quiet();
            if rig.root().stretch() == 0.0 {
                seen[2] += 1;
            }
            assert_eq!(rig.root().stretch(), 0.0, "Runde {round}: kommt nicht heim");
        }
        if !cfg!(miri) {
            assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
        }
    }

    #[test]
    fn wheel_scrolls_smoothly_to_target() {
        let mut rig = Rig::new(Options::default());
        assert!(rig.wheel(100.0).contains(Reply::PREVENT));
        assert_eq!(rig.root().target(), 100.0);
        rig.frames(2);
        let animated = rig.root().animated();
        assert!(animated > 0.0 && animated < 100.0);
        assert!(rig.root().is_smooth());
        let events = rig.quiet();
        assert_eq!(rig.root().animated(), 100.0);
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        assert!(Rig::has(&events, Signal::ScrollEnd));
        assert!(Rig::has(&events, Signal::SetScroll(100.0)));
    }

    #[test]
    fn wheel_clamps_at_limit() {
        let mut rig = Rig::new(Options::default());
        rig.wheel(50_000.0);
        assert_eq!(rig.root().target(), 10_000.0);
        rig.wheel(-80_000.0);
        assert_eq!(rig.root().target(), 0.0);
    }

    #[test]
    fn wheel_line_and_page_modes_scale() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Input(
            Input::Wheel {
                dx: 0.0,
                dy: 3.0,
                mode: DeltaMode::Line,
                ctrl: false,
            },
            &[],
        ));
        assert!((rig.root().target() - 50.0).abs() < 1e-9);
        rig.send(ScrollCommand::Input(
            Input::Wheel {
                dx: 0.0,
                dy: 1.0,
                mode: DeltaMode::Page,
                ctrl: false,
            },
            &[],
        ));
        assert!((rig.root().target() - 1050.0).abs() < 1e-9);
    }

    #[test]
    fn ctrl_wheel_keeps_zoom() {
        let mut rig = Rig::new(Options::default());
        let reply = rig.send(ScrollCommand::Input(
            Input::Wheel {
                dx: 0.0,
                dy: 100.0,
                mode: DeltaMode::Pixel,
                ctrl: true,
            },
            &[],
        ));
        assert_eq!(reply, Reply::NONE);
        assert_eq!(rig.root().target(), 0.0);
    }

    #[test]
    fn horizontal_reads_dominant_axis() {
        let mut rig = Rig::sized(
            Options::new(Axis::Horizontal),
            Dimensions::new(1000.0, 800.0, 5000.0, 800.0),
        );
        rig.send(ScrollCommand::Input(Input::wheel(120.0, 10.0), &[]));
        assert_eq!(rig.root().target(), 120.0);
        rig.send(ScrollCommand::Input(Input::wheel(5.0, 60.0), &[]));
        assert_eq!(rig.root().target(), 180.0);
    }

    #[test]
    fn stop_blocks_gestures_and_start_releases() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Stop(Scope::Root));
        assert!(rig.root().is_stopped());
        assert_eq!(rig.wheel(100.0), Reply::PREVENT);
        assert_eq!(rig.root().target(), 0.0);
        rig.send(ScrollCommand::Start(Scope::Root));
        rig.wheel(100.0);
        assert_eq!(rig.root().target(), 100.0);
    }

    #[test]
    fn the_viewport_follows_the_root_until_the_host_names_a_window() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Resize(
            Scope::Root,
            Dimensions::new(640.0, 480.0, 640.0, 4000.0),
        ));
        assert_eq!(rig.world.viewport(), (640.0, 480.0));
        rig.send(ScrollCommand::Viewport(1280.0, 720.0));
        rig.send(ScrollCommand::Resize(
            Scope::Root,
            Dimensions::new(300.0, 200.0, 300.0, 4000.0),
        ));
        assert_eq!(rig.world.viewport(), (1280.0, 720.0), "eigenes Fenster");
    }

    #[test]
    fn anchor_go_is_rejected_while_anchors_are_off() {
        let mut rig = Rig::new(Options::default());
        assert_eq!(
            rig.send(ScrollCommand::Anchor(Target::Value(300.0))),
            Reply::REJECTED
        );
        assert!(!rig.world.needs_frame());
        let mut rig = Rig::new(Options {
            anchors: Some(Request::default()),
            ..Options::default()
        });
        assert_eq!(
            rig.send(ScrollCommand::Anchor(Target::Value(300.0))),
            Reply::NONE
        );
        assert!(rig.world.needs_frame());
    }

    #[test]
    fn every_scroll_flight_reports_one_end_even_when_replaced_or_stopped() {
        let ends = |events: &[ScrollEvent], id: u32| {
            events
                .iter()
                .filter(|event| match event.signal {
                    Signal::Complete { id: Some(seen), .. }
                    | Signal::Interrupted { id: Some(seen), .. } => seen == id,
                    _ => false,
                })
                .count()
        };
        let to = |value: f64, id: u32| {
            ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(value),
                Request {
                    id: Some(id),
                    ..Request::default()
                },
            )
        };
        let mut rig = Rig::new(Options::default());
        rig.send(to(300.0, 1));
        let mut events = rig.frames(3);
        rig.send(to(600.0, 2));
        events.extend(rig.events());
        let interrupted = events.iter().position(|event| {
            event.signal
                == Signal::Interrupted {
                    id: Some(1),
                    data: UserData::Empty,
                }
        });
        let started = events.iter().position(|event| {
            event.signal
                == Signal::Start {
                    id: Some(2),
                    data: UserData::Empty,
                }
        });
        assert!(interrupted.is_some() && interrupted < started, "{events:?}");
        events.extend(rig.quiet());
        assert_eq!(ends(&events, 1), 1);
        assert_eq!(ends(&events, 2), 1);
        assert!(Rig::has(
            &events,
            Signal::Complete {
                id: Some(2),
                data: UserData::Empty
            }
        ));

        rig.send(to(100.0, 3));
        let mut events = rig.frames(2);
        rig.send(ScrollCommand::Stop(Scope::Root));
        events.extend(rig.events());
        rig.send(ScrollCommand::Start(Scope::Root));
        events.extend(rig.quiet());
        assert_eq!(ends(&events, 3), 1, "{events:?}");

        rig.send(to(400.0, 4));
        let mut events = rig.frames(2);
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(0.0),
            Request {
                id: Some(5),
                immediate: true,
                ..Request::default()
            },
        ));
        events.extend(rig.quiet());
        assert_eq!(ends(&events, 4), 1, "{events:?}");
        assert_eq!(ends(&events, 5), 1);
    }

    #[test]
    fn locked_scroll_to_ignores_next_until_forced() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(500.0),
            Request {
                lock: true,
                ..Request::default()
            },
        ));
        assert!(rig.root().is_locked());
        assert_eq!(rig.wheel(100.0), Reply::PREVENT);
        rig.frames(1);
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(900.0),
            Request {
                id: Some(1),
                ..Request::default()
            },
        ));
        let events = rig.events();
        assert!(!Rig::has(
            &events,
            Signal::Start {
                id: Some(1),
                data: UserData::Empty
            }
        ));
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(900.0),
            Request {
                id: Some(2),
                force: true,
                ..Request::default()
            },
        ));
        let events = rig.quiet();
        assert!(Rig::has(
            &events,
            Signal::Complete {
                id: Some(2),
                data: UserData::Empty
            }
        ));
        assert_eq!(rig.root().animated(), 900.0);
        assert!(!rig.root().is_locked());
    }

    #[test]
    fn manual_lock_blocks_gestures_not_scroll_to() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Lock(Scope::Root));
        assert_eq!(rig.wheel(100.0), Reply::PREVENT);
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::End,
            Request::default(),
        ));
        rig.quiet();
        assert_eq!(rig.root().animated(), 10_000.0);
        rig.send(ScrollCommand::Unlock(Scope::Root));
        rig.wheel(-100.0);
        assert_eq!(rig.root().target(), 9_900.0);
    }

    #[test]
    fn native_scroll_settles_after_delay() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::NativeScroll(Scope::Root, 40.0));
        assert_eq!(rig.root().scrolling(), Scrolling::Native);
        assert_eq!(rig.root().velocity(), 40.0);
        rig.frames(20);
        assert_eq!(rig.root().scrolling(), Scrolling::Native);
        rig.frames(8);
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        assert_eq!(rig.root().velocity(), 0.0);
    }

    #[test]
    fn native_echo_after_completion_is_ignored() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(10.0),
            Request {
                immediate: true,
                ..Request::default()
            },
        ));
        rig.send(ScrollCommand::NativeScroll(Scope::Root, 10.0));
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        rig.frames(1);
        rig.send(ScrollCommand::NativeScroll(Scope::Root, 30.0));
        assert_eq!(rig.root().scrolling(), Scrolling::Native);
    }

    #[test]
    fn same_target_completes_at_once() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Start,
            Request {
                id: Some(7),
                ..Request::default()
            },
        ));
        let signals: Vec<Signal> = rig.events().into_iter().map(|event| event.signal).collect();
        assert_eq!(
            signals,
            vec![
                Signal::Start {
                    id: Some(7),
                    data: UserData::Empty
                },
                Signal::Complete {
                    id: Some(7),
                    data: UserData::Empty
                }
            ]
        );
    }

    #[test]
    fn timed_scroll_to_finishes_on_duration() {
        let mut rig = Rig::new(Options::default());
        rig.send(Command::Frame(1.0));
        rig.now = 1.0;
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(600.0),
            Request {
                motion: Motion::timed(1.0, Easing::Linear),
                ..Request::default()
            },
        ));
        rig.frames(30);
        assert!((rig.root().animated() - 300.0).abs() < 1.0);
        rig.frames(31);
        assert_eq!(rig.root().animated(), 600.0);
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
    }

    #[test]
    fn element_target_uses_margin_padding_and_offset() {
        let mut rig = Rig::new(Options::default());
        let element = Element {
            position: 500.0,
            margin: 20.0,
            padding: 30.0,
            wrapper: 999.0,
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Element(element),
            Request {
                offset: 10.0,
                immediate: true,
                ..Request::default()
            },
        ));
        assert_eq!(rig.root().animated(), 460.0);
        let mut contained = Rig::new(Options {
            contained: true,
            ..Options::default()
        });
        let element = Element {
            wrapper: 100.0,
            ..element
        };
        contained.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Element(element),
            Request {
                offset: 10.0,
                immediate: true,
                ..Request::default()
            },
        ));
        assert_eq!(contained.root().animated(), 360.0);
    }

    #[test]
    fn target_keywords_and_anchor_fallbacks() {
        assert_eq!(Target::keyword("bottom"), Some(Target::End));
        assert_eq!(Target::keyword("#"), Some(Target::Start));
        assert_eq!(Target::anchor("#top", None), Some(Target::Start));
        assert_eq!(Target::anchor("#missing", None), None);
        let element = Element {
            position: 5.0,
            ..Element::default()
        };
        assert_eq!(
            Target::anchor("#here", Some(element)),
            Some(Target::Element(element))
        );
    }

    #[test]
    fn infinite_wraps_scroll_value() {
        let mut rig = Rig::new(Options {
            infinite: true,
            ..Options::default()
        });
        rig.wheel(-250.0);
        rig.quiet();
        assert_eq!(rig.root().scroll(), 9_750.0);
    }

    #[test]
    fn infinite_without_limit_stays_finite() {
        let mut rig = Rig::sized(
            Options {
                infinite: true,
                ..Options::default()
            },
            Dimensions::new(800.0, 1000.0, 800.0, 1000.0),
        );
        rig.wheel(120.0);
        rig.quiet();
        assert!(rig.root().scroll().is_finite());
    }

    #[test]
    fn sync_touch_follows_finger_and_tap_stops() {
        let mut rig = Rig::new(Options {
            sync_touch: true,
            pixel: 0.0,
            ..Options::default()
        });
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: 500.0 },
            &[],
        ));
        assert!(rig.root().is_touching());
        rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 0.0,
                y: 400.0,
                cancelable: true,
            },
            &[],
        ));
        assert_eq!(rig.root().target(), 100.0);
        rig.frames(2);
        let expected = Maths::damp(0.0, 100.0, 60.0, 1.0 / 60.0);
        assert!((rig.root().animated() - expected).abs() < 1e-9);
        rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 0.0,
                y: 300.0,
                cancelable: true,
            },
            &[],
        ));
        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
        assert!(rig.root().target() > 200.0);
        rig.frames(3);
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: 300.0 },
            &[],
        ));
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        assert_eq!(rig.root().target(), rig.root().animated());
    }

    #[test]
    fn native_touch_marks_native_scrolling() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: 500.0 },
            &[],
        ));
        let reply = rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 0.0,
                y: 450.0,
                cancelable: true,
            },
            &[],
        ));
        assert_eq!(reply, Reply::STOP);
        assert_eq!(rig.root().scrolling(), Scrolling::Native);
        rig.quiet();
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
    }

    #[test]
    fn reduced_motion_jumps_programmatic_and_tracks_wheel() {
        let mut rig = Rig::new(Options {
            pixel: 0.0,
            ..Options::default()
        });
        rig.send(ScrollCommand::ReducedMotion(true));
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(700.0),
            Request::default(),
        ));
        assert_eq!(rig.root().animated(), 700.0);
        rig.wheel(100.0);
        assert_eq!(rig.root().target(), 800.0);
        rig.frames(2);
        let expected = Maths::damp(700.0, 800.0, 60.0, 1.0 / 60.0);
        assert!((rig.root().animated() - expected).abs() < 1e-9);
        rig.quiet();
        assert_eq!(rig.root().animated(), 800.0);
    }

    #[test]
    fn auto_raf_resyncs_after_idle_gap() {
        let mut rig = Rig::new(Options {
            auto_raf: true,
            pixel: 0.0,
            ..Options::default()
        });
        rig.send(Command::Frame(10.0));
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(100.0),
            Request::default(),
        ));
        rig.send(Command::Frame(50_000.0));
        let expected = Maths::damp(0.0, 100.0, 6.0, 1.0 / 60.0);
        assert!((rig.root().animated() - expected).abs() < 1e-9);
    }

    #[test]
    fn the_standard_follows_the_lenis_curve() {
        let ride = |pixel: f64| {
            let mut rig = Rig::new(Options {
                pixel,
                ..Options::default()
            });
            rig.send(Command::Frame(0.0));
            rig.wheel(180.0);
            let mut at = 0.0;
            let mut steps = Vec::new();
            for _ in 0..24 {
                rig.frames(1);
                let next = rig.root().animated();
                steps.push(next - at);
                at = next;
            }
            steps
        };
        let smooth = ride(Options::default().pixel);
        let mut value = 0.0;
        for step in &smooth {
            let expected = Maths::damp(value, 180.0, 6.0, Rig::FRAME * 0.001) - value;
            assert!(
                (step - expected).abs() < 1e-9,
                "Schritt {step} statt {expected}"
            );
            value += step;
        }
        assert!(smooth.windows(2).all(|pair| pair[1] < pair[0]));
        let grid = ride(1.0);
        assert!(
            grid.windows(2).any(|pair| pair[1] == pair[0]),
            "Gegenprobe: das Raster hält die Geschwindigkeit"
        );
    }

    #[test]
    fn an_idle_gap_does_not_jump_the_next_gesture() {
        let mut rig = Rig::new(Options::default());
        rig.wheel(80.0);
        rig.quiet();
        let at = rig.root().animated();
        assert_eq!(at, 80.0);
        rig.wheel(80.0);
        rig.send(Command::Frame(rig.now + 4_000.0));
        let eased = Maths::damp(at, at + 80.0, 6.0, Rig::FRAME * 0.001);
        assert!(
            (rig.root().animated() - eased).abs() < 1e-6,
            "{} statt {eased}",
            rig.root().animated()
        );
        let jumped = Maths::damp(at, at + 80.0, 6.0, 4.0);
        assert!(
            (jumped - rig.root().animated()).abs() > 50.0,
            "Gegenprobe: die Lücke läge bei {jumped}"
        );
    }

    fn ride_after_rest(auto_raf: bool, interval: f64) -> Vec<f64> {
        let mut rig = Rig::new(Options {
            auto_raf,
            pixel: 0.0,
            ..Options::default()
        });
        let mut now = 0.0;
        rig.wheel(120.0);
        for _ in 0..600 {
            now += interval;
            rig.send(Command::Frame(now));
        }
        assert!(!rig.world.needs_frame(), "erste Fahrt nicht beendet");
        for _ in 0..90 {
            now += interval;
            if !auto_raf {
                rig.send(Command::Frame(now));
            }
        }
        rig.wheel(120.0);
        (0..40)
            .map(|_| {
                now += interval;
                rig.send(Command::Frame(now));
                rig.root().animated()
            })
            .collect()
    }

    #[test]
    fn first_frame_after_rest_uses_the_measured_interval() {
        for hz in [60.0, 120.0, 144.0] {
            let interval = 1000.0 / hz;
            let on_demand = ride_after_rest(true, interval);
            let continuous = ride_after_rest(false, interval);
            let worst = on_demand
                .iter()
                .zip(&continuous)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            assert!(worst <= 0.05, "{hz} Hz: Abweichung {worst} px");
        }
    }

    struct GlideRide {
        worst: f64,
        reach: f64,
        longest: usize,
        host: f64,
        shift: f64,
        last: f64,
        idle: bool,
    }

    fn glide_ride(ratio: f64, deltas: &[f64], glide: bool) -> GlideRide {
        let pixel = 1.0 / ratio;
        let mut rig = Rig::sized(
            Options {
                motion: Motion::damped(0.125),
                pixel: 0.0,
                glide: if glide { pixel } else { 0.0 },
                auto_raf: true,
                ..Options::default()
            },
            Dimensions::new(1200.0, 800.0, 1200.0, 9000.0),
        );
        let limit = rig.root().limit();
        let (mut now, mut host, mut shift, mut worst, mut reach) = (0.0, 0.0, 0.0, 0.0f64, 0.0f64);
        let mut echo = false;
        let mut last = 0.0;
        let mut seen = Vec::new();
        for frame in 0..700usize {
            now += 1000.0 / 120.0;
            if let Some(delta) = frame.checked_sub(6).and_then(|index| deltas.get(index)) {
                rig.wheel(*delta);
            }
            if echo {
                echo = false;
                rig.send(ScrollCommand::NativeScroll(Scope::Root, host));
            }
            rig.send(Command::Frame(now));
            let mut wanted = None;
            for event in rig.events() {
                match event.signal {
                    Signal::SetScroll(value) => wanted = Some(value),
                    Signal::Shift(rest) => shift = rest,
                    _ => {}
                }
            }
            if let Some(value) = wanted {
                last = value;
                let next = Maths::clamp(0.0, (value / pixel).round() * pixel, limit);
                echo = next != host;
                host = next;
                rig.send(ScrollCommand::Shown(Scope::Root, host));
                for event in rig.events() {
                    if let Signal::Shift(rest) = event.signal {
                        shift = rest;
                    }
                }
                worst = worst.max((host - shift - value).abs());
            }
            reach = reach.max(shift.abs());
            seen.push(host - shift);
        }
        let moving: Vec<usize> = seen
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[1] != pair[0])
            .map(|(index, _)| index)
            .collect();
        let longest = moving
            .windows(2)
            .map(|pair| pair[1] - pair[0] - 1)
            .max()
            .unwrap_or(0);
        GlideRide {
            worst,
            reach,
            longest,
            host,
            shift,
            last,
            idle: !rig.world.needs_frame(),
        }
    }

    #[test]
    fn glide_shows_sub_pixel_positions_and_lands_on_the_grid() {
        let whole = [
            1.0, 2.0, 4.0, 7.0, 9.0, 9.0, 9.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 3.0, 2.0, 2.0,
            1.0, 1.0, 1.0,
        ];
        let odd = [1.3, 2.6, 4.1, 7.7, 9.2, 8.4, 6.3, 4.9, 3.1, 2.2, 1.7, 1.1];
        for deltas in [&whole[..], &odd[..]] {
            for ratio in [2.0, 1.0, 2.2] {
                let on = glide_ride(ratio, deltas, true);
                let context = format!("Verhältnis {ratio}, Deltas {deltas:?}");
                assert!(on.worst <= 0.001, "Abweichung {}: {context}", on.worst);
                assert!(
                    on.reach <= 0.5 / ratio + 1e-9,
                    "Rest {}: {context}",
                    on.reach
                );
                assert_eq!(on.longest, 0, "Pause im Ausklingen: {context}");
                assert!(on.idle && on.shift == 0.0, "Rest bleibt stehen: {context}");
                assert!(
                    (on.host - on.last).abs() < 1e-9,
                    "Sprung nach dem Stillstand {}: {context}",
                    on.host - on.last
                );
                let off = glide_ride(ratio, deltas, false);
                assert!(
                    off.longest > on.longest,
                    "Gegenprobe ohne Gleiten {}: {context}",
                    off.longest
                );
            }
        }
    }

    #[test]
    fn glide_rest_is_cleared_on_the_next_still_frame() {
        let mut rig = Rig::new(Options {
            glide: 0.5,
            pixel: 0.0,
            ..Options::default()
        });
        let request = Request {
            immediate: true,
            ..Request::default()
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(100.3),
            request,
        ));
        assert!(Rig::has(&rig.events(), Signal::SetScroll(100.5)));
        rig.send(ScrollCommand::Shown(Scope::Root, 100.7));
        assert!(Rig::has(&rig.events(), Signal::Shift(0.20000000000000284)));
        assert!(rig.world.needs_frame());
        assert!(Rig::has(&rig.frames(1), Signal::Shift(0.0)));
        assert!(!rig.world.needs_frame());
        rig.send(ScrollCommand::Shown(Scope::Root, 103.0));
        assert!(
            rig.events().is_empty(),
            "Rest über einem Gerätepixel zählt nicht"
        );
    }

    #[test]
    fn pace_is_off_by_default_and_evens_the_scroll_steps() {
        let spread = |paced: bool| {
            let mut rig = Rig::new(Options {
                pixel: 0.0,
                brake: 0.0,
                ..Options::default()
            });
            assert_eq!(rig.send(Command::Pace(paced)), Reply::NONE);
            let mut random = Random::seeded(9.0);
            let mut ideal = 1000.0;
            let mut ratios = Vec::new();
            for frame in 0..400 {
                rig.wheel(40.0);
                ideal += 1000.0 / 120.0;
                let before = rig.root().animated();
                rig.send(Command::Frame(ideal + random.unit() - 0.5));
                let left = rig.root().target() - before;
                if frame >= 150 {
                    ratios.push((rig.root().animated() - before) / left);
                }
            }
            let least = ratios.iter().copied().fold(f64::INFINITY, f64::min);
            let most = ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (most - least) / least
        };
        let raw = spread(false);
        let paced = spread(true);
        assert!(raw > 0.15, "ungeglättet schwankt der Schritt nur um {raw}");
        assert!(paced < 0.03, "geglättet schwankt der Schritt um {paced}");
        let mut plain = Rig::new(Options::default());
        let mut off = Rig::new(Options::default());
        off.send(Command::Pace(true));
        off.send(Command::Pace(false));
        for rig in [&mut plain, &mut off] {
            rig.wheel(300.0);
            rig.frames(40);
        }
        assert_eq!(
            plain.root().animated().to_bits(),
            off.root().animated().to_bits()
        );
    }

    #[test]
    fn non_finite_commands_are_rejected() {
        let mut rig = Rig::new(Options::default());
        assert_eq!(rig.wheel(f64::NAN), Reply::REJECTED);
        assert_eq!(rig.send(Command::Frame(f64::INFINITY)), Reply::REJECTED);
        assert_eq!(
            rig.send(ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(f64::NAN),
                Request::default()
            )),
            Reply::REJECTED
        );
        assert_eq!(
            rig.send(ScrollCommand::Resize(
                Scope::Root,
                Dimensions::new(f64::NAN, 0.0, 0.0, 0.0)
            )),
            Reply::REJECTED
        );
        let broken = Layer {
            scroll_top: f64::NAN,
            ..Layer::default()
        };
        assert_eq!(
            rig.send(ScrollCommand::Input(Input::wheel(0.0, 10.0), &[broken])),
            Reply::REJECTED
        );
        assert!(World::new(Options::default(), Dimensions::default(), f64::NAN).is_err());
        assert_eq!(rig.root().target(), 0.0);
    }

    #[test]
    fn unknown_scope_is_reported() {
        let mut rig = Rig::new(Options::default());
        assert_eq!(
            rig.send(ScrollCommand::Stop(Scope::Nested(42))),
            Reply::UNKNOWN
        );
        assert_eq!(rig.send(ScrollCommand::Detach(42)), Reply::UNKNOWN);
        assert_eq!(rig.send(ScrollCommand::SnapNext), Reply::UNKNOWN);
    }

    #[test]
    fn world_routes_every_area_command() {
        let mut rig = Rig::new(Options::default());
        let add = LaneCommand::Add {
            target: 1,
            property: 2,
            kind: Kind::Scalar,
            start: [4.0, 0.0, 0.0, 0.0],
        };
        let lane = rig.send(add).handle().expect("Kennung");
        assert_eq!(rig.world.lanes().value(lane), Some([4.0, 0.0, 0.0, 0.0]));
        assert_eq!(rig.world.changed(), [lane.index()]);
        rig.frames(1);
        assert_eq!(
            rig.world.changed(),
            [lane.index()],
            "Änderung vor dem Bild bleibt im Bild sichtbar"
        );
        rig.frames(1);
        assert!(rig.world.changed().is_empty());
        assert_eq!(
            rig.send(LaneCommand::Set(lane, [5.0, 0.0, 0.0, 0.0])),
            Reply::NONE
        );
        assert_eq!(
            rig.world.values()[lane.index() as usize * Lanes::WIDTH],
            5.0
        );
        assert_eq!(
            rig.send(LaneCommand::Set(lane, [f64::NAN, 0.0, 0.0, 0.0])),
            Reply::REJECTED
        );
        assert_eq!(rig.send(LaneCommand::Remove(lane)), Reply::NONE);
        assert_eq!(rig.send(LaneCommand::Remove(lane)), Reply::UNKNOWN);
        assert_eq!(rig.send(Command::Frame(f64::NAN)), Reply::REJECTED);
        assert_eq!(rig.send(Command::Trace(Trace::LIMIT + 1)), Reply::REJECTED);
        assert_eq!(
            rig.send(ScrollCommand::Stop(Scope::Nested(9))),
            Reply::UNKNOWN
        );
    }

    #[test]
    fn trace_records_names_replies_and_clock() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::Stop(Scope::Root));
        assert_eq!(rig.world.trace().entries().count(), 0, "Standard aus");
        assert_eq!(rig.send(Command::Trace(4)), Reply::NONE);
        rig.frames(2);
        rig.send(Command::Frame(f64::INFINITY));
        rig.send(LaneCommand::Remove(Handle::from_raw(5)));
        let entries: Vec<(&str, Reply, i64)> = rig
            .world
            .trace()
            .entries()
            .map(|entry| (entry.name, entry.reply, entry.time.nanos()))
            .collect();
        let second = Ticks::from_ms(Rig::FRAME).expect("Zeit").nanos();
        assert_eq!(
            entries,
            [
                ("world.frame", Reply::NONE, 0),
                ("world.frame", Reply::NONE, second),
                ("world.frame", Reply::REJECTED, second),
                ("lane.remove", Reply::UNKNOWN, second),
            ]
        );
        assert_eq!(rig.world.clock().nanos(), second);
    }

    #[test]
    fn command_names_follow_area_verb() {
        let commands = [
            Command::Frame(0.0),
            Command::Trace(0),
            ScrollCommand::Stop(Scope::Root).into(),
            ScrollCommand::ReducedMotion(true).into(),
            ScrollCommand::SnapNext.into(),
            ScrollCommand::Click("", &[]).into(),
            LaneCommand::Remove(Handle::from_raw(0)).into(),
        ];
        assert!(
            commands
                .iter()
                .all(|command| command.name().split('.').count() == 2)
        );
    }

    #[test]
    fn prevent_layers_keep_native_scroll() {
        let mut rig = Rig::new(Options::default());
        let prevent = Layer {
            id: 1,
            bits: Layer::PREVENT,
            ..Layer::default()
        };
        assert_eq!(
            rig.send(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[prevent])),
            Reply::NONE
        );
        assert_eq!(rig.root().target(), 0.0);
        let horizontal_only = Layer {
            id: 2,
            bits: Layer::PREVENT_HORIZONTAL | Layer::PREVENT_TOUCH,
            ..Layer::default()
        };
        rig.send(ScrollCommand::Input(
            Input::wheel(0.0, 100.0),
            &[horizontal_only],
        ));
        assert_eq!(rig.root().target(), 100.0);
        let wheel_only = Layer {
            id: 3,
            bits: Layer::PREVENT_WHEEL,
            ..Layer::default()
        };
        rig.send(ScrollCommand::Input(
            Input::wheel(0.0, 100.0),
            &[wheel_only],
        ));
        assert_eq!(rig.root().target(), 100.0);
    }

    #[test]
    fn native_nesting_yields_to_scrollable_panel() {
        let options = Options {
            allow_nested: Nesting::Native,
            ..Options::default()
        };
        let mut rig = Rig::new(options);
        let middle = panel(7, 100.0, Layer::OVERSCROLL_AUTO_Y);
        assert_eq!(
            rig.send(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[middle])),
            Reply::NONE
        );
        assert_eq!(rig.root().target(), 0.0);
        let bottom_chaining = panel(7, 1500.0, Layer::OVERSCROLL_AUTO_Y);
        rig.send(ScrollCommand::Input(
            Input::wheel(0.0, 100.0),
            &[bottom_chaining],
        ));
        assert_eq!(rig.root().target(), 100.0);
        let bottom_contained = panel(7, 1500.0, 0);
        rig.send(ScrollCommand::Input(
            Input::wheel(0.0, 100.0),
            &[bottom_contained],
        ));
        assert_eq!(rig.root().target(), 100.0);
    }

    #[test]
    fn smooth_nesting_adopts_carousel() {
        let options = Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        };
        let mut rig = Rig::new(options);
        let layer = carousel(9);
        let reply = rig.send(ScrollCommand::Input(Input::wheel(120.0, 0.0), &[layer]));
        assert!(reply.contains(Reply::STOP) && reply.contains(Reply::PREVENT));
        assert_eq!(rig.root().target(), 0.0);
        let child = rig.world.nested(9).expect("übernommen");
        assert!(child.is_horizontal());
        assert_eq!(child.target(), 120.0);
        rig.send(ScrollCommand::Input(Input::wheel(120.0, 0.0), &[layer]));
        assert_eq!(rig.world.nested(9).map(Engine::target), Some(240.0));
        assert_eq!(rig.root().target(), 0.0);
        let events = rig.quiet();
        assert!(
            events.iter().any(|event| event.source == Source::Nested(9)
                && event.signal == Signal::SetScroll(240.0))
        );
        rig.send(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[layer]));
        assert_eq!(rig.root().target(), 100.0);
        assert_eq!(rig.world.nested(9).map(Engine::target), Some(240.0));
    }

    #[test]
    fn detach_removes_adopted_scrollers() {
        let options = Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        };
        let mut rig = Rig::new(options);
        rig.send(ScrollCommand::Input(
            Input::wheel(120.0, 0.0),
            &[carousel(9)],
        ));
        assert_eq!(rig.world.nested_ids().collect::<Vec<_>>(), vec![9]);
        assert_eq!(rig.send(ScrollCommand::Detach(9)), Reply::NONE);
        assert!(rig.world.nested(9).is_none());
    }

    #[test]
    fn editable_layers_are_not_adopted() {
        let options = Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        };
        let mut rig = Rig::new(options);
        let field = Layer {
            bits: carousel(4).bits | Layer::EDITABLE,
            ..carousel(4)
        };
        assert_eq!(
            rig.send(ScrollCommand::Input(Input::wheel(120.0, 0.0), &[field])),
            Reply::NONE
        );
        assert!(rig.world.nested(4).is_none());
    }

    #[test]
    fn auto_toggle_waits_for_overflow() {
        let mut rig = Rig::new(Options {
            auto_toggle: true,
            ..Options::default()
        });
        rig.send(ScrollCommand::Stop(Scope::Root));
        assert!(Rig::has(&rig.events(), Signal::Overflow(true)));
        assert!(!rig.root().is_stopped());
        rig.send(ScrollCommand::Overflow(true));
        assert!(rig.root().is_stopped());
        assert!(
            rig.root().flags().contains(Flags::STOPPED)
                && rig.root().flags().contains(Flags::AUTO_TOGGLE)
        );
        rig.send(ScrollCommand::Start(Scope::Root));
        assert!(Rig::has(&rig.events(), Signal::Overflow(false)));
        rig.send(ScrollCommand::Overflow(false));
        assert!(!rig.root().is_stopped());
    }

    #[test]
    fn flags_are_reported_only_on_change() {
        let mut rig = Rig::new(Options::default());
        rig.wheel(100.0);
        rig.wheel(100.0);
        let mut events = rig.events();
        events.extend(rig.quiet());
        let flags: Vec<Signal> = events
            .into_iter()
            .map(|event| event.signal)
            .filter(|signal| matches!(signal, Signal::Flags(_)))
            .collect();
        assert_eq!(
            flags,
            vec![
                Signal::Flags(Flags::SCROLLING.with(Flags::SMOOTH, true)),
                Signal::Flags(Flags::default())
            ]
        );
    }

    #[test]
    fn click_on_anchor_resolves_and_scrolls() {
        let mut rig = Rig::new(Options {
            anchors: Some(Request::default()),
            ..Options::default()
        });
        let reply = rig.send(ScrollCommand::Click(
            "https://a.test/page?x=1",
            &["https://a.test/other", "https://a.test/page#sec%C3%A9"],
        ));
        assert!(reply.contains(Reply::ANCHOR));
        assert_eq!(rig.world.anchor(), "#secé");
        let element = Element {
            position: 300.0,
            ..Element::default()
        };
        rig.send(ScrollCommand::Anchor(
            Target::anchor(rig.world.anchor(), Some(element)).expect("Ziel"),
        ));
        rig.quiet();
        assert_eq!(rig.root().animated(), 300.0);
    }

    #[test]
    fn navigation_stops_inertia() {
        let mut rig = Rig::new(Options {
            stop_inertia_on_navigate: true,
            ..Options::default()
        });
        rig.wheel(500.0);
        rig.frames(3);
        rig.send(ScrollCommand::Click(
            "https://a.test/page",
            &["https://A.test/elsewhere"],
        ));
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        assert_eq!(rig.root().target(), rig.root().animated());
    }

    #[test]
    fn middle_pointer_resets() {
        let mut rig = Rig::new(Options::default());
        rig.wheel(500.0);
        rig.frames(2);
        rig.send(ScrollCommand::Pointer(0, &[]));
        assert!(rig.root().is_smooth());
        rig.send(ScrollCommand::Pointer(1, &[]));
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
    }

    #[test]
    fn ios_selection_handle_keeps_touch_native() {
        let mut rig = Rig::new(Options {
            ios: true,
            sync_touch: true,
            ..Options::default()
        });
        rig.send(ScrollCommand::Selection(Some(Selection {
            start_x: 100.0,
            start_y: 100.0,
            end_x: 300.0,
            end_y: 120.0,
        })));
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 110.0, y: 105.0 },
            &[],
        ));
        rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 110.0,
                y: 50.0,
                cancelable: true,
            },
            &[],
        ));
        assert_eq!(rig.root().target(), 0.0);
        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 500.0, y: 500.0 },
            &[],
        ));
        rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 500.0,
                y: 400.0,
                cancelable: true,
            },
            &[],
        ));
        assert_eq!(rig.root().target(), 100.0);
    }

    #[test]
    fn url_rules_match_browser() {
        assert_eq!(
            Url::anchor("https://a.test/p", "https://a.test/p#x"),
            Some("#x")
        );
        assert_eq!(Url::anchor("https://a.test/p", "https://a.test/p#"), None);
        assert_eq!(
            Url::anchor("https://a.test", "https://a.test/#x"),
            Some("#x")
        );
        assert_eq!(Url::anchor("https://a.test/p", "#x"), Some("#x"));
        assert_eq!(Url::anchor("https://a.test/d/p", "./p#x"), Some("#x"));
        assert_eq!(
            Url::anchor("https://a.test/p", "https://A.test:443/p#x"),
            Some("#x")
        );
        assert_eq!(
            Url::anchor("https://a.test/p", "/go?u=https://a.test/p#x"),
            None
        );
        assert_eq!(Url::anchor("https://a.test/p", "https://b.test/p#x"), None);
        assert_eq!(Url::anchor("https://a.test/p", "#"), None);
        assert_eq!(
            Url::anchor("https://a.test/p", "https://evil.test\\@a.test/p#x"),
            None
        );
        assert_eq!(Url::anchor("https://a.test/p", "\\p#x"), Some("#x"));
        assert_eq!(
            Url::anchor("https://a.test/p", "javascript://a.test/p#x"),
            None
        );
        for stays in [
            "mailto:a@b.test",
            "tel:+491",
            "javascript:void(0)",
            "data:text/html,x",
            "about:blank",
            "javascript://a.test/q",
        ] {
            assert!(!Url::leaves_page("https://a.test/p", stays), "{stays}");
        }
        assert!(!Url::leaves_page(
            "https://a.test/p",
            "https://evil.test\\@a.test/q"
        ));
        assert!(Url::leaves_page("https://a.test/p", "\\q"));
        assert!(Url::leaves_page("https://a.test/p", "/q\t\n"));
        assert!(Url::leaves_page("https://a.test/p", "h\nttps://a.test/q"));
        assert!(!Url::leaves_page(
            "https://a.test/p",
            "java\nscript:void(0)"
        ));
        assert!(!Url::leaves_page("https://a.test/p", " \t#x "));
        assert_eq!(Url::anchor("https://a.test/p", " \t#x"), Some("#x"));
        assert!(Url::leaves_page("https://a.test/p", "https://a.test/q"));
        assert!(!Url::leaves_page("https://a.test/p", "https://b.test/q"));
        assert_eq!(Url::decode("#a%20b"), Some("#a b".to_owned()));
        assert_eq!(Url::decode("#%zz"), None);
        assert_eq!(Url::decode("#%C3"), None);
        assert_eq!(Url::decode("#%+f"), None);
    }

    fn snapping(options: SnapOptions, points: &[f64]) -> Rig {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::SnapInit(options));
        for &point in points {
            rig.send(ScrollCommand::SnapAdd(point));
        }
        rig
    }

    #[test]
    fn snap_proximity_picks_nearest_point() {
        let mut rig = snapping(SnapOptions::default(), &[0.0, 1000.0, 2000.0]);
        rig.wheel(600.0);
        let events = rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
        assert!(Rig::has(
            &events,
            Signal::SnapStart {
                index: 1,
                value: 1000.0
            }
        ));
        assert!(Rig::has(
            &events,
            Signal::SnapComplete {
                index: 1,
                value: 1000.0
            }
        ));
        assert_eq!(rig.world.snap().and_then(Snap::current), Some(1));
    }

    #[test]
    fn snap_threshold_and_mandatory() {
        let far = SnapOptions {
            threshold: Threshold::Absolute(50.0),
            ..SnapOptions::default()
        };
        let mut rig = snapping(far, &[0.0, 5000.0]);
        rig.wheel(100.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 100.0);
        let mandatory = SnapOptions {
            kind: SnapKind::Mandatory,
            ..SnapOptions::default()
        };
        let mut rig = snapping(mandatory, &[0.0, 5000.0]);
        rig.wheel(100.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 0.0);
    }

    #[test]
    fn snap_lock_follows_direction_and_locks() {
        let lock = SnapOptions {
            kind: SnapKind::Lock,
            threshold: Threshold::Viewport,
            ..SnapOptions::default()
        };
        let mut rig = snapping(lock, &[0.0, 1000.0, 2000.0]);
        rig.wheel(100.0);
        for _ in 0..40 {
            rig.frames(1);
            if rig.root().is_locked() {
                break;
            }
        }
        assert!(rig.root().is_locked());
        assert_eq!(rig.root().user_data(), UserData::Snap);
        assert_eq!(rig.wheel(100.0), Reply::PREVENT);
        rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
    }

    #[test]
    fn snap_next_and_previous_step_through_points() {
        let mut rig = snapping(SnapOptions::default(), &[2000.0, 0.0, 1000.0]);
        rig.send(ScrollCommand::SnapNext);
        rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
        rig.send(ScrollCommand::SnapNext);
        rig.send(ScrollCommand::SnapNext);
        rig.quiet();
        assert_eq!(rig.root().animated(), 2000.0);
        rig.send(ScrollCommand::SnapNext);
        let events = rig.events();
        assert!(Rig::has(
            &events,
            Signal::SnapComplete {
                index: 2,
                value: 2000.0
            }
        ));
        rig.send(ScrollCommand::SnapPrevious);
        rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
    }

    #[test]
    fn snap_elements_align_and_update() {
        let mut rig = snapping(SnapOptions::default(), &[]);
        let rect = SnapRect {
            top: 3000.0,
            left: 0.0,
            width: 800.0,
            height: 400.0,
        };
        let id = rig
            .send(ScrollCommand::SnapAddElement(
                rect,
                &[Align::Start, Align::Center, Align::End],
            ))
            .id()
            .and_then(|id| u32::try_from(id).ok())
            .expect("Kennung");
        assert_eq!(rig.world.snap().map(Snap::len), Some(3));
        rig.send(ScrollCommand::SnapGoTo(1));
        rig.quiet();
        assert_eq!(rig.root().animated(), 2700.0);
        rig.send(ScrollCommand::SnapUpdate(
            id,
            SnapRect {
                top: 4000.0,
                ..rect
            },
        ));
        rig.send(ScrollCommand::SnapGoTo(1));
        rig.quiet();
        assert_eq!(rig.root().animated(), 3700.0);
        assert_eq!(rig.send(ScrollCommand::SnapRemove(id)), Reply::NONE);
        assert_eq!(rig.send(ScrollCommand::SnapRemove(id)), Reply::UNKNOWN);
    }

    #[test]
    fn snap_stop_suppresses_decisions() {
        let mut rig = snapping(SnapOptions::default(), &[0.0, 1000.0]);
        rig.send(ScrollCommand::SnapStop);
        rig.wheel(600.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 600.0);
        rig.send(ScrollCommand::SnapStart);
        rig.wheel(100.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
    }

    #[test]
    fn negative_motion_is_rejected_and_ends_in_animate() {
        let mut rig = Rig::new(Options::default());
        for motion in [Motion::timed(-0.5, Easing::Lenis), Motion::damped(-0.2)] {
            let request = Request {
                motion,
                ..Request::default()
            };
            let reply = rig.send(ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(400.0),
                request,
            ));
            assert!(reply.contains(Reply::REJECTED));
            let options = Options {
                motion,
                ..Options::default()
            };
            assert!(
                World::new(options, Dimensions::new(800.0, 1000.0, 800.0, 5000.0), 0.0).is_err()
            );
            let mut animate = Animate::default();
            animate.start(0.0, 100.0, motion);
            let step = animate.advance(1.0 / 60.0).expect("läuft");
            assert!(step.completed && step.value == 100.0 && !animate.is_running());
        }
        assert!(!rig.world.needs_frame());
    }

    #[test]
    fn inertia_and_huge_wheels_stay_finite() {
        let options = Options {
            touch_inertia_exponent: -1.0,
            ..Options::default()
        };
        assert!(World::new(options, Dimensions::new(800.0, 1000.0, 800.0, 5000.0), 0.0).is_err());
        let sizes = Dimensions::new(-1.0, 1000.0, 800.0, 5000.0);
        assert!(World::new(Options::default(), sizes, 0.0).is_err());
        let mut rig = Rig::new(Options {
            infinite: true,
            ..Options::default()
        });
        let huge = Input::Wheel {
            dx: 0.0,
            dy: 1e308,
            mode: DeltaMode::Line,
            ctrl: false,
        };
        let reply = rig.send(ScrollCommand::Input(huge, &[]));
        assert!(reply.contains(Reply::REJECTED));
        rig.frames(5);
        let root = rig.root();
        assert!(
            root.scroll().is_finite() && root.target().is_finite() && root.animated().is_finite()
        );
    }

    fn flung(kind: SnapKind, landing: bool) -> (Vec<ScrollEvent>, Vec<f64>, Rig, bool) {
        let mut rig = Rig::new(Options {
            sync_touch: true,
            ..Options::default()
        });
        rig.send(ScrollCommand::SnapInit(SnapOptions {
            kind,
            landing,
            threshold: Threshold::Absolute(1e6),
            motion: Motion::damped(0.1),
            ..SnapOptions::default()
        }));
        for point in [0.0, 100.0, 300.0, 900.0, 2000.0] {
            rig.send(ScrollCommand::SnapAdd(point));
        }
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: 1000.0 },
            &[],
        ));
        for index in 1..=4 {
            rig.send(ScrollCommand::Input(
                Input::TouchMove {
                    x: 0.0,
                    y: 1000.0 - 25.0 * f64::from(index),
                    cancelable: true,
                },
                &[],
            ));
            rig.frames(1);
        }
        rig.events();
        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
        let mut events = rig.events();
        let early = events
            .iter()
            .any(|event| matches!(event.signal, Signal::SnapStart { .. }));
        let mut places = vec![rig.root().animated()];
        for _ in 0..600 {
            events.extend(rig.frames(1));
            places.push(rig.root().animated());
        }
        (events, places, rig, early)
    }

    #[test]
    fn snap_from_the_landing_point_is_one_ride() {
        for kind in [SnapKind::Proximity, SnapKind::Mandatory, SnapKind::Lock] {
            let (events, places, rig, early) = flung(kind, true);
            assert!(early, "{kind:?}: sofort beim Loslassen");
            let count = |wanted: fn(&Signal) -> bool| {
                events.iter().filter(|event| wanted(&event.signal)).count()
            };
            assert_eq!(
                count(|signal| matches!(signal, Signal::Start { .. })),
                1,
                "{kind:?}"
            );
            assert_eq!(
                count(|signal| matches!(signal, Signal::Complete { .. })),
                1,
                "{kind:?}"
            );
            assert_eq!(
                count(|signal| matches!(signal, Signal::SnapStart { .. })),
                1,
                "{kind:?}"
            );
            assert_eq!(
                count(|signal| matches!(signal, Signal::SnapComplete { .. })),
                1,
                "{kind:?}"
            );
            let rest = rig.root().animated();
            assert_eq!(rest, 300.0, "{kind:?}: am Landepunkt, nicht am Standort");
            let moving: Vec<f64> = places.windows(2).map(|pair| pair[1] - pair[0]).collect();
            let arrived = moving.iter().rposition(|step| *step != 0.0).expect("Fahrt");
            assert!(
                moving[..=arrived].iter().all(|step| *step > 0.0),
                "{kind:?}: Stillstand oder Umkehr"
            );
        }
        let (_, _, _, early) = flung(SnapKind::Mandatory, false);
        assert!(!early, "ohne die Option erst nach der Wartezeit");
    }

    #[test]
    fn speed_is_measured_in_real_time() {
        let measured = |hertz: u32| {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 50_000.0),
                0.0,
            )
            .expect("Welt");
            let step = 1000.0 / f64::from(hertz);
            world.dispatch(Command::Frame(1000.0));
            world.dispatch(ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(2000.0),
                Request {
                    motion: Motion::timed(2.0, Easing::Linear),
                    ..Request::default()
                },
            ));
            for index in 1..=hertz / 2 {
                world.dispatch(Command::Frame(1000.0 + step * f64::from(index)));
            }
            (world.root().speed(), world.root().velocity())
        };
        let (slow, per_frame_slow) = measured(60);
        let (fast, per_frame_fast) = measured(120);
        assert!(
            (slow - 1.0).abs() < 1e-6 && (fast - 1.0).abs() < 1e-6,
            "{slow} {fast}"
        );
        assert!(
            (per_frame_slow - 2.0 * per_frame_fast).abs() < 1e-6,
            "Weg je Bild hängt an der Rate"
        );
        assert_eq!(
            World::new(Options::default(), Dimensions::default(), 0.0)
                .expect("Welt")
                .root()
                .speed(),
            0.0
        );
    }

    #[test]
    fn spring_rides_land_exactly() {
        let spring = Motion::spring(Spring::tuned(0.4, 500.0).expect("Feder"));
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(1500.0),
            Request {
                motion: spring,
                ..Request::default()
            },
        ));
        let mut overshot = false;
        for _ in 0..900 {
            rig.frames(1);
            overshot |= rig.root().animated() > 1500.0;
        }
        assert!(overshot, "die Feder schwingt über");
        assert_eq!(rig.root().animated(), 1500.0);
        assert!(!rig.world.needs_frame());
        let mut rig = snapping(
            SnapOptions {
                motion: spring,
                threshold: Threshold::Absolute(1e6),
                ..SnapOptions::default()
            },
            &[0.0, 1000.0],
        );
        rig.wheel(700.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 1000.0);
    }

    #[test]
    fn snap_orders_values_numerically() {
        let options = SnapOptions {
            threshold: Threshold::Absolute(1e6),
            ..SnapOptions::default()
        };
        let mut rig = snapping(options, &[-200.0, -100.0, 30.0, 400.0]);
        rig.wheel(80.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 30.0);
    }

    #[test]
    fn snap_keeps_point_under_a_tap() {
        let options = SnapOptions {
            kind: SnapKind::Mandatory,
            ..SnapOptions::default()
        };
        let mut rig = snapping(options, &[0.0, 100.0, 1000.0]);
        let request = Request {
            immediate: true,
            ..Request::default()
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(100.0),
            request,
        ));
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 10.0, y: 10.0 },
            &[],
        ));
        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
        rig.quiet();
        assert_eq!(rig.root().animated(), 100.0);
    }

    #[test]
    fn snap_complete_names_the_finished_point() {
        let options = SnapOptions {
            kind: SnapKind::Mandatory,
            motion: Motion::timed(0.09, Easing::Linear),
            debounce: 90.0,
            ..SnapOptions::default()
        };
        let mut rig = snapping(options, &[0.0, 500.0, 1000.0]);
        rig.send(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: 500.0 },
            &[],
        ));
        rig.send(ScrollCommand::Input(
            Input::TouchMove {
                x: 0.0,
                y: 100.0,
                cancelable: true,
            },
            &[],
        ));
        rig.send(ScrollCommand::Input(Input::TouchEnd, &[]));
        rig.send(ScrollCommand::SnapGoTo(1));
        rig.events();
        let events = rig.quiet();
        let completed: Vec<Signal> = events
            .iter()
            .map(|event| event.signal)
            .filter(|signal| matches!(signal, Signal::SnapComplete { .. }))
            .collect();
        assert_eq!(
            completed,
            [
                Signal::SnapComplete {
                    index: 1,
                    value: 500.0
                },
                Signal::SnapComplete {
                    index: 2,
                    value: 1000.0
                }
            ]
        );
    }

    #[test]
    fn resize_clamps_running_ride_to_new_limit() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(8000.0),
            Request::default(),
        ));
        rig.frames(30);
        assert!(rig.root().actual() > 2000.0);
        rig.send(ScrollCommand::Resize(
            Scope::Root,
            Dimensions::new(800.0, 1000.0, 800.0, 3000.0),
        ));
        let events = rig.events();
        assert!(Rig::has(&events, Signal::SetScroll(2000.0)));
        rig.frames(1);
        assert!(rig.root().animated() <= 2000.0 && rig.root().progress() <= 1.0);
        rig.quiet();
        assert_eq!(rig.root().animated(), 2000.0);
    }

    #[test]
    fn measure_clamps_adopted_scroller() {
        let mut rig = Rig::new(Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        });
        let layer = carousel(9);
        rig.send(ScrollCommand::Input(Input::wheel(1500.0, 0.0), &[layer]));
        rig.quiet();
        assert_eq!(rig.world.nested(9).map(Engine::animated), Some(1500.0));
        rig.send(ScrollCommand::Measure(
            Scope::Nested(9),
            Dimensions::new(1000.0, 400.0, 1500.0, 400.0),
        ));
        rig.quiet();
        assert_eq!(rig.world.nested(9).map(Engine::animated), Some(500.0));
    }

    #[test]
    fn scroll_to_current_position_ends_running_ride() {
        let mut rig = Rig::new(Options::default());
        let first = Request {
            id: Some(1),
            ..Request::default()
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(8000.0),
            first,
        ));
        rig.frames(10);
        let here = rig.root().target();
        let second = Request {
            id: Some(2),
            ..Request::default()
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(here),
            second,
        ));
        let events = rig.quiet();
        assert_eq!(rig.root().animated(), here);
        assert!(!Rig::has(
            &events,
            Signal::Complete {
                id: Some(1),
                data: UserData::Empty
            }
        ));
    }

    #[test]
    fn frame_at_time_zero_counts_the_first_interval() {
        let mut rig = Rig::new(Options {
            motion: Motion::timed(2.0, Easing::Linear),
            ..Options::default()
        });
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(500.0),
            Request::default(),
        ));
        rig.send(Command::Frame(0.0));
        rig.send(Command::Frame(16.0));
        assert_eq!(rig.root().animated(), 4.0);
    }

    #[test]
    fn nested_scrollers_and_snap_points_are_capped() {
        let mut rig = Rig::new(Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        });
        let mut last = Reply::NONE;
        for id in 1..=70 {
            last = rig.send(ScrollCommand::Input(
                Input::wheel(10.0, 0.0),
                &[carousel(id)],
            ));
        }
        assert_eq!(rig.world.nested_ids().count(), 64);
        assert!(last.contains(Reply::REJECTED));
        rig.send(ScrollCommand::SnapInit(SnapOptions::default()));
        for index in 0..4096 {
            assert!(
                rig.send(ScrollCommand::SnapAdd(index as f64))
                    .id()
                    .is_some()
            );
        }
        assert!(
            rig.send(ScrollCommand::SnapAdd(1.0))
                .contains(Reply::REJECTED)
        );
        assert_eq!(rig.world.snap().map(Snap::len), Some(4096));
    }

    #[test]
    fn empty_reply_is_not_contained_in_others() {
        assert!(!Reply::PREVENT.contains(Reply::NONE));
        assert!(!Reply::NONE.contains(Reply::NONE));
        assert!(Reply::PREVENT.with(Reply::STOP).contains(Reply::STOP));
    }

    #[test]
    fn a_new_snap_setup_halts_the_running_snap_ride() {
        let mut rig = snapping(SnapOptions::default(), &[0.0, 500.0, 1000.0]);
        rig.send(ScrollCommand::SnapGoTo(2));
        rig.frames(3);
        let moving = rig.root().animated();
        assert!(moving > 0.0 && moving < 1000.0, "{moving}");
        rig.send(ScrollCommand::SnapInit(SnapOptions::default()));
        let mut events = rig.events();
        events.extend(rig.quiet());
        assert!(
            !events
                .iter()
                .any(|event| matches!(event.signal, Signal::SnapComplete { .. })),
            "{events:?}"
        );
        assert!(Rig::has(
            &events,
            Signal::Interrupted {
                id: None,
                data: UserData::Snap
            }
        ));
        assert!(rig.root().animated() < 1000.0);
    }

    #[test]
    fn snap_index_follows_its_point_after_removal() {
        let mut rig = snapping(SnapOptions::default(), &[0.0, 500.0, 1000.0]);
        rig.send(ScrollCommand::SnapGoTo(2));
        rig.quiet();
        rig.send(ScrollCommand::SnapRemove(0));
        assert_eq!(rig.world.snap().and_then(Snap::current), Some(1));
        rig.send(ScrollCommand::SnapPrevious);
        rig.quiet();
        assert_eq!(rig.root().animated(), 500.0);
    }

    #[test]
    fn negative_snap_settings_are_rejected() {
        let mut rig = Rig::new(Options::default());
        for options in [
            SnapOptions {
                debounce: -1000.0,
                ..SnapOptions::default()
            },
            SnapOptions {
                threshold: Threshold::Percent(-50.0),
                ..SnapOptions::default()
            },
            SnapOptions {
                threshold: Threshold::Absolute(-1.0),
                ..SnapOptions::default()
            },
        ] {
            assert_eq!(
                rig.send(ScrollCommand::SnapInit(options)),
                Reply::REJECTED,
                "{options:?}"
            );
        }
        assert_eq!(
            rig.send(ScrollCommand::SnapInit(SnapOptions {
                debounce: 0.0,
                threshold: Threshold::Absolute(0.0),
                ..SnapOptions::default()
            })),
            Reply::NONE
        );
    }

    #[test]
    fn stale_snap_ids_miss_after_a_new_init() {
        let mut rig = Rig::new(Options::default());
        rig.send(ScrollCommand::SnapInit(SnapOptions::default()));
        let old = rig
            .send(ScrollCommand::SnapAdd(100.0))
            .id()
            .and_then(|id| u32::try_from(id).ok())
            .expect("Kennung");
        rig.send(ScrollCommand::SnapInit(SnapOptions::default()));
        rig.send(ScrollCommand::SnapAdd(200.0));
        assert_eq!(rig.send(ScrollCommand::SnapRemove(old)), Reply::UNKNOWN);
        assert_eq!(rig.world.snap().map(Snap::len), Some(1));
    }

    #[test]
    fn broken_anchor_does_not_hide_the_rest_of_a_click() {
        let mut rig = Rig::new(Options {
            anchors: Some(Request::default()),
            stop_inertia_on_navigate: true,
            ..Options::default()
        });
        let reply = rig.send(ScrollCommand::Click(
            "https://a.test/p",
            &["https://a.test/p#%zz", "https://a.test/p#ok"],
        ));
        assert!(reply.contains(Reply::ANCHOR));
        assert_eq!(rig.world.anchor(), "#ok");
        rig.wheel(500.0);
        rig.frames(3);
        rig.send(ScrollCommand::Click(
            "https://a.test/p",
            &["https://a.test/p#%zz", "https://a.test/q"],
        ));
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
    }

    #[test]
    fn leaving_the_page_compares_scheme_port_and_relative_links() {
        assert!(Url::leaves_page("http://a.test/p", "https://a.test/p"));
        assert!(Url::leaves_page("https://a.test/p", "https://a.test:443/q"));
        assert!(!Url::leaves_page(
            "https://a.test/p",
            "https://a.test:443/p"
        ));
        assert!(Url::leaves_page("https://a.test/a/p", "/q"));
        assert!(Url::leaves_page("https://a.test/a/p", "q"));
        assert!(!Url::leaves_page("https://a.test/a/p", "../a/p"));
        assert!(!Url::leaves_page("https://a.test/a/p", "#x"));
        assert!(!Url::leaves_page("https://a.test/a/p", "https://b.test/q"));
        assert!(Url::leaves_page("https://a.test/x", "/go?u=http://b.test/"));
        assert!(Url::leaves_page(
            "https://a.test/x",
            "go?u=https://b.test/x"
        ));
        assert!(!Url::leaves_page("https://a.test/x", "?u=http://b.test/"));
    }

    fn visible_tail(pixel: f64, intervals: &[f64]) -> (Vec<f64>, f64, Vec<(f64, f64)>) {
        let options = Options {
            pixel,
            ..Options::default()
        };
        let mut world = World::new(options, Dimensions::new(800.0, 1000.0, 800.0, 9000.0), 0.0)
            .expect("gültige Optionen");
        world.dispatch(Command::Frame(0.0));
        world.dispatch(ScrollCommand::Input(Input::wheel(0.0, 333.3), &[]));
        let mut shown: Vec<(f64, f64)> = Vec::new();
        let mut emitted = Vec::new();
        let mut time = 0.0;
        let mut tick = 0;
        while world.needs_frame() && time < 10_000.0 {
            time += intervals[tick % intervals.len()];
            tick += 1;
            world.dispatch(Command::Frame(time));
            for event in world.drain().filter_map(Event::scroll) {
                if let Signal::SetScroll(value) = event.signal {
                    emitted.push(value);
                    let device = (value / 0.5).round();
                    if shown.last().is_none_or(|last| last.1 != device) {
                        shown.push((time, device));
                    }
                }
            }
        }
        let gap = shown
            .windows(2)
            .map(|pair| pair[1].0 - pair[0].0)
            .fold(0.0, f64::max);
        let moves = shown
            .windows(2)
            .map(|pair| (pair[1].1 - pair[0].1, pair[1].0 - pair[0].0))
            .collect();
        (emitted, gap, moves)
    }

    fn never_speeds_up(moves: &[(f64, f64)]) -> bool {
        moves.windows(2).all(|pair| {
            let ((before, span), (after, next)) = (pair[0], pair[1]);
            after == 1.0 || after / next <= before / span + 1e-9
        })
    }

    #[test]
    fn visible_tail_moves_every_frame_without_speeding_up() {
        const FRAME: f64 = 1000.0 / 120.0;
        let (_, late, uneven) = visible_tail(0.5, &[FRAME, FRAME, FRAME, 2.0 * FRAME]);
        assert!(late <= 2.0 * FRAME + 1e-9, "längste Pause {late} ms");
        assert!(never_speeds_up(&uneven), "bei spätem Bild {uneven:?}");
        let (emitted, gap, moves) = visible_tail(0.5, &[FRAME]);
        assert!(gap <= 1000.0 / 120.0 + 1e-9, "längste Pause {gap} ms");
        assert!(
            moves.windows(2).all(|pair| pair[1].0 <= pair[0].0),
            "Schritte {moves:?}"
        );
        assert_eq!(emitted.last().copied(), Some(333.5));
        assert!(emitted.iter().all(|value| (value * 2.0).fract() == 0.0));
        assert!(emitted.windows(2).all(|pair| pair[0] != pair[1]));
        let (_, lenis, _) = visible_tail(0.0, &[FRAME]);
        assert!(lenis < 80.0, "ohne Raster längste Pause {lenis} ms");
    }

    #[test]
    fn late_frames_keep_the_grid_on_the_true_path() {
        let world = |pixel: f64| {
            World::new(
                Options {
                    pixel,
                    ..Options::default()
                },
                Dimensions::new(800.0, 1000.0, 800.0, 40_000.0),
                0.0,
            )
            .expect("gültige Optionen")
        };
        for (hz, late_every) in [(60.0, 5), (90.0, 11), (144.0, 17)] {
            let (mut grid, mut free) = (world(0.5), world(0.0));
            let (mut shown, mut truth, mut worst) = (0.0, 0.0, 0.0f64);
            let mut time = 0.0;
            for tick in 1..2000 {
                time += 1000.0 / hz * if tick % late_every == 0 { 2.0 } else { 1.0 };
                for (world, value) in [(&mut grid, &mut shown), (&mut free, &mut truth)] {
                    if tick % 12 == 1 && tick < 40 {
                        world.dispatch(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[]));
                    }
                    world.dispatch(Command::Frame(time));
                    for event in world.drain().filter_map(Event::scroll) {
                        if let Signal::SetScroll(next) = event.signal {
                            *value = next;
                        }
                    }
                }
                worst = worst.max((shown - truth).abs());
            }
            assert!(
                worst <= 5.0,
                "{hz} Hz, jedes {late_every}. Bild spät: {worst} px neben der Bahn"
            );
        }
    }

    #[test]
    fn pixel_grid_never_overflows_huge_positions() {
        let options = Options {
            infinite: true,
            pixel: 1.0 / 3.0,
            ..Options::default()
        };
        let mut rig = Rig::sized(options, Dimensions::new(800.0, 1000.0, 800.0, 1000.0));
        let request = Request {
            immediate: true,
            ..Request::default()
        };
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(1e308),
            request,
        ));
        assert!(rig.root().actual().is_finite());
        assert!(rig.events().iter().all(|event| match event.signal {
            Signal::SetScroll(value) => value.is_finite(),
            _ => true,
        }));
    }

    #[test]
    fn damped_floor_keeps_pace_and_lands_exactly() {
        let mut animate = Animate::with_pixel(0.5);
        animate.start(0.0, 100.0, Motion::damped(0.1));
        let mut last = 0.0;
        let mut stride = f64::INFINITY;
        let mut frames = 0;
        while let Some(step) = animate.advance(1.0 / 120.0) {
            frames += 1;
            if !step.completed {
                let moved = step.value - last;
                assert!(moved >= 0.5 && moved <= stride && (moved * 2.0).fract() == 0.0);
                stride = moved;
            }
            last = step.value;
            if step.completed {
                break;
            }
        }
        assert_eq!(last, 100.0);
        let mut lenis = Animate::default();
        lenis.start(0.0, 100.0, Motion::damped(0.1));
        let mut lenis_frames = 0;
        while let Some(step) = lenis.advance(1.0 / 120.0) {
            lenis_frames += 1;
            if step.completed {
                break;
            }
        }
        assert!(frames < lenis_frames);
        let options = Options {
            pixel: -0.5,
            ..Options::default()
        };
        assert!(World::new(options, Dimensions::new(800.0, 1000.0, 800.0, 5000.0), 0.0).is_err());
    }

    #[test]
    fn braking_at_the_end_is_an_option_that_lands_exactly() {
        for bad in [f64::NAN, f64::INFINITY, -1.0] {
            let options = Options {
                brake: bad,
                ..Options::default()
            };
            assert!(
                World::new(options, Dimensions::new(800.0, 1000.0, 800.0, 5000.0), 0.0).is_err()
            );
        }
        assert_eq!(Options::default().brake, 8.0);
        let run = |brake: f64| {
            let mut rig = Rig::new(Options {
                brake,
                pixel: 0.0,
                ..Options::default()
            });
            rig.wheel(100.0);
            let mut frames = 0;
            while rig.world.needs_frame() && frames < 500 {
                rig.frames(1);
                frames += 1;
            }
            (rig.root().scroll(), frames)
        };
        let (plain, slow) = run(0.0);
        let (braked, quick) = run(8.0);
        assert_eq!((plain, braked), (100.0, 100.0));
        assert!(quick + 20 < slow, "{quick} gegen {slow}");
    }

    #[test]
    fn fuzz_world_holds_invariants() {
        let rounds = Dice::rounds(300);
        let (_, seen) = chaos(Dice::seed(0x5EED), rounds, true);
        if !cfg!(miri) {
            assert!(
                seen.iter().all(|&count| count > 0),
                "Pfade nicht erreicht (Übernahme, Snap, Anker): {seen:?}"
            );
        }
        println!(
            "fuzz.world runden={rounds} übernahme={} snap={} anker={}",
            seen[0], seen[1], seen[2]
        );
    }

    #[test]
    fn fuzz_curves_stay_finite_and_land() {
        let mut dice = Dice::seed(0xB1);
        let shapes = [Shape::In, Shape::Out, Shape::InOut, Shape::OutIn];
        let jumps = [Jump::Start, Jump::End, Jump::Both, Jump::None];
        let mut stops = Stops::new();
        let mut last = None;
        for round in 0..Dice::rounds(4000) {
            let shape = dice.pick(&shapes);
            let wide = (dice.unit() * 2.0 - 1.0) * 1e3;
            let easing = match dice.below(12) {
                0 => Easing::Power(shape, dice.unit() * 12.0 + 1e-3),
                1 => Easing::Sine(shape),
                2 => Easing::Circ(shape),
                3 => Easing::Expo(shape),
                4 => Easing::Back(shape, wide),
                5 => Easing::Elastic(shape, wide, (dice.unit() * 2.0 - 1.0) * 5.0),
                6 => Easing::Bounce(shape),
                7 => Easing::Steps(dice.below(64) as u32 + 2, dice.pick(&jumps)),
                8 => {
                    let (x1, x2) = (dice.delta(), dice.delta());
                    let bezier = Bezier::new(x1, wide, x2, wide);
                    assert_eq!(bezier.is_some(), x1.is_finite() && x2.is_finite());
                    bezier.map_or(Easing::Linear, Easing::Bezier)
                }
                9 => dice.pick(&[Easing::Smooth, Easing::Smoother]),
                10 => Easing::ExpoScale((dice.unit() * 60.0 - 30.0).exp()),
                _ => {
                    if let Some(handle) = last.take() {
                        assert!(stops.remove(handle));
                    }
                    last = stops.irregular(
                        dice.below(40) as usize + 1,
                        dice.unit() * 4.0,
                        (dice.unit() * 2.0 - 1.0) * 1e9,
                    );
                    last.map_or(Easing::Linear, Easing::Stops)
                }
            };
            assert!(easing.valid(), "Runde {round}: {easing:?}");
            let lands = !matches!(easing, Easing::Steps(_, Jump::Start | Jump::Both));
            if lands {
                assert!(
                    easing.sample(0.0, &stops).abs() <= 1e-9,
                    "Runde {round}: {easing:?} bei 0"
                );
            }
            assert!(
                (easing.sample(1.0, &stops) - 1.0).abs() <= 1e-9,
                "Runde {round}: {easing:?} bei 1"
            );
            for t in [
                dice.unit(),
                dice.delta() * 1e6,
                f64::NAN,
                f64::INFINITY,
                -0.0,
            ] {
                assert!(
                    easing.sample(t, &stops).is_finite(),
                    "Runde {round}: {easing:?} bei {t}"
                );
            }
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "bis zu 60 000 Bilder je Runde")]
    fn fuzz_springs_end_finite_on_target() {
        let mut dice = Dice::seed(0xB2);
        let span = |dice: &mut Dice, low: f64, high: f64| {
            (low.ln() + dice.unit() * (high / low).ln()).exp()
        };
        for round in 0..Dice::rounds(600) {
            let spring = Spring::new(
                span(&mut dice, 1.0, 1e6),
                span(&mut dice, 1e-7, 1e6),
                span(&mut dice, 1e-7, 1e6),
                (dice.unit() * 2.0 - 1.0) * 1e6,
            )
            .expect("endliche Parameter");
            let from = (dice.unit() * 2.0 - 1.0) * 1e7;
            let to = if dice.chance(0.1) {
                from
            } else {
                (dice.unit() * 2.0 - 1.0) * 1e7
            };
            let velocity = (dice.unit() * 2.0 - 1.0) * 1e5;
            let step = dice.pick(&[0.001, 1.0 / 60.0, 0.1, 3.0]);
            let mut animate = Animate::default();
            animate.fling(from, to, velocity, Motion::spring(spring));
            let mut time = 0.0;
            let mut last = None;
            while let Some(frame) = animate.advance(step) {
                time += step;
                assert!(frame.value.is_finite(), "Runde {round}: {spring:?}");
                assert!(animate.velocity().is_finite(), "Runde {round}: {spring:?}");
                last = Some(frame);
            }
            let last = last.expect("Bild");
            assert!(
                last.completed && last.value == to,
                "Runde {round}: {spring:?}"
            );
            assert!(
                time <= Spring::LIMIT + step,
                "Runde {round}: {spring:?} braucht {time}"
            );
            let eased = Easing::Spring(spring);
            for t in [0.0, dice.unit(), 1.0, f64::NAN] {
                assert!(
                    eased.apply(t).is_finite(),
                    "Runde {round}: {spring:?} bei {t}"
                );
            }
        }
    }

    #[test]
    fn fuzz_edges_never_panic() {
        let mut dice = Dice::seed(0xB3);
        let seeds = [
            "#1a2b3c",
            "rgb(1 2 3 / 50%)",
            "hsl(10deg, 20%, 30%)",
            "oklch(0.5 0.1 30)",
            "color(srgb 1 0 0)",
            "oklab(50% -0.1 0.2)",
        ];
        let alphabet = b"#0123456789abcdefgx(),/% .-+e none deg turn rad rgb hsl oklch color";
        for round in 0..Dice::rounds(20_000) {
            let mut bytes: Vec<u8> = if dice.chance(0.5) {
                dice.pick(&seeds).as_bytes().to_vec()
            } else {
                Vec::new()
            };
            for _ in 0..dice.below(12) {
                let byte = if dice.chance(0.7) {
                    alphabet[dice.below(alphabet.len() as u64) as usize]
                } else {
                    dice.below(256) as u8
                };
                if bytes.is_empty() || dice.chance(0.5) {
                    bytes.push(byte);
                } else {
                    let at = dice.below(bytes.len() as u64) as usize;
                    bytes[at] = byte;
                }
            }
            let text = String::from_utf8_lossy(&bytes);
            if let Ok(color) = Color::parse(&text) {
                for space in [Space::Srgb, Space::Linear, Space::Oklab, Space::Oklch] {
                    let channels = color.channels(space);
                    assert!(
                        channels.iter().all(|value| value.is_finite()),
                        "Runde {round}: {text:?}"
                    );
                }
            }
            let mut rows = [0.0; 16];
            for value in &mut rows {
                *value = if dice.chance(0.3) { 0.0 } else { dice.delta() };
            }
            if let Some(matrix) = Matrix::new(rows) {
                if let Some(inverse) = matrix.inverse() {
                    assert!(
                        inverse.rows().iter().all(|value| value.is_finite()),
                        "Runde {round}"
                    );
                }
                if let Some(pose) = matrix.pose() {
                    assert!(pose.iter().all(|value| value.is_finite()), "Runde {round}");
                }
                let _ = matrix.apply([dice.delta(), dice.delta(), dice.delta()]);
            }
            let mut tracker = Tracker::default();
            let mut time = 0.0;
            for _ in 0..dice.below(12) {
                time += dice.delta().abs().min(1e6);
                tracker.push(
                    if dice.chance(0.1) { dice.delta() } else { time },
                    [dice.delta(), dice.delta()],
                );
            }
            assert!(
                tracker.velocity(time).iter().all(|value| value.is_finite()),
                "Runde {round}"
            );
        }
    }

    #[test]
    fn fuzz_lanes_hold_invariants() {
        let mut dice = Dice::seed(0x1A4E);
        let rounds = Dice::rounds(40);
        for round in 0..rounds {
            let mut rig = Rig::new(Options::default());
            let mut live: Vec<Handle> = Vec::new();
            let mut dead: Vec<Handle> = Vec::new();
            for step in 0..200 {
                let pick = |dice: &mut Dice, list: &[Handle]| {
                    if list.is_empty() || dice.chance(0.1) {
                        Handle::from_raw(dice.next())
                    } else {
                        dice.pick(list)
                    }
                };
                let value = [dice.delta(), dice.delta(), dice.delta(), dice.delta()];
                let width = Kind::Vector(dice.below(6) as u8);
                let batch: Vec<Handle> = (0..dice.below(4))
                    .map(|_| {
                        let list = if dice.chance(0.8) { &live } else { &dead };
                        pick(&mut dice, list)
                    })
                    .collect();
                let command: Command<'_> = match dice.below(7) {
                    0 | 1 => LaneCommand::Add {
                        target: dice.below(8) as u32,
                        property: dice.below(8) as u32,
                        kind: dice.pick(&[Kind::Scalar, Kind::Angle, width]),
                        start: value,
                    }
                    .into(),
                    2 => LaneCommand::Set(pick(&mut dice, &live), value).into(),
                    3 => LaneCommand::Remove(pick(&mut dice, &live)).into(),
                    4 => LaneCommand::Set(pick(&mut dice, &dead), value).into(),
                    5 => LaneCommand::RemoveMany(&batch).into(),
                    _ => {
                        rig.now += Rig::FRAME;
                        Command::Frame(rig.now)
                    }
                };
                let context = format!("Runde {round}, Schritt {step}, Befehl {command:?}");
                let reply = rig.send(command);
                match command {
                    Command::Lane(LaneCommand::Add { .. }) => {
                        if let Some(handle) = reply.handle() {
                            live.push(handle);
                        }
                    }
                    Command::Lane(LaneCommand::Remove(handle)) if reply == Reply::NONE => {
                        live.retain(|other| *other != handle);
                        dead.push(handle);
                    }
                    Command::Lane(LaneCommand::RemoveMany(handles)) => {
                        let mut seen: Vec<Handle> = Vec::new();
                        let mut fresh = 0;
                        for handle in handles {
                            if live.contains(handle) && !seen.contains(handle) {
                                seen.push(*handle);
                                fresh += 1;
                            }
                        }
                        let expected = if fresh == handles.len() {
                            Reply::NONE
                        } else {
                            Reply::UNKNOWN
                        };
                        assert_eq!(reply, expected, "Sammelentfernen: {context}");
                        live.retain(|other| !seen.contains(other));
                        dead.extend(seen);
                    }
                    Command::Lane(LaneCommand::Set(handle, _)) if dead.contains(&handle) => {
                        assert_eq!(reply, Reply::UNKNOWN, "veraltete Kennung: {context}");
                    }
                    _ => {}
                }
                let lanes = rig.world.lanes();
                assert_eq!(lanes.len(), live.len(), "{context}");
                assert!(
                    rig.world.values().iter().all(|value| value.is_finite()),
                    "{context}"
                );
                for index in rig.world.changed() {
                    assert!(
                        live.iter().any(|handle| handle.index() == *index),
                        "Änderung an toter Spur {index}: {context}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "feste Prüfsumme über 60 Runden, unter Miri gekürzt im Fuzz-Test"
    )]
    fn golden_trace() {
        let (print, seen) = chaos(Dice::fixed(0x601D_5EED), Fingerprint::ROUNDS, false);
        assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
        assert_eq!(print, Fingerprint::GOLDEN, "Goldspur: {print:#018x}");
    }

    struct Fingerprint {
        value: u64,
    }

    impl Fingerprint {
        const ROUNDS: usize = 60;
        const GOLDEN: u64 = 0xe94e_57b7_41a7_0906;

        fn new() -> Self {
            Self {
                value: 0xCBF2_9CE4_8422_2325,
            }
        }

        fn add(&mut self, bytes: &[u8]) {
            for byte in bytes {
                self.value = (self.value ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3);
            }
        }

        fn event(&mut self, event: &ScrollEvent) {
            self.add(
                format!(
                    "Event {{ source: {:?}, signal: {:?} }}",
                    event.source, event.signal
                )
                .as_bytes(),
            );
        }

        fn number(&mut self, value: f64) {
            self.add(&value.to_bits().to_le_bytes());
        }
    }

    fn chaos(mut dice: Dice, rounds: usize, timed: bool) -> (u64, [usize; 3]) {
        let mut print = Fingerprint::new();
        let urls = [
            "https://a.test/p",
            "https://a.test/p#x",
            "https://a.test/q#%E2%80%A0",
            "https://b.test/p#y",
            "https://a.test/p#%zz",
            "nonsense",
            "",
        ];
        let mut seen = [0usize; 3];
        for round in 0..rounds {
            let start = dice.state;
            let mut options = Options::new(if dice.chance(0.3) {
                Axis::Horizontal
            } else {
                Axis::Vertical
            });
            options.infinite = dice.chance(0.2);
            options.sync_touch = dice.chance(0.4);
            if timed && (start >> 17) & 1 == 1 {
                options.inertia = Inertia::Timed;
            }
            if timed && (start >> 23) & 1 == 1 {
                options.brake = [0.04, 3.0, 40.0, 1e9][(start >> 29) as usize % 4];
            }
            options.smooth_wheel = dice.chance(0.9);
            options.auto_raf = dice.chance(0.3);
            options.contained = dice.chance(0.3);
            options.overscroll = dice.chance(0.8);
            options.auto_toggle = dice.chance(0.2);
            options.ios = dice.chance(0.2);
            options.pixel = dice.pick(&[0.0, 1.0, 0.5, 1.0 / 3.0]);
            options.glide = dice.pick(&[0.0, 0.5, 1.0 / 2.2, 1.0]);
            options.stop_inertia_on_navigate = dice.chance(0.3);
            options.anchors = dice.chance(0.5).then(Request::default);
            options.allow_nested = dice.pick(&[Nesting::Off, Nesting::Native, Nesting::Smooth]);
            options.motion = if dice.chance(0.3) {
                Motion::timed(
                    dice.range(0.0, 5.0),
                    dice.pick(&[Easing::Lenis, Easing::Linear]),
                )
            } else {
                Motion::damped(dice.range(0.01, 1.0))
            };
            let viewport = (dice.range(1.0, 2000.0), dice.range(1.0, 2000.0));
            let dimensions = Dimensions::new(
                viewport.0,
                viewport.1,
                viewport.0 + dice.size(),
                viewport.1 + dice.size(),
            );
            let mut rig = Rig::sized(options, dimensions);
            let mut ceiling = rig.root().limit().max(0.0);
            if dice.chance(0.5) {
                let kind = dice.pick(&[SnapKind::Mandatory, SnapKind::Proximity, SnapKind::Lock]);
                let amount = dice.range(0.0, 500.0);
                let threshold = dice.pick(&[
                    Threshold::Viewport,
                    Threshold::Percent(50.0),
                    Threshold::Absolute(amount),
                ]);
                rig.send(ScrollCommand::SnapInit(SnapOptions {
                    kind,
                    threshold,
                    landing: timed && (start >> 23) & 1 == 1,
                    ..SnapOptions::default()
                }));
            }
            let layers = [dice.layer(1), dice.layer(2), dice.layer(3), dice.layer(4)];
            let aligns = [Align::Start, Align::Center, Align::End];
            for step in 0..200u32 {
                let depth = dice.below(5) as usize;
                let path = &layers[..depth];
                let scope = if dice.chance(0.7) {
                    Scope::Root
                } else {
                    Scope::Nested(1 + dice.below(4))
                };
                let roll = dice.below(20);
                let command: Command<'_> = if matches!(roll, 8 | 9) {
                    rig.now += dice.pick(&[0.0, 1.0, Rig::FRAME, 33.0, 1000.0, 1e5]);
                    Command::Frame(rig.now)
                } else {
                    Command::Scroll(match roll {
                        0..=4 => ScrollCommand::Input(
                            Input::Wheel {
                                dx: dice.delta(),
                                dy: dice.delta(),
                                mode: dice.pick(&[
                                    DeltaMode::Pixel,
                                    DeltaMode::Line,
                                    DeltaMode::Page,
                                ]),
                                ctrl: dice.chance(0.05),
                            },
                            path,
                        ),
                        5 => ScrollCommand::Input(
                            Input::TouchStart {
                                x: dice.range(0.0, 500.0),
                                y: dice.range(0.0, 900.0),
                            },
                            path,
                        ),
                        6 => ScrollCommand::Input(
                            Input::TouchMove {
                                x: dice.range(0.0, 500.0),
                                y: dice.range(0.0, 900.0),
                                cancelable: dice.chance(0.8),
                            },
                            path,
                        ),
                        7 => ScrollCommand::Input(Input::TouchEnd, path),
                        10 => {
                            let value = dice.range(-1e6, 2e6);
                            let element = Element {
                                position: dice.range(-1e6, 1e6),
                                margin: dice.range(0.0, 50.0),
                                padding: dice.range(0.0, 50.0),
                                wrapper: dice.range(-500.0, 500.0),
                            };
                            let target = dice.pick(&[
                                Target::Start,
                                Target::End,
                                Target::Value(value),
                                Target::Element(element),
                            ]);
                            let request = Request {
                                immediate: dice.chance(0.2),
                                lock: dice.chance(0.2),
                                force: dice.chance(0.2),
                                offset: dice.range(-500.0, 500.0),
                                id: Some(step),
                                data: dice.pick(&[UserData::Empty, UserData::Custom(7)]),
                                motion: dice.pick(&[
                                    Motion::default(),
                                    Motion::damped(0.2),
                                    Motion::damped(-0.2),
                                    Motion::timed(0.4, Easing::Lenis),
                                    Motion::timed(-0.5, Easing::Lenis),
                                ]),
                                ..Request::default()
                            };
                            ScrollCommand::ScrollTo(scope, target, request)
                        }
                        11 => {
                            let limit = match scope {
                                Scope::Root => rig.root().limit(),
                                Scope::Nested(id) => {
                                    rig.world.nested(id).map_or(0.0, Engine::limit)
                                }
                            };
                            let value = dice.range(0.0, limit.max(0.0));
                            if dice.chance(0.5) {
                                ScrollCommand::NativeScroll(scope, value)
                            } else {
                                ScrollCommand::Shown(scope, value)
                            }
                        }
                        12 => {
                            let resized = Dimensions::new(
                                viewport.0,
                                viewport.1,
                                viewport.0 + dice.size(),
                                viewport.1 + dice.size(),
                            );
                            if scope == Scope::Root {
                                ceiling = ceiling.max(resized.limit(options.orientation).max(0.0));
                            }
                            if dice.chance(0.5) {
                                ScrollCommand::Resize(scope, resized)
                            } else {
                                ScrollCommand::Measure(scope, resized)
                            }
                        }
                        13 => {
                            let current = dice.pick(&urls);
                            let first = dice.pick(&urls);
                            let second = dice.pick(&urls);
                            let reply = rig.send(ScrollCommand::Click(current, &[first, second]));
                            if reply.contains(Reply::ANCHOR) {
                                seen[2] += 1;
                                ScrollCommand::Anchor(
                                    Target::anchor(rig.world.anchor(), None)
                                        .unwrap_or(Target::Start),
                                )
                            } else {
                                ScrollCommand::Pointer(dice.below(3) as u16, path)
                            }
                        }
                        14 => ScrollCommand::Detach(1 + dice.below(4)),
                        15 => {
                            let reduce = dice.chance(0.5);
                            let selection = Selection {
                                start_x: dice.range(0.0, 500.0),
                                start_y: dice.range(0.0, 900.0),
                                end_x: dice.range(0.0, 500.0),
                                end_y: dice.range(0.0, 900.0),
                            };
                            let clipped = dice.chance(0.5);
                            dice.pick(&[
                                ScrollCommand::ReducedMotion(reduce),
                                ScrollCommand::Selection(Some(selection)),
                                ScrollCommand::Selection(None),
                                ScrollCommand::Overflow(clipped),
                            ])
                        }
                        16 => {
                            let index = dice.range(-3.0, 8.0) as i64;
                            dice.pick(&[
                                ScrollCommand::SnapNext,
                                ScrollCommand::SnapPrevious,
                                ScrollCommand::SnapGoTo(index),
                                ScrollCommand::SnapStart,
                                ScrollCommand::SnapStop,
                            ])
                        }
                        17 => {
                            let value = dice.range(-1e5, 2e6);
                            let rect = SnapRect {
                                top: dice.range(-1e4, 1e6),
                                left: dice.range(-1e4, 1e6),
                                width: dice.range(0.0, 3000.0),
                                height: dice.range(0.0, 3000.0),
                            };
                            let count = 1 + dice.below(3) as usize;
                            let id = dice.below(12) as u32;
                            dice.pick(&[
                                ScrollCommand::SnapAdd(value),
                                ScrollCommand::SnapAddElement(rect, &aligns[..count]),
                                ScrollCommand::SnapUpdate(id, rect),
                                ScrollCommand::SnapRemove(id),
                            ])
                        }
                        18 => ScrollCommand::Viewport(
                            dice.range(1.0, 2000.0),
                            dice.range(1.0, 2000.0),
                        ),
                        _ => dice.pick(&[
                            ScrollCommand::Stop(scope),
                            ScrollCommand::Start(scope),
                            ScrollCommand::Lock(scope),
                            ScrollCommand::Unlock(scope),
                            ScrollCommand::Reset(scope),
                        ]),
                    })
                };
                let reply = rig.send(command);
                print.add(format!("{reply:?}").as_bytes());
                let mut nested = 0;
                for event in rig.world.drain().filter_map(Event::scroll) {
                    nested += usize::from(matches!(event.source, Source::Nested(_)));
                    print.event(&event);
                }
                seen[0] += nested.min(1);
                seen[1] += usize::from(
                    rig.world
                        .snap()
                        .is_some_and(|snap| snap.current().is_some()),
                );
                let context = format!(
                    "Startwert {start:#x}, Runde {round}, Schritt {step}, Befehl {command:?}"
                );
                let root = rig.root();
                for value in [
                    root.animated(),
                    root.target(),
                    root.scroll(),
                    root.velocity(),
                    root.shift(),
                ] {
                    print.number(value);
                }
                assert!(
                    root.shift().is_finite() && root.shift().abs() <= options.glide,
                    "Rest {} bei Gerätepixel {}: {context}",
                    root.shift(),
                    options.glide
                );
                assert!(
                    root.animated().is_finite()
                        && root.target().is_finite()
                        && root.scroll().is_finite()
                        && root.velocity().is_finite(),
                    "nicht endlich: {context}"
                );
                if !options.infinite {
                    for value in [root.animated(), root.target()] {
                        assert!(
                            value >= -1e-6 && value <= ceiling + 1e-6,
                            "außerhalb [0, {ceiling}]: {value}, {context}"
                        );
                    }
                }
                for id in rig.world.nested_ids().collect::<Vec<_>>() {
                    let child = rig.world.nested(id).expect("vorhanden");
                    for value in [child.animated(), child.target(), child.velocity()] {
                        assert!(value.is_finite(), "verschachtelt nicht endlich: {context}");
                    }
                    for value in [child.animated(), child.target()] {
                        assert!(
                            (-1e-6..=2e6).contains(&value),
                            "verschachtelt außerhalb: {value}, {context}"
                        );
                    }
                }
            }
            for scope in [Scope::Root].into_iter().chain(
                rig.world
                    .nested_ids()
                    .map(Scope::Nested)
                    .collect::<Vec<_>>(),
            ) {
                rig.send(ScrollCommand::Unlock(scope));
            }
            let calm = (0..Rig::quiet_limit(&options)).any(|_| {
                for event in rig.frames(1) {
                    print.event(&event);
                }
                print.number(rig.root().animated());
                !rig.world.needs_frame()
            });
            assert!(
                calm && !rig.root().is_smooth(),
                "keine Ruhe: Startwert {start:#x}, Runde {round}, Optionen {options:?}, Ziel {}, Wert {}",
                rig.root().target(),
                rig.root().animated()
            );
            print.number(rig.root().animated());
        }
        (print.value, seen)
    }

    struct Choreo {
        composition: Composition,
        modifiers: usize,
        keys: Vec<Key>,
        duration: f64,
        delay: f64,
        easing: Easing,
        playback: Playback,
    }

    impl Choreo {
        const MODIFIERS: [&'static [Modifier<'static>]; 4] = [
            &[],
            &[Modifier::Clamp(-200.0, 300.0), Modifier::Round(2)],
            &[Modifier::Grid(7.0), Modifier::Wrap(-90.0, 90.0)],
            &[
                Modifier::SnapTo(&[-100.0, 0.0, 40.0, 250.0]),
                Modifier::MapRange([-100.0, 250.0], [0.0, 1.0]),
            ],
        ];

        fn roll(dice: &mut Dice, speed: f64) -> Self {
            let shapes = [Shape::In, Shape::Out, Shape::InOut, Shape::OutIn];
            let easing = |dice: &mut Dice| {
                let shape = dice.pick(&shapes);
                match dice.below(8) {
                    0 => Easing::Linear,
                    1 => Easing::Power(shape, dice.unit() * 4.0 + 1.0),
                    2 => Easing::Sine(shape),
                    3 => Easing::Back(shape, dice.unit() * 3.0),
                    4 => Easing::Elastic(shape, 1.0, 0.3),
                    5 => Easing::Bounce(shape),
                    6 => Easing::Steps(dice.below(8) as u32 + 1, Jump::End),
                    _ => {
                        Easing::Spring(Spring::tuned(dice.unit() * 0.8, 300.0).unwrap_or_default())
                    }
                }
            };
            let mut keys = Vec::new();
            for _ in 0..dice.below(4) + 1 {
                let amount = (dice.unit() - 0.5) * 1000.0;
                let goal = match dice.below(5) {
                    0 => Goal::Current,
                    1 => Goal::Add(amount.into()),
                    2 => Goal::Sub(amount.into()),
                    3 => Goal::Mul((dice.unit() + 0.5).into()),
                    _ => Goal::from(amount),
                };
                let mut key = Key::to(goal);
                if dice.below(3) == 0 {
                    key = key.from((dice.unit() - 0.5) * 100.0);
                }
                if dice.below(2) == 0 {
                    key = key.lasting((dice.unit() * 400.0).round());
                }
                if dice.below(3) == 0 {
                    key = key.after((dice.unit() * 150.0).round());
                }
                if dice.below(3) == 0 {
                    key = key.eased(easing(dice));
                }
                keys.push(key);
            }
            Self {
                composition: Composition::Replace,
                modifiers: dice.below(4) as usize,
                keys,
                duration: (dice.unit() * 600.0).round(),
                delay: (dice.unit() * 200.0).round(),
                easing: easing(dice),
                playback: Playback {
                    repeat: Repeat::Times(dice.below(4) as u32),
                    gap: (dice.unit() * 100.0).round(),
                    alternate: dice.below(2) == 0,
                    reversed: dice.below(3) == 0,
                    speed,
                    easing: (dice.below(3) == 0).then(|| easing(dice)),
                    autoplay: true,
                    duration: 0.0,
                    group: 0,
                    muted: dice.below(10) == 0,
                    frame_rate: (dice.below(4) == 0).then(|| dice.range(1.0, 240.0)),
                },
            }
        }

        fn stage(&self, world: &mut World, lanes: &[Handle]) -> Handle {
            let reply = self.offer(world, lanes);
            Handle::from_raw(reply.id().expect("gültiger Clip"))
        }

        fn offer(&self, world: &mut World, lanes: &[Handle]) -> Reply {
            let track = TrackSpec::new(lanes, &self.keys)
                .lasting(self.duration)
                .after(Stagger::step(self.delay))
                .eased(self.easing)
                .composed(self.composition)
                .modified(Self::MODIFIERS[self.modifiers]);
            let spec = ClipSpec {
                tracks: &[track],
                playback: self.playback,
            };
            world.dispatch(ClipCommand::Create(&spec))
        }

        fn lanes(world: &mut World, count: u64) -> Vec<Handle> {
            (0..count)
                .map(|index| {
                    let reply = world.dispatch(LaneCommand::Add {
                        target: index as u32,
                        property: 0,
                        kind: Kind::Scalar,
                        start: [index as f64 * 3.0, 0.0, 0.0, 0.0],
                    });
                    Handle::from_raw(reply.id().expect("Spur"))
                })
                .collect()
        }

        fn values(world: &World, lanes: &[Handle]) -> Vec<u64> {
            lanes
                .iter()
                .map(|lane| world.lanes().value(*lane).expect("Spur")[0].to_bits())
                .collect()
        }
    }

    #[test]
    fn clips_run_the_same_from_any_host_start_time() {
        let run = |start: f64| {
            let mut world =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let lanes = Choreo::lanes(&mut world, 1);
            world.dispatch(Command::Frame(start));
            let keys = [Key::to(100.0)];
            let tracks = [TrackSpec::new(&lanes, &keys)
                .eased(Easing::Linear)
                .lasting(1000.0)];
            world.dispatch(ClipCommand::Create(&ClipSpec {
                tracks: &tracks,
                playback: Playback::default(),
            }));
            let mut time = start;
            for _ in 0..30 {
                time += 1000.0 / 60.0;
                world.dispatch(Command::Frame(time));
            }
            world.lanes().value(lanes[0]).expect("Spur")[0]
        };
        let origin = run(0.0);
        assert!(origin > 40.0 && origin < 60.0, "{origin}");
        for start in [1.7e12, 1e15] {
            let shifted = run(start);
            assert!(
                (shifted - origin).abs() < 0.5,
                "Start {start:e}: {shifted} statt {origin}"
            );
        }
    }

    #[test]
    fn clip_commands_reject_bad_numbers() {
        let mut world = World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
        world.dispatch(Command::Trace(16));
        let lanes = Choreo::lanes(&mut world, 1);
        let keys = [Key::to(100.0)];
        let good = [TrackSpec::new(&lanes, &keys).eased(Easing::Linear)];
        let clip = Handle::from_raw(
            world
                .dispatch(ClipCommand::Create(&ClipSpec {
                    tracks: &good,
                    playback: Playback {
                        autoplay: false,
                        ..Playback::default()
                    },
                }))
                .id()
                .expect("Clip"),
        );
        assert_eq!(
            world.dispatch(ClipCommand::Seek(clip, f64::NAN)),
            Reply::REJECTED
        );
        assert_eq!(
            world.dispatch(ClipCommand::Rate(clip, f64::INFINITY)),
            Reply::REJECTED
        );
        assert_eq!(world.dispatch(ClipCommand::Seek(clip, 250.0)), Reply::NONE);
        assert_eq!(world.lanes().value(lanes[0]).expect("Spur")[0], 25.0);
        let poison = [Key::to(f64::NAN)];
        let bad = [TrackSpec::new(&lanes, &poison)];
        let spec = ClipSpec {
            tracks: &bad,
            playback: Playback::default(),
        };
        assert_eq!(world.dispatch(ClipCommand::Create(&spec)), Reply::REJECTED);
        assert_eq!(
            world.dispatch(ClipCommand::Seek(Handle::from_raw(7), 1.0)),
            Reply::UNKNOWN
        );
        assert_eq!(world.dispatch(Command::Frame(1e15)), Reply::NONE);
        let names: Vec<&str> = world.trace().entries().map(|entry| entry.name).collect();
        assert_eq!(
            names,
            [
                "trace.set",
                "lane.add",
                "clip.create",
                "clip.seek",
                "clip.rate",
                "clip.seek",
                "clip.create",
                "clip.seek",
                "world.frame"
            ]
        );
        assert_eq!(
            world.clip(clip).map(|clip| clip.playhead().current_time()),
            Some(250.0)
        );
        assert!(world.drain().any(|event| event.clip().is_some()));
    }

    #[test]
    fn fuzz_clips_end_and_stay_finite() {
        let mut dice = Dice::seed(0xC1);
        for round in 0..Dice::rounds(300) {
            let mut world =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let count = dice.below(3) + 1;
            let lanes = Choreo::lanes(&mut world, count);
            let speed = dice.pick(&[0.25, 0.5, 1.0, 2.0, 4.0]);
            let mut choreo = Choreo::roll(&mut dice, speed);
            choreo.composition =
                dice.pick(&[Composition::Replace, Composition::Blend, Composition::None]);
            let clip = choreo.stage(&mut world, &lanes);
            let mut other = Choreo::roll(&mut dice, speed);
            other.composition = dice.pick(&[Composition::Replace, Composition::Blend]);
            let rival = other.stage(&mut world, &lanes);
            let head = *world.clip(clip).expect("Clip").playhead();
            let opponent = *world.clip(rival).expect("Clip").playhead();
            let limit = (head.duration().expect("endlich") + head.delay())
                .max(opponent.duration().expect("endlich") + opponent.delay())
                / speed
                + 1000.0;
            let mut time = 0.0;
            let mut completed = 0;
            loop {
                world.dispatch(Command::Frame(time));
                if dice.below(50) == 0 {
                    assert_eq!(
                        world.dispatch(ClipCommand::Seek(clip, f64::NAN)),
                        Reply::REJECTED
                    );
                }
                completed += world
                    .drain()
                    .filter(|event| {
                        event
                            .clip()
                            .is_some_and(|found| found.signal == ClipSignal::Completed)
                    })
                    .count();
                for lane in &lanes {
                    let value = world.lanes().value(*lane).expect("Spur")[0];
                    assert!(value.is_finite(), "Runde {round}: {value}");
                }
                if [clip, rival]
                    .iter()
                    .all(|id| world.clip(*id).expect("Clip").playhead().stage() == Stage::Done)
                {
                    break;
                }
                assert!(time <= limit, "Runde {round} endet nicht: {head:?}");
                time += (dice.unit() * 100.0).round() + 1.0;
            }
            let loud = [&choreo, &other]
                .iter()
                .filter(|choreo| !choreo.playback.muted)
                .count();
            assert_eq!(completed, loud, "Runde {round}");
            assert!(!world.needs_frame());
        }
    }

    #[test]
    fn a_jump_equals_a_fresh_run() {
        let mut dice = Dice::seed(0xC2);
        for round in 0..Dice::rounds(300) {
            let choreo = Choreo::roll(&mut dice, 1.0);
            let count = dice.below(3) + 1;
            let mut fresh =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let fresh_lanes = Choreo::lanes(&mut fresh, count);
            let fresh_clip = choreo.stage(&mut fresh, &fresh_lanes);
            let head = *fresh.clip(fresh_clip).expect("Clip").playhead();
            let end = (head.duration().expect("endlich") + head.delay()) * 1.2 * dice.unit();
            let mut time = 0.0;
            while time < end {
                fresh.dispatch(Command::Frame(time));
                time += (dice.unit() * 40.0).round() + 1.0;
            }
            fresh.dispatch(Command::Frame(time));
            let reached = *fresh.clip(fresh_clip).expect("Clip").playhead();
            let mut jumped =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let jumped_lanes = Choreo::lanes(&mut jumped, count);
            let jumped_clip = choreo.stage(&mut jumped, &jumped_lanes);
            for _ in 0..dice.below(4) {
                let anywhere = (dice.unit() * 1.5 - 0.25) * head.duration().unwrap_or(0.0);
                jumped.dispatch(ClipCommand::Seek(jumped_clip, anywhere));
            }
            jumped.dispatch(ClipCommand::Seek(jumped_clip, reached.current_time()));
            let landed = *jumped.clip(jumped_clip).expect("Clip").playhead();
            assert_eq!(
                Choreo::values(&fresh, &fresh_lanes),
                Choreo::values(&jumped, &jumped_lanes),
                "Runde {round} bei {}",
                reached.current_time()
            );
            assert_eq!(
                (landed.round(), landed.iteration_progress().to_bits()),
                (reached.round(), reached.iteration_progress().to_bits()),
                "Runde {round}"
            );
        }
    }

    #[test]
    fn fuzz_followers_and_groups_settle() {
        let mut dice = Dice::seed(0xC3);
        let mut seen = [false; 4];
        for round in 0..Dice::rounds(120) {
            let mut world =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let count = dice.below(3) + 1;
            let lanes = Choreo::lanes(&mut world, count);
            let mut followers: Vec<Handle> = Vec::new();
            let mut time = 0.0;
            for step in 0..120 {
                let lane = lanes[dice.below(count) as usize];
                let group = dice.below(3) as u32;
                match dice.below(8) {
                    0 => {
                        let motion = match dice.below(3) {
                            0 => Motion::damped(dice.unit() * 0.4 + 0.02),
                            1 => Motion::timed(dice.unit(), Easing::Power(Shape::InOut, 2.0)),
                            _ => Motion::spring(
                                Spring::tuned(dice.unit() * 0.9, 300.0).unwrap_or_default(),
                            ),
                        };
                        let reply = world.dispatch(FollowCommand::Motion {
                            lane,
                            channel: 0,
                            motion,
                            group,
                        });
                        followers.extend(reply.id().map(Handle::from_raw));
                    }
                    1 if !followers.is_empty() => {
                        let follower = followers[dice.below(followers.len() as u64) as usize];
                        seen[0] |= world
                            .dispatch(FollowCommand::Set(follower, (dice.unit() - 0.5) * 1e4))
                            .is_none();
                    }
                    2 => {
                        let entries: Vec<(Handle, f64)> =
                            followers.iter().map(|id| (*id, dice.delta())).collect();
                        world.dispatch(FollowCommand::Define(group, &entries));
                        seen[1] |= world.dispatch(FollowCommand::Go(group)).is_none()
                            && !entries.is_empty();
                    }
                    3 => {
                        let command = dice.pick(&[
                            GroupCommand::Pause(group),
                            GroupCommand::Resume(group),
                            GroupCommand::Revert(group),
                            GroupCommand::Remove(group),
                        ]);
                        seen[2] |= world.dispatch(command).is_none();
                    }
                    4 => {
                        let mut choreo = Choreo::roll(&mut dice, 1.0);
                        choreo.playback.group = group;
                        choreo.composition = dice.pick(&[Composition::Replace, Composition::Blend]);
                        let reply = choreo.offer(&mut world, &lanes);
                        assert!(
                            reply.id().is_some() || reply == Reply::REJECTED,
                            "Runde {round}"
                        );
                    }
                    _ => {}
                }
                time += (dice.unit() * 40.0).round() + 1.0;
                world.dispatch(Command::Frame(time));
                world.drain().count();
                for lane in &lanes {
                    let value = world.lanes().value(*lane).expect("Spur")[0];
                    assert!(value.is_finite(), "Runde {round}, Schritt {step}: {value}");
                }
            }
            for group in 1..3 {
                world.dispatch(GroupCommand::Remove(group));
            }
            for _ in 0..20_000 {
                if !world.needs_frame() {
                    break;
                }
                time += 50.0;
                world.dispatch(Command::Frame(time));
                world.drain().count();
            }
            if !world.needs_frame() {
                seen[3] = true;
                let still = Choreo::values(&world, &lanes);
                world.dispatch(Command::Frame(time + 16.0));
                assert_eq!(Choreo::values(&world, &lanes), still, "Runde {round}: Ruhe");
            } else {
                panic!("Runde {round} kommt nicht zur Ruhe");
            }
        }
        assert!(
            seen.iter().all(|hit| *hit),
            "nicht alle Wege erreicht: {seen:?}"
        );
    }

    fn fling_length(inertia: Inertia, hertz: u32, pause_ms: f64) -> f64 {
        const SPEED: f64 = 2.0;
        const LASTING_MS: f64 = 250.0;
        const ORIGIN: f64 = 4000.0;
        let options = Options {
            sync_touch: true,
            inertia,
            ..Options::default()
        };
        let mut world = World::new(
            options,
            Dimensions::new(800.0, 1000.0, 800.0, 100_000.0),
            0.0,
        )
        .expect("Welt");
        let step = 1000.0 / f64::from(hertz);
        let frames = (LASTING_MS / step).round() as u32;
        let mut now = 1000.0;
        world.dispatch(Command::Frame(now));
        world.dispatch(ScrollCommand::Input(
            Input::TouchStart { x: 0.0, y: ORIGIN },
            &[],
        ));
        for index in 1..=frames {
            let y = ORIGIN - SPEED * step * f64::from(index);
            world.dispatch(ScrollCommand::Input(
                Input::TouchMove {
                    x: 0.0,
                    y,
                    cancelable: true,
                },
                &[],
            ));
            now += step;
            world.dispatch(Command::Frame(now));
        }
        let mut waited = 0.0;
        while waited < pause_ms {
            waited += step;
            now += step;
            world.dispatch(Command::Frame(now));
        }
        let before = world.root().target();
        world.dispatch(ScrollCommand::Input(Input::TouchEnd, &[]));
        world.root().target() - before
    }

    #[test]
    fn timed_inertia_is_the_same_at_every_frame_rate() {
        let lengths = |inertia| [60, 120, 144].map(|hertz| fling_length(inertia, hertz, 0.0));
        let timed = lengths(Inertia::Timed);
        for length in timed {
            assert!(
                (length - timed[0]).abs() <= timed[0] * 0.01 && length > 100.0,
                "{timed:?}"
            );
        }
        let lenis = lengths(Inertia::Lenis);
        assert!(
            lenis[1] < lenis[0] * 0.5,
            "Lenis hängt an der Bildrate: {lenis:?}"
        );
        assert!(
            (timed[0] - lenis[0]).abs() <= lenis[0] * 0.05,
            "bei 60 Hz wie Lenis: {timed:?} {lenis:?}"
        );
        assert!(
            fling_length(Inertia::Timed, 120, 300.0).abs() < 1e-9,
            "stillgehaltener Finger wirft nicht"
        );
    }

    struct Gaze {
        rig: Rig,
    }

    impl Gaze {
        const START: f64 = 2000.0;
        const SIZE: f64 = 500.0;
        const FROM: f64 = 1000.0;
        const DISTANCE: f64 = 1500.0;

        fn new() -> Self {
            Self {
                rig: Rig::new(Options::default()),
            }
        }

        fn add(&mut self, spec: WatchSpec) -> Handle {
            let reply = self.rig.send(WatchCommand::Add(&spec));
            Handle::from_raw(reply.id().expect("Beobachter"))
        }

        fn jump(&mut self, to: f64) -> Vec<WatchEvent> {
            self.rig.send(ScrollCommand::ScrollTo(
                Scope::Root,
                Target::Value(to),
                Request {
                    immediate: true,
                    ..Request::default()
                },
            ));
            self.step(1)
        }

        fn step(&mut self, frames: usize) -> Vec<WatchEvent> {
            let mut events = Vec::new();
            for _ in 0..frames {
                self.rig.now += Rig::FRAME;
                self.rig.world.dispatch(Command::Frame(self.rig.now));
                events.extend(self.rig.world.drain().filter_map(Event::watch));
            }
            events
        }

        fn signals(events: &[WatchEvent]) -> Vec<WatchSignal> {
            events.iter().map(|event| event.signal).collect()
        }

        fn progress(&self, watch: Handle) -> f64 {
            self.rig.world.watch(watch).expect("Beobachter").progress()
        }
    }

    #[test]
    fn watch_reports_progress_and_crossings() {
        let mut gaze = Gaze::new();
        let watch = gaze.add(WatchSpec::new(Gaze::START, Gaze::SIZE));
        assert!(gaze.rig.world.needs_frame());
        assert_eq!(Gaze::signals(&gaze.step(1)), [WatchSignal::Progress(0.0)]);
        assert!(!gaze.rig.world.needs_frame());
        assert_eq!(
            gaze.rig.world.watch(watch).expect("Beobachter").span(),
            (Gaze::FROM, Gaze::FROM + Gaze::DISTANCE)
        );
        assert_eq!(
            Gaze::signals(&gaze.jump(1750.0)),
            [
                WatchSignal::Enter { backward: false },
                WatchSignal::Progress(0.5)
            ]
        );
        assert!(gaze.step(3).is_empty(), "nur bei Änderung");
        assert_eq!(
            Gaze::signals(&gaze.jump(5000.0)),
            [
                WatchSignal::Leave { backward: false },
                WatchSignal::Progress(1.0)
            ]
        );
        assert_eq!(
            Gaze::signals(&gaze.jump(0.0)),
            [
                WatchSignal::Enter { backward: true },
                WatchSignal::Leave { backward: true },
                WatchSignal::Progress(0.0)
            ]
        );
        assert_eq!(
            Gaze::signals(&gaze.jump(9000.0)),
            [
                WatchSignal::Enter { backward: false },
                WatchSignal::Leave { backward: false },
                WatchSignal::Progress(1.0)
            ]
        );
    }

    #[test]
    fn watch_sees_the_position_below_the_pixel() {
        let mut gaze = Gaze {
            rig: Rig::new(Options {
                pixel: 0.0,
                ..Options::default()
            }),
        };
        let watch = gaze.add(WatchSpec::new(Gaze::START, Gaze::SIZE));
        gaze.jump(1000.0);
        gaze.rig.wheel(333.0);
        let mut fractional = false;
        for _ in 0..40 {
            gaze.step(1);
            let position = gaze.rig.root().animated();
            let expected = ((position - Gaze::FROM) / Gaze::DISTANCE).clamp(0.0, 1.0);
            assert_eq!(gaze.progress(watch), expected);
            fractional |= position.fract() != 0.0;
        }
        assert!(fractional);
    }

    #[test]
    fn watch_without_distance_is_a_step() {
        let mut gaze = Gaze::new();
        let spec = WatchSpec {
            enter: Edge::new(Side::Start, Side::Start),
            leave: Edge::new(Side::Start, Side::Start),
            ..WatchSpec::new(500.0, 100.0)
        };
        let watch = gaze.add(spec);
        gaze.step(1);
        gaze.jump(499.0);
        assert_eq!(gaze.progress(watch), 0.0);
        assert_eq!(
            Gaze::signals(&gaze.jump(500.0)),
            [
                WatchSignal::Enter { backward: false },
                WatchSignal::Leave { backward: false },
                WatchSignal::Progress(1.0)
            ]
        );
    }

    #[test]
    fn edges_clamp_to_the_page_and_take_offsets() {
        let page = 10_000.0;
        assert_eq!(
            Edge::new(Side::End, Side::Min).position(100.0, 50.0, 1000.0, page),
            0.0
        );
        assert_eq!(
            Edge::new(Side::Start, Side::Max).position(12_000.0, 50.0, 1000.0, page),
            page
        );
        assert_eq!(
            Edge::new(Side::Center, Side::Center).position(3000.0, 200.0, 1000.0, page),
            2600.0
        );
        assert_eq!(
            Edge::new(Side::Percent(25.0), Side::Pixels(10.0))
                .position(3000.0, 200.0, 1000.0, page),
            2760.0
        );
        let shifted = Edge {
            container: Mark::at(Side::End).shifted(Offset::Minus(100.0)),
            target: Mark::at(Side::End).shifted(Offset::Times(0.5)),
        };
        assert_eq!(shifted.position(3000.0, 200.0, 1000.0, page), 2200.0);
    }

    #[test]
    fn smooth_coupling_lags_lands_and_rests() {
        let mut gaze = Gaze::new();
        let watch = gaze.add(WatchSpec {
            coupling: Coupling::Smooth(Motion::damped(0.2)),
            ..WatchSpec::new(Gaze::START, Gaze::SIZE)
        });
        gaze.step(1);
        gaze.jump(1750.0);
        let first = gaze.progress(watch);
        assert!(first > 0.0 && first < 0.2, "{first}");
        assert!(gaze.rig.world.needs_frame());
        let events = gaze.step(200);
        assert_eq!(gaze.progress(watch), 0.5);
        let complete = events
            .iter()
            .filter(|event| event.signal == WatchSignal::SyncComplete)
            .count();
        assert_eq!(complete, 1);
        assert!(!gaze.rig.world.needs_frame());
        assert!(gaze.step(3).is_empty());
        gaze.rig.now += 60_000.0;
        gaze.jump(2500.0);
        let after = gaze.progress(watch);
        assert!(after < 0.75, "eine Pause wird nicht nachgeholt: {after}");
    }

    #[test]
    fn smooth_coupling_survives_new_measures() {
        let mut gaze = Gaze::new();
        let watch = gaze.add(WatchSpec {
            coupling: Coupling::Smooth(Motion::damped(0.2)),
            ..WatchSpec::new(Gaze::START, 99_000.0)
        });
        gaze.step(1);
        gaze.jump(5000.0);
        gaze.step(3);
        let before = gaze.progress(watch);
        gaze.rig
            .send(WatchCommand::Update(watch, Gaze::START, Gaze::SIZE));
        gaze.step(1);
        let after = gaze.progress(watch);
        assert!(after > before && after < 0.5, "{before} -> {after}");
        gaze.step(300);
        assert_eq!(gaze.progress(watch), 1.0);
        assert!(!gaze.rig.world.needs_frame());
    }

    #[test]
    fn eased_and_silent_coupling() {
        let mut gaze = Gaze::new();
        let eased = gaze.add(WatchSpec {
            coupling: Coupling::Eased(Easing::Power(Shape::In, 2.0)),
            ..WatchSpec::new(Gaze::START, Gaze::SIZE)
        });
        let silent = gaze.add(WatchSpec {
            coupling: Coupling::Off,
            ..WatchSpec::new(Gaze::START, Gaze::SIZE)
        });
        gaze.step(1);
        let events = gaze.jump(1750.0);
        assert_eq!(gaze.progress(eased), 0.25);
        assert!(
            events
                .iter()
                .filter(|event| event.watch == silent)
                .all(|event| matches!(event.signal, WatchSignal::Enter { .. }))
        );
    }

    #[test]
    fn watch_once_is_done_after_passing() {
        let mut gaze = Gaze::new();
        let watch = gaze.add(WatchSpec {
            once: true,
            ..WatchSpec::new(Gaze::START, Gaze::SIZE)
        });
        gaze.step(1);
        let events = gaze.jump(3000.0);
        assert_eq!(Gaze::signals(&events).last(), Some(&WatchSignal::Done));
        assert!(gaze.rig.world.watch(watch).expect("Beobachter").is_done());
        assert!(gaze.jump(0.0).is_empty());
        assert!(gaze.jump(3000.0).is_empty());
        gaze.rig.send(WatchCommand::Update(watch, 5000.0, 100.0));
        assert!(gaze.rig.world.needs_frame());
        assert!(!gaze.step(1).is_empty(), "neue Maße beleben ihn");
    }

    #[test]
    fn watches_report_in_scroll_direction() {
        let mut gaze = Gaze::new();
        let late = gaze.add(WatchSpec::new(5000.0, 100.0));
        let early = gaze.add(WatchSpec::new(2000.0, 100.0));
        gaze.step(1);
        let order = |events: &[WatchEvent]| {
            let mut ids: Vec<Handle> = events.iter().map(|event| event.watch).collect();
            ids.dedup();
            ids
        };
        assert_eq!(order(&gaze.jump(9000.0)), [early, late]);
        assert_eq!(order(&gaze.jump(0.0)), [late, early]);
    }

    #[test]
    fn watch_commands_are_checked() {
        let mut gaze = Gaze::new();
        let good = WatchSpec::new(0.0, 1.0);
        for bad in [
            WatchSpec {
                start: f64::NAN,
                ..good
            },
            WatchSpec { size: -1.0, ..good },
            WatchSpec {
                enter: Edge::new(Side::Percent(f64::INFINITY), Side::Start),
                ..good
            },
            WatchSpec {
                coupling: Coupling::Smooth(Motion::damped(f64::NAN)),
                ..good
            },
        ] {
            assert_eq!(gaze.rig.send(WatchCommand::Add(&bad)), Reply::REJECTED);
        }
        let watch = gaze.add(good);
        assert_eq!(gaze.rig.send(WatchCommand::Remove(watch)), Reply::NONE);
        assert_eq!(gaze.rig.send(WatchCommand::Remove(watch)), Reply::UNKNOWN);
        assert_eq!(
            gaze.rig.send(WatchCommand::Update(watch, 1.0, 1.0)),
            Reply::UNKNOWN
        );
        for _ in 0..4096 {
            gaze.add(good);
        }
        assert_eq!(gaze.rig.send(WatchCommand::Add(&good)), Reply::REJECTED);
        let mut gaze = Gaze::new();
        gaze.add(WatchSpec {
            scope: Scope::Nested(77),
            ..good
        });
        assert!(gaze.step(2).is_empty());
        assert!(!gaze.rig.world.needs_frame());
    }

    #[test]
    fn groups_pause_and_remove_watches() {
        let mut gaze = Gaze::new();
        let watch = gaze.add(WatchSpec {
            group: 3,
            ..WatchSpec::new(Gaze::START, Gaze::SIZE)
        });
        gaze.step(1);
        gaze.rig.send(GroupCommand::Pause(3));
        assert!(gaze.jump(1750.0).is_empty());
        gaze.rig.send(GroupCommand::Resume(3));
        assert!(gaze.rig.world.needs_frame());
        gaze.step(1);
        assert_eq!(gaze.progress(watch), 0.5);
        gaze.rig.send(GroupCommand::Remove(3));
        assert!(gaze.rig.world.watch(watch).is_none());
    }

    #[test]
    fn fuzz_watches_stay_finite_and_rest() {
        let mut dice = Dice::seed(0xC4);
        let sides = [
            Side::Start,
            Side::Center,
            Side::End,
            Side::Min,
            Side::Max,
            Side::Percent(30.0),
            Side::Pixels(-50.0),
        ];
        for round in 0..Dice::rounds(100) {
            let mut gaze = Gaze::new();
            let mut watches = Vec::new();
            for _ in 0..dice.below(6) + 1 {
                let spec = WatchSpec {
                    enter: Edge::new(dice.pick(&sides), dice.pick(&sides)),
                    leave: Edge::new(dice.pick(&sides), dice.pick(&sides)),
                    coupling: dice.pick(&[
                        Coupling::Off,
                        Coupling::Direct,
                        Coupling::Smooth(Motion::damped(0.05)),
                        Coupling::Smooth(Motion::timed(0.3, Easing::Linear)),
                        Coupling::Smooth(Motion::spring(Spring::default())),
                    ]),
                    once: dice.chance(0.2),
                    ..WatchSpec::new(dice.delta(), dice.delta().abs())
                };
                watches.push(gaze.add(spec));
            }
            for _ in 0..80 {
                match dice.below(5) {
                    0 => {
                        gaze.rig.wheel(dice.delta());
                    }
                    1 => {
                        gaze.jump(dice.range(-100.0, 12_000.0));
                    }
                    2 => {
                        let watch = watches[dice.below(watches.len() as u64) as usize];
                        gaze.rig.send(WatchCommand::Update(
                            watch,
                            dice.delta(),
                            dice.delta().abs(),
                        ));
                    }
                    _ => {}
                }
                gaze.step(dice.below(4) as usize + 1);
                for watch in &watches {
                    let watch = gaze.rig.world.watch(*watch).expect("Beobachter");
                    assert!(
                        (0.0..=1.0).contains(&watch.raw()) && watch.progress().is_finite(),
                        "Runde {round}: {watch:?}"
                    );
                }
            }
            let calm = (0..Rig::QUIET_LIMIT).any(|_| {
                gaze.step(1);
                !gaze.rig.world.needs_frame()
            });
            assert!(calm, "Runde {round}: keine Ruhe");
        }
    }

    struct Fingers;

    impl Fingers {
        const LONGEST_REST: usize = 8000;

        fn spec<'a>(dice: &mut Dice, points: &'a [f64]) -> DragSpec<'a> {
            let snap = [(); 2].map(|_| match dice.below(4) {
                0 => DragSnap::Grid {
                    step: dice.pick(&[1.0, 33.0, 1e-9, 1e12, 0.0, -1.0]),
                    origin: dice.range(-50.0, 50.0),
                },
                1 => DragSnap::Points(&points[..dice.below(points.len() as u64 + 1) as usize]),
                _ => DragSnap::Free,
            });
            DragSpec {
                start: [Self::value(dice), Self::value(dice)],
                axis: dice.pick(&[
                    DragAxis::Both,
                    DragAxis::Horizontal,
                    DragAxis::Vertical,
                    DragAxis::Dominant,
                ]),
                bounds: Self::bounds(dice),
                rubber: dice.pick(&[
                    Rubber::default(),
                    Rubber::HARD,
                    Rubber::new(1.0, Rubber::WIDEST).expect("weit"),
                    Rubber::new(1e-9, 5.0).expect("zäh"),
                ]),
                snap,
                throw: Throw {
                    decay: dice.pick(&[
                        Decay::Exponential(0.325),
                        Decay::Exponential(4.0),
                        Decay::Exponential(1e12),
                        Decay::Brake(2000.0),
                        Decay::Brake(1.0),
                        Decay::Brake(0.0),
                    ]),
                    spring: dice.pick(&[
                        Rubber::recoil(),
                        Spring::default(),
                        Spring::new(1.0, 1e6, 1e-7, 0.0).expect("Feder"),
                        Spring::new(1.0, 1.0, 1e6, 0.0).expect("Feder"),
                    ]),
                    fastest: dice.pick(&[0.0, 2.0, 20.0, Throw::FASTEST, -1.0]),
                    slowest: dice.pick(&[0.0, 0.0, 1.0, 30.0, -1.0]),
                    multiplier: dice.pick(&[1.0, 1.0, 0.0, 2.5, Throw::FASTEST, -1.0]),
                },
                edge: dice.chance(0.3).then(|| DragEdge {
                    min: [0.0, 0.0],
                    max: [dice.range(0.0, 500.0), 400.0],
                    zone: dice.pick(&[1.0, 20.0, 900.0, 0.0]),
                    speed: dice.pick(&[0.0, 900.0, DragEdge::FASTEST]),
                }),
                group: dice.below(3) as u32,
                modifier: dice
                    .chance(0.2)
                    .then_some((|value: f64| value.round()) as fn(f64) -> f64),
            }
        }

        fn value(dice: &mut Dice) -> f64 {
            if dice.chance(0.05) {
                dice.pick(&[
                    f64::NAN,
                    f64::INFINITY,
                    Contact::REACH,
                    -Contact::REACH,
                    1e13,
                    f64::MIN_POSITIVE,
                ])
            } else {
                dice.range(-600.0, 600.0)
            }
        }

        fn bounds(dice: &mut Dice) -> Option<DragBounds> {
            dice.chance(0.7).then(|| {
                let low = [Self::value(dice), Self::value(dice)];
                let mut high = [0, 1].map(|axis| low[axis] + dice.pick(&[0.0, 1.0, 100.0, 900.0]));
                if dice.chance(0.05) {
                    high[0] = low[0] - 1.0;
                }
                DragBounds::new(low, high)
            })
        }

        fn contact(dice: &mut Dice, clock: &mut f64) -> Contact {
            *clock += dice.pick(&[0.0, 1.0, 4.0, 8.0, 16.0, 40.0, 300.0]);
            let time = if dice.chance(0.05) {
                dice.pick(&[*clock - 500.0, f64::NAN, 1e300, -1.0])
            } else {
                *clock
            };
            let contact = Contact::new(
                dice.below(2) as u32 + 1,
                time,
                Self::value(dice),
                Self::value(dice),
            );
            if dice.chance(0.5) {
                contact.touch()
            } else {
                contact
            }
        }
    }

    #[test]
    fn fuzz_recognizers_hold_invariants() {
        let mut seen = [0usize; 7];
        for round in 0..Dice::rounds(150) {
            let mut dice = Dice::seed(0xD3 + round as u64 * 0x1_0001);
            let mut rig = Rig::new(Options::default());
            let mut handles: Vec<Handle> = Vec::new();
            let mut clock = 0.0;
            for step in 0..300u32 {
                let context = format!("Runde {round}, Schritt {step}");
                if handles.len() < 3 {
                    let spec = RecognizerSpec {
                        press_ms: dice.pick(&[1.0, 50.0, 500.0, 0.0]),
                        double_ms: dice.pick(&[0.0, 300.0, RecognizerSpec::LONGEST_MS]),
                        swipe_distance: dice.pick(&[1.0, 40.0, 1e13]),
                        swipe_speed: dice.pick(&[0.0, 0.3, 100.0]),
                        group: dice.below(3) as u32,
                    };
                    if let Some(handle) = rig.send(RecognizerCommand::Add(spec)).handle() {
                        handles.push(handle);
                    }
                    continue;
                }
                let handle = dice.pick(&handles);
                let mut contact = Fingers::contact(&mut dice, &mut clock);
                if dice.chance(0.6) {
                    contact.x = dice.pick(&[0.0, 2.0, 30.0, 200.0]);
                    contact.y = dice.pick(&[0.0, 2.0, 30.0, 200.0]);
                }
                let command = match dice.below(14) {
                    0..=2 => RecognizerCommand::Down(handle, contact),
                    3..=7 => RecognizerCommand::Move(handle, contact),
                    8..=11 => RecognizerCommand::Up(handle, contact),
                    12 => RecognizerCommand::Cancel(handle),
                    _ => {
                        for _ in 0..dice.below(3) {
                            rig.send(RecognizerCommand::Cancel(handle));
                            clock += dice.pick(&[0.0, 5.0, 40.0]);
                            let tap = Contact::new(1, clock, 2.0, 2.0);
                            rig.send(RecognizerCommand::Down(handle, tap));
                            rig.send(RecognizerCommand::Up(handle, tap));
                            rig.send(RecognizerCommand::Down(handle, tap));
                            rig.send(RecognizerCommand::Up(handle, tap));
                        }
                        RecognizerCommand::Move(handle, contact)
                    }
                };
                rig.send(command);
                if dice.chance(0.03) {
                    let group = dice.below(3) as u32;
                    rig.send(dice.pick(&[
                        GroupCommand::Pause(group),
                        GroupCommand::Resume(group),
                        GroupCommand::Resume(group),
                        GroupCommand::Remove(group),
                    ]));
                    handles.retain(|handle| rig.world.recognizer(*handle).is_some());
                }
                if dice.chance(0.2) {
                    rig.now = rig.now.max(clock);
                    rig.frames(dice.below(40) as usize + 1);
                }
                for event in rig.world.drain().filter_map(Event::recognizer) {
                    match event.signal {
                        RecognizerSignal::Tap(_) => seen[0] += 1,
                        RecognizerSignal::DoubleTap(_) => seen[1] += 1,
                        RecognizerSignal::LongPress(_) => seen[2] += 1,
                        RecognizerSignal::Swipe { velocity, .. } => {
                            assert!(velocity.iter().all(|v| v.is_finite()), "{context}");
                            seen[3] += 1;
                        }
                        RecognizerSignal::Pinch { scale, center } => {
                            assert!(
                                scale.is_finite()
                                    && scale > 0.0
                                    && center.iter().all(|v| v.is_finite()),
                                "{context}: {scale}"
                            );
                            seen[4] += 1;
                        }
                        RecognizerSignal::Turn { degrees, .. } => {
                            assert!(degrees.is_finite(), "{context}");
                            seen[5] += 1;
                        }
                    }
                }
                for handle in &handles {
                    if let Some(found) = rig.world.recognizer(*handle) {
                        assert!(found.fingers() <= 2, "{context}");
                        assert!(found.scale().is_none() || found.fingers() == 2, "{context}");
                    }
                }
            }
            for handle in &handles {
                for pointer in 1..=2 {
                    let late = Contact::new(pointer, clock - 1.0, 0.0, 0.0).touch();
                    rig.send(RecognizerCommand::Up(*handle, late));
                }
                if let Some(found) = rig.world.recognizer(*handle) {
                    assert_eq!(found.fingers(), 0, "Runde {round}: Finger hängt");
                }
                rig.send(RecognizerCommand::Cancel(*handle));
            }
            if !rig.world.needs_frame() {
                seen[6] += 1;
            }
            assert!(!rig.world.needs_frame(), "Runde {round}");
        }
        if !cfg!(miri) {
            assert!(
                seen.iter().all(|&count| count > 0),
                "Pfade nicht erreicht (Tippen, Doppelt, Lang, Wisch, Zoom, Drehung, Ruhe): {seen:?}"
            );
        }
    }

    #[test]
    fn fuzz_drags_hold_invariants() {
        let mut dice = Dice::seed(0xD1);
        let points = [250.0, -100.0, 0.0, 40.0, 41.0, 600.0];
        let mut seen = [0usize; 7];
        for round in 0..Dice::rounds(150) {
            let mut rig = Rig::new(Options::default());
            let mut handles: Vec<Handle> = Vec::new();
            let mut clock = 0.0;
            for step in 0..300 {
                if handles.len() < 3 || dice.chance(0.02) {
                    let spec = Fingers::spec(&mut dice, &points);
                    if let Some(handle) = rig.send(DragCommand::Add(&spec)).handle() {
                        handles.push(handle);
                    }
                }
                let handle = if handles.is_empty() || dice.chance(0.02) {
                    Handle::from_raw(dice.next())
                } else {
                    handles[dice.below(handles.len() as u64) as usize]
                };
                let contact = Fingers::contact(&mut dice, &mut clock);
                let path: Vec<Layer> = (0..dice.below(3)).map(|id| dice.layer(id)).collect();
                let target = [0, 1].map(|_| {
                    let free = dice.range(-2000.0, 2000.0);
                    dice.chance(0.7)
                        .then(|| dice.pick(&[free, free, 0.0, f64::NAN, 1e9]))
                });
                let view = Fingers::bounds(&mut dice)
                    .unwrap_or(DragBounds::new([-50.0, -50.0], [50.0, 50.0]));
                let command = match dice.below(20) {
                    15 => DragCommand::Set(handle, target),
                    16 => DragCommand::Stop(handle),
                    17 => DragCommand::Reset(handle),
                    18 => DragCommand::InView(handle, view),
                    0..=2 => DragCommand::Down(handle, contact),
                    3..=8 => DragCommand::Move(handle, contact, &[]),
                    9..=10 => DragCommand::Up(handle, contact),
                    11 => DragCommand::Cancel(handle),
                    12 => DragCommand::Enable(handle, dice.chance(0.7)),
                    13 => DragCommand::Bounds(handle, Fingers::bounds(&mut dice)),
                    14 if dice.chance(0.2) => DragCommand::Remove(handle),
                    _ => DragCommand::Move(handle, contact, &path),
                };
                let context = format!("Runde {round}, Schritt {step}, {command:?}");
                if rig.send(command) == Reply::REJECTED {
                    seen[0] += 1;
                }
                if dice.chance(0.01) {
                    let group = dice.below(2) as u32 + 1;
                    rig.send(dice.pick(&[
                        GroupCommand::Pause(group),
                        GroupCommand::Resume(group),
                        GroupCommand::Revert(group),
                        GroupCommand::Remove(group),
                    ]));
                }
                if dice.chance(0.3) {
                    rig.now = rig.now.max(clock);
                    rig.frames(dice.below(4) as usize + 1);
                }
                for event in rig.world.drain().filter_map(Event::drag) {
                    match event.signal {
                        DragSignal::Moved(at) | DragSignal::Settled(at) => {
                            assert!(at.iter().all(|value| value.is_finite()), "{context}");
                        }
                        DragSignal::Snapped(at) => {
                            assert!(at.iter().all(|value| value.is_finite()), "{context}");
                            seen[1] += 1;
                        }
                        DragSignal::Released { velocity } => {
                            assert!(velocity.iter().all(|value| value.is_finite()), "{context}");
                            if velocity != [0.0, 0.0] {
                                seen[4] += 1;
                            }
                        }
                        DragSignal::Grabbed => {}
                    }
                }
                handles.retain(|handle| rig.world.drag(*handle).is_some());
                for handle in &handles {
                    let drag = rig.world.drag(*handle).expect("vorhanden");
                    let position = drag.position();
                    assert!(
                        position.iter().all(|value| value.is_finite()),
                        "{context}: {drag:?}"
                    );
                    assert!(
                        drag.progress()
                            .iter()
                            .all(|value| (0.0..=1.0).contains(value)),
                        "{context}: {drag:?}"
                    );
                    assert!(
                        drag.velocity()
                            .iter()
                            .chain(&drag.target())
                            .chain(&drag.edge_scroll())
                            .all(|value| value.is_finite()),
                        "{context}: {drag:?}"
                    );
                    if drag.edge_scroll() != [0.0, 0.0] {
                        seen[5] += 1;
                    }
                    match drag.phase() {
                        DragPhase::Dragging => seen[2] += 1,
                        DragPhase::Idle => {
                            if let Some(bounds) = drag.bounds() {
                                for axis in 0..2 {
                                    assert!(
                                        position[axis] >= bounds.min[axis]
                                            && position[axis] <= bounds.max[axis],
                                        "{context}: {drag:?}"
                                    );
                                }
                                seen[3] += 1;
                            }
                        }
                        DragPhase::Flying => seen[6] += 1,
                        DragPhase::Pressed => {}
                    }
                }
            }
            for group in 1..3 {
                rig.send(GroupCommand::Resume(group));
            }
            for handle in &handles {
                for pointer in 1..=2 {
                    let late = Contact::new(pointer, clock - 1.0, 0.0, 0.0);
                    rig.send(DragCommand::Up(*handle, late));
                }
                if let Some(drag) = rig.world.drag(*handle) {
                    assert!(
                        !matches!(drag.phase(), DragPhase::Pressed | DragPhase::Dragging),
                        "Runde {round}: Griff hängt: {drag:?}"
                    );
                }
                rig.send(DragCommand::Cancel(*handle));
            }
            let calm = (0..Fingers::LONGEST_REST).any(|_| {
                rig.frames(1);
                !rig.world.needs_frame()
            });
            assert!(
                calm,
                "Runde {round}: keine Ruhe: {:?}",
                handles
                    .iter()
                    .filter_map(|handle| rig.world.drag(*handle))
                    .filter(|drag| drag.phase() != DragPhase::Idle)
                    .collect::<Vec<_>>()
            );
            rig.world.drain().for_each(drop);
            rig.now += Rig::FRAME;
            rig.world.dispatch(Command::Frame(rig.now));
            assert_eq!(
                rig.world.drain().filter_map(Event::drag).count(),
                0,
                "Runde {round}: ein Bild nach der Ruhe ändert etwas"
            );
            for handle in handles {
                assert_eq!(rig.send(DragCommand::Remove(handle)), Reply::NONE);
            }
        }
        if !cfg!(miri) {
            assert!(
                seen.iter().all(|&count| count > 0),
                "Pfade nicht erreicht (Abweisung, Raster, Ziehen, Ruhe, Wurf, Rand, Flug): {seen:?}"
            );
        }
    }

    fn linked() -> (Gaze, Handle, Handle, Handle) {
        let mut gaze = Gaze::new();
        let lanes = Choreo::lanes(&mut gaze.rig.world, 2);
        gaze.rig.send(LaneCommand::Set(lanes[0], [0.0; 4]));
        let keys = [Key::between(0.0, 100.0)];
        let tracks = [TrackSpec::new(&lanes[..1], &keys)
            .lasting(1000.0)
            .eased(Easing::Linear)];
        let spec = ClipSpec {
            tracks: &tracks,
            playback: Playback::default(),
        };
        let reply = gaze.rig.send(ClipCommand::Create(&spec));
        let clip = Handle::from_raw(reply.id().expect("Clip"));
        let watch = gaze.add(WatchSpec::new(Gaze::START, Gaze::SIZE));
        (gaze, watch, clip, lanes[1])
    }

    #[test]
    fn a_linked_clip_shows_the_progress_in_the_same_frame() {
        let (mut gaze, watch, clip, _) = linked();
        assert_eq!(
            gaze.rig
                .send(WatchCommand::Link(watch, Some(Link::Clip(clip)))),
            Reply::NONE
        );
        gaze.step(1);
        gaze.jump(1750.0);
        let lane = |gaze: &Gaze| gaze.rig.world.values()[0];
        assert_eq!(lane(&gaze), 50.0);
        gaze.step(30);
        assert_eq!(lane(&gaze), 50.0, "gekoppelt läuft nicht von selbst");
        gaze.jump(0.0);
        assert_eq!(lane(&gaze), 0.0);
        gaze.jump(9000.0);
        assert_eq!(lane(&gaze), 100.0);
        gaze.rig.send(WatchCommand::Link(watch, None));
        gaze.jump(1750.0);
        assert_eq!(lane(&gaze), 100.0);
    }

    #[test]
    fn a_linked_lane_follows_the_progress() {
        let (mut gaze, watch, _, lane) = linked();
        let link = Link::Lane {
            lane,
            channel: 0,
            from: 10.0,
            to: 20.0,
        };
        gaze.step(1);
        gaze.jump(1750.0);
        gaze.rig.send(WatchCommand::Link(watch, Some(link)));
        gaze.step(1);
        assert_eq!(gaze.rig.world.lanes().value(lane).expect("Spur")[0], 15.0);
        let bad = Link::Lane {
            lane,
            channel: 0,
            from: f64::NAN,
            to: 1.0,
        };
        assert_eq!(
            gaze.rig.send(WatchCommand::Link(watch, Some(bad))),
            Reply::REJECTED
        );
        assert_eq!(
            gaze.rig
                .send(WatchCommand::Link(Handle::from_raw(9), Some(link))),
            Reply::UNKNOWN
        );
    }

    #[test]
    fn crossing_cues_drive_a_clip() {
        let (mut gaze, watch, clip, _) = linked();
        gaze.rig.send(ClipCommand::Pause(clip));
        let cues = [Cue::Play, Cue::Pause, Cue::Complete, Cue::Restart];
        gaze.rig
            .send(WatchCommand::Link(watch, Some(Link::Cues(clip, cues))));
        gaze.step(1);
        let stage = |gaze: &Gaze| gaze.rig.world.clip(clip).expect("Clip").playhead().stage();
        assert_eq!(stage(&gaze), Stage::Paused);
        gaze.jump(1750.0);
        assert_eq!(stage(&gaze), Stage::Running);
        gaze.jump(5000.0);
        assert_eq!(stage(&gaze), Stage::Paused);
        gaze.jump(1750.0);
        assert_eq!(stage(&gaze), Stage::Done);
        gaze.jump(0.0);
        assert_eq!(stage(&gaze), Stage::Running);
    }

    #[test]
    fn dragging_at_the_edge_scrolls_and_the_object_comes_along() {
        let mut rig = Rig::new(Options::default());
        let spec = DragSpec {
            edge: Some(DragEdge {
                min: [0.0, 0.0],
                max: [800.0, 1000.0],
                zone: 100.0,
                speed: 600.0,
            }),
            ..DragSpec::new([0.0, 0.0])
        };
        let reply = rig.send(DragCommand::Add(&spec));
        let drag = Handle::from_raw(reply.id().expect("Ziehen"));
        rig.send(DragCommand::Down(drag, Contact::new(1, 0.0, 400.0, 500.0)));
        rig.send(DragCommand::Move(
            drag,
            Contact::new(1, 8.0, 400.0, 1000.0),
            &[],
        ));
        let start = rig.world.drag(drag).expect("Ziehen").position()[1];
        let during = rig.frames(60);
        let ends = |events: &[ScrollEvent]| {
            events
                .iter()
                .filter(|event| event.signal == Signal::ScrollEnd)
                .count()
        };
        assert_eq!(ends(&during), 0, "kein Ende mitten im Randscroll");
        let scrolled = rig.root().animated();
        assert!((scrolled - 590.0).abs() < 15.0, "{scrolled}");
        let carried = rig.world.drag(drag).expect("Ziehen").position()[1] - start;
        assert!((carried - scrolled).abs() < 1e-6, "{carried} {scrolled}");
        rig.send(DragCommand::Up(
            drag,
            Contact::new(1, rig.now, 400.0, 1000.0),
        ));
        let released = rig.root().animated();
        let after = rig.quiet();
        assert_eq!(rig.root().animated(), released);
        assert_eq!(ends(&after), 1, "genau ein Ende nach dem Randscroll");
    }

    #[test]
    fn edge_scrolling_a_page_that_cannot_scroll_reports_no_end() {
        let mut rig = Rig::sized(
            Options::default(),
            Dimensions::new(800.0, 1000.0, 800.0, 1000.0),
        );
        let spec = DragSpec {
            edge: Some(DragEdge {
                min: [0.0, 0.0],
                max: [800.0, 1000.0],
                zone: 100.0,
                speed: 600.0,
            }),
            ..DragSpec::new([0.0, 0.0])
        };
        let reply = rig.send(DragCommand::Add(&spec));
        let drag = Handle::from_raw(reply.id().expect("Ziehen"));
        rig.send(DragCommand::Down(drag, Contact::new(1, 0.0, 400.0, 500.0)));
        rig.send(DragCommand::Move(
            drag,
            Contact::new(1, 8.0, 400.0, 1000.0),
            &[],
        ));
        let mut events = rig.frames(20);
        rig.send(DragCommand::Up(
            drag,
            Contact::new(1, rig.now, 400.0, 1000.0),
        ));
        events.extend(rig.quiet());
        assert!(!Rig::has(&events, Signal::ScrollEnd));
    }

    #[test]
    fn native_input_before_the_echo_of_a_jump_still_comes_to_rest() {
        let mut rig = Rig::new(Options {
            smooth_wheel: false,
            ..Options::default()
        });
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(2000.0),
            Request {
                immediate: true,
                ..Request::default()
            },
        ));
        rig.send(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[]));
        rig.send(ScrollCommand::NativeScroll(Scope::Root, 2000.0));
        rig.quiet();
        assert_eq!(rig.root().scrolling(), Scrolling::Idle);
        assert!(!rig.world.needs_frame());
    }

    #[test]
    fn edge_scrolling_across_the_seam_of_an_infinite_page_carries_the_object_smoothly() {
        let mut rig = Rig::new(Options {
            infinite: true,
            ..Options::default()
        });
        rig.send(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(rig.root().limit() - 30.0),
            Request {
                immediate: true,
                ..Request::default()
            },
        ));
        rig.quiet();
        let spec = DragSpec {
            edge: Some(DragEdge {
                min: [0.0, 0.0],
                max: [800.0, 1000.0],
                zone: 100.0,
                speed: 600.0,
            }),
            ..DragSpec::new([0.0, 0.0])
        };
        let reply = rig.send(DragCommand::Add(&spec));
        let drag = Handle::from_raw(reply.id().expect("Ziehen"));
        rig.send(DragCommand::Down(
            drag,
            Contact::new(1, rig.now, 400.0, 500.0),
        ));
        rig.send(DragCommand::Move(
            drag,
            Contact::new(1, rig.now + 8.0, 400.0, 1000.0),
            &[],
        ));
        let mut last = rig.world.drag(drag).expect("Ziehen").position()[1];
        for frame in 0..30 {
            rig.frames(1);
            let now = rig.world.drag(drag).expect("Ziehen").position()[1];
            assert!(
                (0.0..=20.0).contains(&(now - last)),
                "Bild {frame}: Sprung {last} -> {now}"
            );
            last = now;
        }
    }

    struct Metronome {
        world: World,
        lane: Handle,
        clip: Handle,
        now: f64,
    }

    impl Metronome {
        const FRAME: f64 = 1000.0 / 60.0;

        fn new(playback: Playback) -> Self {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 5000.0),
                0.0,
            )
            .expect("Welt");
            let lane = world
                .dispatch(LaneCommand::Add {
                    target: 1,
                    property: 1,
                    kind: Kind::Scalar,
                    start: [0.0; 4],
                })
                .handle()
                .expect("Spur");
            let keys = [Key::to(1000.0)];
            let lanes = [lane];
            let track = TrackSpec::new(&lanes, &keys)
                .lasting(1000.0)
                .eased(Easing::Linear);
            let clip = world
                .dispatch(ClipCommand::Create(&ClipSpec {
                    tracks: &[track],
                    playback,
                }))
                .handle()
                .expect("Clip");
            Self {
                world,
                lane,
                clip,
                now: 0.0,
            }
        }

        fn value(&self) -> f64 {
            self.world.lanes().value(self.lane).expect("Spur")[0]
        }

        fn tick(&mut self) -> f64 {
            self.world.dispatch(Command::Frame(self.now));
            self.world.drain().for_each(drop);
            self.now += Self::FRAME;
            self.value()
        }

        fn run(&mut self, frames: usize) -> f64 {
            for _ in 0..frames {
                self.tick();
            }
            self.value()
        }

        fn finished(&self) -> bool {
            self.world.clip(self.clip).expect("Clip").playhead().stage() == Stage::Done
        }
    }

    #[test]
    fn group_defaults_shape_every_clip_made_in_their_scope() {
        let mut metronome = Metronome::new(Playback::default());
        let scope = Defaults {
            duration: 500.0,
            easing: Easing::Linear,
            ..Defaults::new(7)
        };
        let keys = [Key::to(200.0)];
        let lanes = [metronome.lane];
        let clip = metronome
            .world
            .dispatch(ClipCommand::Create(&ClipSpec {
                tracks: &[scope.track(&lanes, &keys)],
                playback: scope.playback(),
            }))
            .handle()
            .expect("Clip");
        metronome
            .world
            .dispatch(ClipCommand::Remove(metronome.clip));
        metronome.clip = clip;
        let half = metronome.run(16);
        assert!((half - 100.0).abs() < 8.0, "{half}");
        metronome.world.dispatch(GroupCommand::Pause(7));
        let held = metronome.run(1);
        assert_eq!(metronome.run(30), held, "die Gruppe hält ihren Clip an");
        metronome.world.dispatch(GroupCommand::Resume(7));
        let mut frames = 0;
        while !metronome.finished() {
            metronome.tick();
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!(metronome.value(), 200.0);
        assert_eq!(
            format!("{:?}", Defaults::default().track(&lanes, &keys).easing),
            format!("{:?}", TrackSpec::EASING)
        );
    }

    #[test]
    fn a_paused_world_freezes_animations_and_resumes_without_a_jump() {
        for command in [TempoCommand::Pause, TempoCommand::Hidden(true)] {
            let mut metronome = Metronome::new(Playback::default());
            let before = metronome.run(30);
            assert!(before > 400.0 && before < 600.0, "{before}");
            assert_eq!(metronome.world.dispatch(command), Reply::NONE);
            let frozen = metronome.run(1);
            assert_eq!(metronome.run(120), frozen, "{command:?}");
            assert!(
                !metronome.world.needs_frame(),
                "pausiert braucht keine Bilder"
            );
            let wake = match command {
                TempoCommand::Pause => TempoCommand::Resume,
                _ => TempoCommand::Hidden(false),
            };
            metronome.world.dispatch(wake);
            let next = metronome.tick();
            assert!(
                next - frozen < 20.0,
                "{command:?}: Sprung {frozen} -> {next}"
            );
            let mut frames = 0;
            while !metronome.finished() {
                metronome.tick();
                frames += 1;
                assert!(frames < 200);
            }
            assert!((28..=32).contains(&frames), "{command:?}: {frames}");
            assert_eq!(metronome.value(), 1000.0);
        }
    }

    #[test]
    fn undrained_events_stay_bounded_and_report_their_loss_once() {
        let mut metronome = Metronome::new(Playback::default());
        metronome.tick();
        let clip = metronome.clip;
        let rounds = Spill::LIMIT + 1000;
        for _ in 0..rounds {
            metronome.world.dispatch(ClipCommand::Pause(clip));
            metronome.world.dispatch(ClipCommand::Resume(clip));
        }
        let events: Vec<Event> = metronome.world.drain().collect();
        let paused = events
            .iter()
            .filter(|event| {
                event
                    .clip()
                    .is_some_and(|clip| clip.signal == ClipSignal::Paused)
            })
            .count();
        let kept = events.iter().filter(|event| event.clip().is_some()).count();
        assert_eq!(kept, Spill::LIMIT);
        assert!(paused > 0);
        let lost: Vec<u64> = events.iter().filter_map(|event| event.lost()).collect();
        assert_eq!(lost.len(), 1, "einmal gemeldet");
        assert_eq!(
            events.last().and_then(|event| event.lost()),
            lost.first().copied()
        );
        assert_eq!(lost[0], 1000);
        assert_eq!(metronome.world.drain().count(), 0);
    }

    #[test]
    fn the_world_clock_starts_at_the_first_frame_and_runs_for_years() {
        let mut metronome = Metronome::new(Playback::default());
        metronome.now = 1.7e12;
        assert_eq!(metronome.tick(), 0.0);
        assert_eq!(metronome.world.clock(), Ticks::ZERO);
        let value = metronome.run(30);
        assert!((value - 500.0).abs() < 0.01, "Date.now() als Zeit: {value}");

        let mut metronome = Metronome::new(Playback::default());
        metronome.tick();
        metronome.now = 110.0 * 86_400_000.0;
        metronome.tick();
        assert!(metronome.world.clock().nanos() > Ticks::LIMIT_NS);
        assert_eq!(
            metronome
                .world
                .dispatch(ClipCommand::Restart(metronome.clip)),
            Reply::NONE
        );
        assert_eq!(metronome.tick(), 0.0);
        let value = metronome.run(30);
        assert!(
            (value - 500.0).abs() < 0.01,
            "nach 110 Tagen Dauerbetrieb: {value}"
        );
    }

    #[test]
    fn a_world_clock_survives_silent_pauses_and_never_runs_back() {
        let wakes = [
            (TempoCommand::Pause, TempoCommand::Resume),
            (TempoCommand::Hidden(true), TempoCommand::Hidden(false)),
            (TempoCommand::Speed(0.0), TempoCommand::Speed(1.0)),
        ];
        for (sleep, wake) in wakes {
            let mut metronome = Metronome::new(Playback::default());
            let before = metronome.run(10);
            metronome.world.dispatch(sleep);
            metronome.now += 5000.0;
            metronome.world.dispatch(wake);
            let after = metronome.tick();
            assert!(after - before < 20.0, "{sleep:?}: {before} -> {after}");
        }
        let mut metronome = Metronome::new(Playback::default());
        metronome.now = 10_000.0;
        let ahead = metronome.run(10);
        metronome.now -= 3000.0;
        let back = metronome.tick();
        assert!(back >= ahead, "rückläufige Zeit: {ahead} -> {back}");
        let next = metronome.tick();
        assert!(next > back, "läuft danach weiter: {back} -> {next}");
    }

    #[test]
    fn world_speed_scales_animations_and_changes_without_a_jump() {
        let mut metronome = Metronome::new(Playback::default());
        metronome.world.dispatch(TempoCommand::Speed(2.0));
        let early = metronome.run(15);
        assert!((early - 1000.0 * 28.0 / 60.0).abs() < 40.0, "{early}");
        metronome.world.dispatch(TempoCommand::Speed(0.5));
        let next = metronome.tick();
        assert!(next >= early && next - early < 20.0, "{early} -> {next}");
        assert_eq!(metronome.world.tempo().speed(), 0.5);
        assert_eq!(
            metronome.world.dispatch(TempoCommand::Speed(-1.0)),
            Reply::REJECTED
        );
        assert_eq!(
            metronome.world.dispatch(TempoCommand::Speed(f64::NAN)),
            Reply::REJECTED
        );
        assert_eq!(
            metronome
                .world
                .dispatch(TempoCommand::Speed(TempoCommand::FASTEST * 1.01)),
            Reply::REJECTED
        );
        assert_eq!(
            metronome.world.dispatch(TempoCommand::Fps(Some(0.0))),
            Reply::REJECTED
        );
    }

    #[test]
    fn a_world_frame_rate_steps_every_animation() {
        let mut metronome = Metronome::new(Playback::default());
        metronome.world.dispatch(TempoCommand::Fps(Some(20.0)));
        assert_eq!(metronome.world.tempo().fps(), Some(20.0));
        let mut changes = 0;
        let mut last = metronome.value();
        let mut frames = 0;
        while !metronome.finished() {
            let value = metronome.tick();
            changes += usize::from(value != last);
            last = value;
            frames += 1;
            assert!(frames < 200);
        }
        assert!((19..=22).contains(&changes), "{changes}");
        assert!(frames <= 64, "{frames}");
        assert_eq!(metronome.value(), 1000.0);
    }

    #[test]
    fn precision_reports_only_visible_changes_and_keeps_full_values() {
        let mut metronome = Metronome::new(Playback::default());
        assert_eq!(
            metronome.world.dispatch(LaneCommand::Precision(Some(16))),
            Reply::REJECTED
        );
        assert_eq!(
            metronome.world.dispatch(LaneCommand::Precision(Some(0))),
            Reply::NONE
        );
        let lane = metronome.lane;
        metronome.world.dispatch(ClipCommand::Pause(metronome.clip));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [10.2, 0.0, 0.0, 0.0]));
        metronome.world.dispatch(Command::Frame(0.0));
        metronome.world.dispatch(Command::Frame(1.0));
        metronome.world.dispatch(Command::Frame(2.0));
        metronome.world.dispatch(Command::Frame(3.0));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [10.4, 0.0, 0.0, 0.0]));
        assert!(
            metronome.world.changed().is_empty(),
            "10,2 und 10,4 zeigen beide 10"
        );
        assert_eq!(metronome.value(), 10.4);
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [10.6, 0.0, 0.0, 0.0]));
        assert_eq!(metronome.world.changed(), [lane.index()]);
        metronome.world.dispatch(Command::Frame(3.5));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [-0.0, 0.0, 0.0, 0.0]));
        metronome.world.dispatch(Command::Frame(3.7));
        metronome.world.dispatch(Command::Frame(3.8));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [0.0, 0.0, 0.0, 0.0]));
        assert!(
            metronome.world.changed().is_empty(),
            "-0 und 0 zeigen dasselbe"
        );
        metronome.world.dispatch(LaneCommand::Precision(None));
        metronome.world.dispatch(Command::Frame(4.0));
        metronome.world.dispatch(Command::Frame(5.0));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [10.61, 0.0, 0.0, 0.0]));
        assert_eq!(metronome.world.changed(), [lane.index()]);
        metronome.world.dispatch(LaneCommand::Precision(Some(0)));
        metronome.world.dispatch(Command::Frame(6.0));
        metronome.world.dispatch(Command::Frame(7.0));
        metronome
            .world
            .dispatch(LaneCommand::Set(lane, [10.7, 0.0, 0.0, 0.0]));
        assert!(
            metronome.world.changed().is_empty(),
            "10,61 und 10,7 zeigen 11"
        );
        metronome.world.dispatch(Command::Frame(8.0));
        metronome.world.dispatch(Command::Frame(9.0));
        metronome.world.dispatch(LaneCommand::Precision(None));
        assert_eq!(
            metronome.world.changed(),
            [lane.index()],
            "der verborgene Wert 10,7 wird nach dem Wechsel sichtbar"
        );
        metronome.world.dispatch(Command::Frame(10.0));
        metronome.world.dispatch(Command::Frame(11.0));
        metronome.world.dispatch(LaneCommand::Precision(None));
        assert!(metronome.world.changed().is_empty(), "gleiche Präzision");
    }

    struct Cosmos {
        world: World,
        lanes: Vec<Handle>,
        clips: Vec<Handle>,
        followers: Vec<Handle>,
        watches: Vec<Handle>,
        drags: Vec<Handle>,
        fingers: Vec<Handle>,
        paths: Vec<Handle>,
        forms: Vec<Handle>,
        print: Fingerprint,
        time: f64,
    }

    impl Cosmos {
        const KEPT: usize = 24;

        fn new() -> Self {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 20_000.0),
                0.0,
            )
            .expect("Welt");
            let lanes = Choreo::lanes(&mut world, 3);
            let wide = world
                .dispatch(LaneCommand::Add {
                    target: 9,
                    property: 0,
                    kind: Kind::Vector(4),
                    start: [0.0; 4],
                })
                .id()
                .map(Handle::from_raw)
                .expect("Spur");
            let mut lanes = lanes;
            lanes.push(wide);
            Self {
                world,
                lanes,
                clips: Vec::new(),
                followers: Vec::new(),
                watches: Vec::new(),
                drags: Vec::new(),
                fingers: Vec::new(),
                paths: Vec::new(),
                forms: Vec::new(),
                print: Fingerprint::new(),
                time: 100.0,
            }
        }

        fn one(dice: &mut Dice, list: &[Handle]) -> Option<Handle> {
            (!list.is_empty()).then(|| list[dice.below(list.len() as u64) as usize])
        }

        fn keep(list: &mut Vec<Handle>, reply: Reply) -> Option<Handle> {
            let handle = reply.id().map(Handle::from_raw)?;
            list.push(handle);
            (list.len() > Self::KEPT).then(|| list.remove(0))
        }

        fn point(dice: &mut Dice) -> Contact {
            Contact::new(
                dice.below(3) as u32,
                0.0,
                dice.range(-100.0, 900.0),
                dice.range(-100.0, 1100.0),
            )
        }

        fn stamp(dice: &mut Dice, time: f64) -> f64 {
            if dice.chance(0.1) {
                time - dice.range(1.0, 40.0).round()
            } else {
                time
            }
        }

        fn gap(dice: &mut Dice) -> f64 {
            match dice.below(100) {
                0..=2 => 0.0,
                3 => 4000.0,
                4..=5 => 250.0,
                _ => (dice.unit() * 30.0).round() + 1.0,
            }
        }

        fn step(&mut self, dice: &mut Dice) {
            let lane = self.lanes[dice.below(3) as usize];
            let wide = self.lanes[3];
            match dice.below(16) {
                0 => {
                    self.world
                        .dispatch(ScrollCommand::Input(Input::wheel(0.0, dice.delta()), &[]));
                }
                1 => {
                    let mut choreo = Choreo::roll(dice, 1.0);
                    choreo.composition = dice.pick(&[Composition::Replace, Composition::Blend]);
                    choreo.playback.group = dice.below(3) as u32;
                    let reply = choreo.offer(&mut self.world, &self.lanes[..3]);
                    if let Some(old) = Self::keep(&mut self.clips, reply) {
                        self.world.dispatch(ClipCommand::Remove(old));
                    }
                }
                2 => {
                    if let Some(clip) = Self::one(dice, &self.clips) {
                        let command = dice.pick(&[
                            ClipCommand::Play(clip),
                            ClipCommand::Pause(clip),
                            ClipCommand::Reverse(clip),
                            ClipCommand::Restart(clip),
                            ClipCommand::Complete(clip),
                            ClipCommand::Revert(clip),
                            ClipCommand::Seek(clip, 120.0),
                        ]);
                        self.world.dispatch(command);
                    }
                }
                3 => {
                    let reply = self.world.dispatch(FollowCommand::Motion {
                        lane,
                        channel: 0,
                        motion: Motion::spring(Spring::default()),
                        group: dice.below(3) as u32,
                    });
                    if let Some(handle) = reply.id().map(Handle::from_raw) {
                        if !self.followers.contains(&handle) {
                            self.followers.push(handle);
                        }
                        self.world
                            .dispatch(FollowCommand::Set(handle, dice.range(-500.0, 500.0)));
                    }
                }
                4 => {
                    let spec = WatchSpec {
                        coupling: dice
                            .pick(&[Coupling::Direct, Coupling::Smooth(Motion::damped(0.2))]),
                        group: dice.below(3) as u32,
                        ..WatchSpec::new(dice.range(0.0, 15_000.0), dice.range(0.0, 900.0))
                    };
                    let reply = self.world.dispatch(WatchCommand::Add(&spec));
                    if let Some(old) = Self::keep(&mut self.watches, reply) {
                        self.world.dispatch(WatchCommand::Remove(old));
                    }
                }
                5 => {
                    if let Some(watch) = Self::one(dice, &self.watches) {
                        let clip = Self::one(dice, &self.clips).unwrap_or(lane);
                        let link = dice.pick(&[
                            None,
                            Some(Link::Clip(clip)),
                            Some(Link::Cues(
                                clip,
                                [Cue::Play, Cue::Pause, Cue::Reverse, Cue::Restart],
                            )),
                            Some(Link::Lane {
                                lane,
                                channel: 0,
                                from: -1.0,
                                to: 1.0,
                            }),
                        ]);
                        self.world.dispatch(WatchCommand::Link(watch, link));
                    }
                }
                6 => {
                    let spec = DragSpec {
                        edge: Some(DragEdge {
                            min: [0.0, 0.0],
                            max: [800.0, 1000.0],
                            zone: 60.0,
                            speed: 500.0,
                        }),
                        group: dice.below(3) as u32,
                        ..DragSpec::new([0.0, 0.0])
                    };
                    let reply = self.world.dispatch(DragCommand::Add(&spec));
                    if let Some(old) = Self::keep(&mut self.drags, reply) {
                        self.world.dispatch(DragCommand::Remove(old));
                    }
                }
                7 => {
                    if let Some(drag) = Self::one(dice, &self.drags) {
                        let mut contact = Self::point(dice);
                        contact.time = Self::stamp(dice, self.time);
                        let command = match dice.below(4) {
                            0 => DragCommand::Down(drag, contact),
                            1 => DragCommand::Move(drag, contact, &[]),
                            2 => DragCommand::Up(drag, contact),
                            _ => DragCommand::Cancel(drag),
                        };
                        self.world.dispatch(command);
                    }
                }
                8 => {
                    let reply = self
                        .world
                        .dispatch(RecognizerCommand::Add(RecognizerSpec::default()));
                    if let Some(old) = Self::keep(&mut self.fingers, reply) {
                        self.world.dispatch(RecognizerCommand::Remove(old));
                    }
                }
                9 => {
                    if let Some(finger) = Self::one(dice, &self.fingers) {
                        let mut contact = Self::point(dice);
                        contact.time = Self::stamp(dice, self.time);
                        let command = match dice.below(3) {
                            0 => RecognizerCommand::Down(finger, contact),
                            1 => RecognizerCommand::Move(finger, contact),
                            _ => RecognizerCommand::Up(finger, contact),
                        };
                        self.world.dispatch(command);
                    }
                }
                10 => {
                    let text = dice.pick(&[
                        "M0 0 L100 0 L100 100 Z",
                        "M0 0 C40 10 65 10 95 80 S150 150 180 80",
                        "M5 5 A45 45 0 1 1 95 25",
                    ]);
                    let reply = self
                        .world
                        .dispatch(FormCommand::Path(text, Path::TOLERANCE));
                    if let Some(old) = Self::keep(&mut self.paths, reply) {
                        self.world.dispatch(FormCommand::Discard(old));
                    }
                }
                11 => {
                    let (Some(from), Some(to)) =
                        (Self::one(dice, &self.paths), Self::one(dice, &self.paths))
                    else {
                        return;
                    };
                    let reply = if dice.chance(0.5) {
                        self.world.dispatch(FormCommand::Trail(TrailSpec::new(
                            from,
                            Feed::Lane(lane, 0),
                            wide,
                        )))
                    } else {
                        self.world.dispatch(FormCommand::Morph(MorphSpec::new(
                            from,
                            to,
                            Feed::Lane(lane, 0),
                        )))
                    };
                    if let Some(old) = Self::keep(&mut self.forms, reply) {
                        self.world.dispatch(FormCommand::Remove(old));
                    }
                }
                12 => {
                    let group = dice.below(2) as u32 + 1;
                    let command = dice.pick(&[
                        GroupCommand::Pause(group),
                        GroupCommand::Resume(group),
                        GroupCommand::Remove(group),
                    ]);
                    self.world.dispatch(command);
                }
                13 => {
                    let speed = dice.range(0.0, 4.0);
                    let fps = dice.range(1.0, 240.0);
                    let command = dice.pick(&[
                        TempoCommand::Pause,
                        TempoCommand::Resume,
                        TempoCommand::Hidden(true),
                        TempoCommand::Hidden(false),
                        TempoCommand::Speed(speed),
                        TempoCommand::Speed(1.0),
                        TempoCommand::Fps(Some(fps)),
                        TempoCommand::Fps(None),
                    ]);
                    self.world.dispatch(command);
                }
                14 => {
                    let decimals = dice.pick(&[None, Some(0), Some(2), Some(15), Some(16)]);
                    self.world.dispatch(LaneCommand::Precision(decimals));
                }
                _ => {}
            }
            self.time += Self::gap(dice);
            self.world.dispatch(Command::Frame(self.time));
            for event in self.world.drain() {
                self.print.add(format!("{event:?}").as_bytes());
            }
            for value in self.world.values() {
                assert!(value.is_finite());
                self.print.number(*value);
            }
            self.print.number(self.world.root().animated());
        }

        fn run(seed: u64, steps: usize) -> (u64, bool) {
            let mut dice = Dice::seed(seed);
            let mut cosmos = Cosmos::new();
            for _ in 0..steps {
                cosmos.step(&mut dice);
            }
            for group in 1..3 {
                cosmos.world.dispatch(GroupCommand::Remove(group));
            }
            for command in [
                TempoCommand::Resume,
                TempoCommand::Hidden(false),
                TempoCommand::Speed(1.0),
                TempoCommand::Fps(None),
            ] {
                cosmos.world.dispatch(command);
            }
            for clip in cosmos.clips.clone() {
                cosmos.world.dispatch(ClipCommand::Remove(clip));
            }
            for drag in cosmos.drags.clone() {
                cosmos.world.dispatch(DragCommand::Remove(drag));
            }
            for finger in cosmos.fingers.clone() {
                cosmos.world.dispatch(RecognizerCommand::Remove(finger));
            }
            let rested = (0..40_000).any(|_| {
                cosmos.time += 50.0;
                cosmos.world.dispatch(Command::Frame(cosmos.time));
                cosmos.world.drain().count();
                !cosmos.world.needs_frame()
            });
            (cosmos.print.value, rested)
        }
    }

    #[test]
    fn fuzz_everything_at_once_is_finite_deterministic_and_rests() {
        let rounds = Dice::rounds(if cfg!(miri) { 1 } else { 30 });
        for round in 0..rounds as u64 {
            let steps = if cfg!(miri) { 60 } else { 500 };
            let first = Cosmos::run(0xE0 + round, steps);
            assert!(first.1, "Runde {round} kommt nicht zur Ruhe");
            assert_eq!(first, Cosmos::run(0xE0 + round, steps), "Runde {round}");
        }
    }

    #[test]
    fn frames_keep_their_capacity_across_all_areas() {
        let mut dice = Dice::fixed(0xCA9A);
        let mut cosmos = Cosmos::new();
        for _ in 0..600 {
            cosmos.step(&mut dice);
        }
        let settle = |cosmos: &mut Cosmos, frames: usize| {
            for index in 0..frames {
                if index % 16 == 0 {
                    cosmos.world.dispatch(ScrollCommand::Input(
                        Input::wheel(0.0, if index % 640 < 320 { 200.0 } else { -200.0 }),
                        &[],
                    ));
                }
                cosmos.time += 16.0;
                cosmos.world.dispatch(Command::Frame(cosmos.time));
                cosmos.world.drain().count();
            }
        };
        settle(&mut cosmos, 2000);
        let before = (cosmos.world.capacity(), cosmos.world.changed().len() < 64);
        settle(&mut cosmos, if cfg!(miri) { 100 } else { 10_000 });
        assert_eq!(cosmos.world.capacity(), before.0);
        assert!(before.1);
    }

    struct Measure;

    impl Measure {
        const ROUNDS: usize = 200_000;

        const FRAME: f64 = 1.0 / 60.0;

        const ANIMATE_BUDGET_NS: f64 = 30.0;

        const FRAME_BUDGET_NS: f64 = 150.0;

        const INPUT_BUDGET_NS: f64 = 400.0;

        const SNAP_BUDGET_NS: f64 = 400.0;

        const CURVE_BUDGET_NS: f64 = 10.0;

        const BEZIER_BUDGET_NS: f64 = 40.0;

        const SPRING_BUDGET_NS: f64 = 25.0;

        const CLIP_LANES: u64 = 1000;

        const CLIP_FRAME_BUDGET_NS: f64 = 30_000.0;

        const CLIP_SEEK_BUDGET_NS: f64 = 60_000.0;

        const WATCH_FRAME_BUDGET_NS: f64 = 30_000.0;

        const WATCHES: u32 = 1000;

        const DRAG_MOVE_BUDGET_NS: f64 = 60.0;

        const DRAG_FLIGHT_BUDGET_NS: f64 = 20_000.0;

        const GESTURE_MOVE_BUDGET_NS: f64 = 150.0;

        fn clip_world() -> (World, Handle) {
            let mut world =
                World::new(Options::default(), Dimensions::default(), 0.0).expect("Welt");
            let lanes = Choreo::lanes(&mut world, Self::CLIP_LANES);
            let keys = [
                Key::to(100.0).lasting(300.0),
                Key::to(-50.0).lasting(200.0).after(50.0),
                Key::to(20.0)
                    .lasting(400.0)
                    .eased(Easing::Bounce(Shape::Out)),
            ];
            let tracks =
                [TrackSpec::new(&lanes, &keys).after(Stagger::step(1.0).from(Origin::Center))];
            let spec = ClipSpec {
                tracks: &tracks,
                playback: Playback {
                    repeat: Repeat::Endless,
                    alternate: true,
                    ..Playback::default()
                },
            };
            let clip = Handle::from_raw(
                world
                    .dispatch(ClipCommand::Create(&spec))
                    .id()
                    .expect("Clip"),
            );
            (world, clip)
        }

        fn watch_world() -> World {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 100_000.0),
                0.0,
            )
            .expect("Welt");
            for index in 0..Self::WATCHES {
                let spec = WatchSpec::new(f64::from(index) * 90.0, 400.0);
                world.dispatch(WatchCommand::Add(&spec));
            }
            world
        }

        fn animate(rounds: usize, motion: Motion) -> (u64, f64) {
            let mut animate = Animate::default();
            let mut frames = 0u64;
            let mut checksum = 0.0;
            for index in 0..rounds {
                animate.start(0.0, ((index % 1000) + 1) as f64 * 10.0, black_box(motion));
                while let Some(step) = animate.advance(black_box(Self::FRAME)) {
                    frames += 1;
                    checksum += step.value;
                }
            }
            (frames, checksum)
        }

        fn report_animate(name: &str, motion: Motion) {
            Self::animate(Self::ROUNDS / 10, motion);
            let started = Instant::now();
            let (frames, checksum) = Self::animate(Self::ROUNDS, motion);
            let nanos = started.elapsed().as_nanos() as f64 / frames as f64;
            println!("{name} frames={frames} checksum={checksum:.6} ns/frame={nanos:.2}");
            assert!(
                nanos < Self::ANIMATE_BUDGET_NS,
                "{name} über Budget: {nanos:.2} ns"
            );
        }

        fn timed(name: &str, count: usize, budget: f64, mut work: impl FnMut(usize) -> f64) {
            for index in 0..count / 10 {
                black_box(work(index));
            }
            let started = Instant::now();
            let mut checksum = 0.0;
            for index in 0..count {
                checksum += work(index);
            }
            let nanos = started.elapsed().as_nanos() as f64 / count as f64;
            println!("{name} runs={count} checksum={checksum:.3} ns/run={nanos:.2}");
            assert!(nanos < budget, "{name} über Budget: {nanos:.2} ns");
        }

        fn world() -> World {
            World::new(
                Options {
                    allow_nested: Nesting::Native,
                    ..Options::default()
                },
                Dimensions::new(1280.0, 800.0, 1280.0, 1e7),
                0.0,
            )
            .expect("gültig")
        }

        const POINT_BUDGET_NS: f64 = 60.0;

        const MORPH_BUDGET_NS: f64 = 3_000.0;

        const SCRAMBLE_BUDGET_NS: f64 = 10_000.0;

        const FLIP_BUDGET_NS: f64 = 30_000.0;

        const PARSE_BUDGET_NS: f64 = 100_000.0;
        const REMOTE_BUDGET_NS: f64 = 1_000.0;

        const OUTLINE: &'static str = "M10 80 C40 10 65 10 95 80 S150 150 180 80 \
             Q200 20 230 80 T290 80 A45 45 0 1 1 335 125 L335 200 H10 Z";
    }

    #[test]
    #[ignore]
    fn messung_animate_lerp() {
        Measure::report_animate("animate.lerp", Motion::damped(0.1));
    }

    #[test]
    #[ignore]
    fn messung_animate_timed() {
        Measure::report_animate("animate.timed", Motion::timed(1.2, Easing::Lenis));
    }

    #[test]
    #[ignore]
    fn messung_curve_named() {
        let curves = [
            Easing::Power(Shape::InOut, Easing::CUBIC),
            Easing::Sine(Shape::Out),
            Easing::Expo(Shape::In),
            Easing::Back(Shape::Out, Easing::OVERSHOOT),
            Easing::Elastic(Shape::Out, Easing::AMPLITUDE, Easing::PERIOD),
            Easing::Bounce(Shape::Out),
            Easing::Steps(8, Jump::End),
            Easing::Circ(Shape::InOut),
        ];
        Measure::timed(
            "curve.named",
            4_000_000,
            Measure::CURVE_BUDGET_NS,
            |index| {
                let t = (index % 1000) as f64 / 1000.0;
                black_box(curves[index % curves.len()]).apply(black_box(t))
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_curve_bezier() {
        let curve = Easing::Bezier(Bezier::new(0.68, -0.55, 0.265, 1.55).expect("Bezier"));
        Measure::timed(
            "curve.bezier",
            4_000_000,
            Measure::BEZIER_BUDGET_NS,
            |index| {
                let t = (index % 997) as f64 / 997.0;
                black_box(curve).apply(black_box(t))
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_curve_spring() {
        let springs = [
            Spring::default(),
            Spring::new(1.0, 100.0, 20.0, 0.0).expect("kritisch"),
            Spring::new(1.0, 50.0, 90.0, 0.0).expect("überdämpft"),
        ];
        Measure::timed(
            "curve.spring",
            3_000_000,
            Measure::SPRING_BUDGET_NS,
            |index| {
                let spring = black_box(springs[index % springs.len()]);
                spring
                    .solve(-100.0, 0.0, black_box((index % 500) as f64 / 250.0))
                    .0
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_clip_frame() {
        let (mut world, clip) = Measure::clip_world();
        let mut now = 0.0;
        Measure::timed(
            "clip.frame.1000",
            20_000,
            Measure::CLIP_FRAME_BUDGET_NS,
            |_| {
                now += 1000.0 / 120.0;
                world.dispatch(Command::Frame(now));
                world.drain().count();
                world
                    .clip(clip)
                    .map_or(0.0, |clip| clip.playhead().iteration_progress())
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_clip_seek() {
        let (mut world, clip) = Measure::clip_world();
        world.dispatch(ClipCommand::Pause(clip));
        Measure::timed(
            "clip.seek.1000",
            20_000,
            Measure::CLIP_SEEK_BUDGET_NS,
            |index| {
                let time = ((index * 7919) % 5000) as f64;
                world.dispatch(ClipCommand::Seek(clip, black_box(time)));
                world.drain().count();
                world.values()[0]
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_watch_frame() {
        let mut world = Measure::watch_world();
        let mut now = 0.0;
        Measure::timed(
            "watch.frame.1000",
            20_000,
            Measure::WATCH_FRAME_BUDGET_NS,
            |index| {
                if index % 8 == 0 {
                    world.dispatch(ScrollCommand::Input(
                        Input::wheel(
                            0.0,
                            black_box(if index % 4096 < 2048 { 300.0 } else { -300.0 }),
                        ),
                        &[],
                    ));
                }
                now += 1000.0 / 60.0;
                world.dispatch(Command::Frame(now));
                world.drain().count();
                world.root().animated()
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_rubber_frame() {
        let mut world = World::new(
            Options {
                rubber: Rubber::new(0.5, 100.0),
                ..Options::default()
            },
            Dimensions::new(800.0, 1000.0, 800.0, 11_000.0),
            0.0,
        )
        .expect("Welt");
        world.dispatch(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::End,
            Request {
                immediate: true,
                ..Request::default()
            },
        ));
        let mut now = 0.0;
        Measure::timed(
            "rubber.frame",
            2_000_000,
            Measure::FRAME_BUDGET_NS,
            |index| {
                if index % 32 == 0 {
                    world.dispatch(ScrollCommand::Input(
                        Input::wheel(0.0, black_box(120.0)),
                        &[],
                    ));
                }
                now += 1000.0 / 60.0;
                world.dispatch(Command::Frame(now));
                world.drain().count();
                world.root().stretch()
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_drag_flight() {
        let mut world = Measure::world();
        let spec = DragSpec {
            throw: Throw {
                decay: Decay::Exponential(10_000.0),
                ..Throw::default()
            },
            ..DragSpec::new([0.0, 0.0])
        };
        for _ in 0..Drags::LIMIT {
            let drag = world
                .dispatch(DragCommand::Add(&spec))
                .handle()
                .expect("Zieh-Objekt");
            for (command, time) in [(0u8, 0.0), (1, 10.0), (2, 11.0)] {
                let contact = Contact::new(1, time, time * 3.0, time * 2.0);
                world.dispatch(match command {
                    0 => DragCommand::Down(drag, contact),
                    1 => DragCommand::Move(drag, contact, &[]),
                    _ => DragCommand::Up(drag, contact),
                });
            }
        }
        world.drain().count();
        let mut now = 11.0;
        Measure::timed(
            "drag.flight.256",
            3_000,
            Measure::DRAG_FLIGHT_BUDGET_NS,
            |_| {
                now += 1000.0 / 60.0;
                world.dispatch(Command::Frame(black_box(now)));
                world.drain().count() as f64
            },
        );
        assert!(
            world.needs_frame(),
            "die Fahrten laufen während der Messung"
        );
    }

    #[test]
    #[ignore]
    fn messung_gesture_move() {
        let mut world = Measure::world();
        let id = world
            .dispatch(RecognizerCommand::Add(RecognizerSpec::default()))
            .handle()
            .expect("Erkenner");
        world.dispatch(RecognizerCommand::Down(id, Contact::new(1, 0.0, 0.0, 0.0)));
        world.dispatch(RecognizerCommand::Down(
            id,
            Contact::new(2, 0.0, 100.0, 0.0),
        ));
        let mut now = 0.0;
        Measure::timed(
            "gesture.move.2",
            2_000_000,
            Measure::GESTURE_MOVE_BUDGET_NS,
            |index| {
                now += 4.0;
                let x = ((index * 37) % 1400) as f64 + 20.0;
                let contact = Contact::new(2, now, black_box(x), black_box(x * 0.5));
                world.dispatch(RecognizerCommand::Move(id, contact));
                world.drain().count() as f64
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_drag_move() {
        let mut world = Measure::world();
        let spec = DragSpec {
            bounds: Some(DragBounds::new([0.0, 0.0], [1000.0, 800.0])),
            snap: [
                DragSnap::Points(&[0.0, 250.0, 500.0, 750.0, 1000.0]),
                DragSnap::Free,
            ],
            ..DragSpec::new([0.0, 0.0])
        };
        let drag = world
            .dispatch(DragCommand::Add(&spec))
            .handle()
            .expect("Zieh-Objekt");
        world.dispatch(DragCommand::Down(drag, Contact::new(1, 0.0, 0.0, 0.0)));
        let mut now = 0.0;
        Measure::timed(
            "drag.move",
            2_000_000,
            Measure::DRAG_MOVE_BUDGET_NS,
            |index| {
                now += 4.0;
                let x = ((index * 37) % 1400) as f64 - 200.0;
                let contact = Contact::new(1, now, black_box(x), black_box(x * 0.5));
                world.dispatch(DragCommand::Move(drag, contact, &[]));
                world.drain().count();
                world.drag(drag).map_or(0.0, |drag| drag.position()[0])
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_world_frame() {
        let mut world = Measure::world();
        let mut now = 0.0;
        Measure::timed(
            "world.frame",
            2_000_000,
            Measure::FRAME_BUDGET_NS,
            |index| {
                if index % 8 == 0 {
                    world.dispatch(ScrollCommand::Input(
                        Input::wheel(0.0, black_box(100.0)),
                        &[],
                    ));
                }
                now += 1000.0 / 60.0;
                world.dispatch(Command::Frame(black_box(now)));
                world.drain().count();
                world.root().scroll()
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_remote_frame_line() {
        let mut world = Measure::world();
        let mut line = String::new();
        Measure::timed(
            "remote.frame",
            400_000,
            Measure::REMOTE_BUDGET_NS,
            |index| {
                line.clear();
                line.push_str("{\"command\":\"world.frame\",\"time\":");
                line.push_str(&(index as f64 * Gap::FRAME_MS).to_string());
                line.push('}');
                Remote::run(&mut world, black_box(&line)).len() as f64
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_world_input_path() {
        let mut world = Measure::world();
        let layers: Vec<Layer> = (0..6)
            .map(|id| panel(id, 1500.0, Layer::OVERSCROLL_AUTO_Y))
            .collect();
        Measure::timed(
            "world.input.path6",
            2_000_000,
            Measure::INPUT_BUDGET_NS,
            |index| {
                let dy = if index % 2 == 0 { 50.0 } else { -50.0 };
                world.dispatch(ScrollCommand::Input(
                    Input::wheel(0.0, black_box(dy)),
                    black_box(&layers),
                ));
                world.drain().count();
                world.root().target()
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_snap_step() {
        let mut world = Measure::world();
        world.dispatch(ScrollCommand::SnapInit(SnapOptions::default()));
        for index in 0..500 {
            let rect = SnapRect {
                top: index as f64 * 900.0,
                left: 0.0,
                width: 1280.0,
                height: 800.0,
            };
            world.dispatch(ScrollCommand::SnapAddElement(
                rect,
                &[Align::Start, Align::Center],
            ));
        }
        Measure::timed(
            "snap.step.1000",
            1_000_000,
            Measure::SNAP_BUDGET_NS,
            |index| {
                world.dispatch(if index % 2 == 0 {
                    ScrollCommand::SnapNext
                } else {
                    ScrollCommand::SnapPrevious
                });
                world.drain().count();
                world.snap().and_then(Snap::current).unwrap_or_default() as f64
            },
        );
    }

    struct Scrawl;

    impl Scrawl {
        const TOKENS: [&'static str; 34] = [
            "M", "m", "L", "l", "H", "h", "V", "v", "C", "c", "S", "s", "Q", "q", "T", "t", "A",
            "a", "Z", "z", " ", ",", "-", "+", ".", "e", "0", "1", "7", "100", "1e9", "1e-9",
            "1e308", "\u{e9}",
        ];

        fn noise(dice: &mut Dice) -> String {
            let bytes: Vec<u8> = (0..dice.below(120)).map(|_| dice.next() as u8).collect();
            String::from_utf8_lossy(&bytes).into_owned()
        }

        fn soup(dice: &mut Dice) -> String {
            let mut text = String::from("M0 0 ");
            for _ in 0..dice.below(60) {
                text.push_str(dice.pick(&Self::TOKENS));
            }
            text
        }

        fn value(dice: &mut Dice) -> f64 {
            if !cfg!(miri) && dice.chance(0.05) {
                dice.pick(&[0.0, 1e9, -1e9, 1e-12, 5e8, 1.5e9])
            } else if dice.chance(0.3) {
                dice.below(5) as f64 * 10.0
            } else {
                dice.range(-500.0, 500.0)
            }
        }

        fn legal(dice: &mut Dice) -> String {
            let mut text = format!("M{} {}", Self::value(dice), Self::value(dice));
            for _ in 0..dice.below(8) {
                let (command, count) = dice.pick(&[
                    ('M', 2),
                    ('L', 2),
                    ('H', 1),
                    ('V', 1),
                    ('C', 6),
                    ('S', 4),
                    ('Q', 4),
                    ('T', 2),
                    ('A', 7),
                    ('Z', 0),
                ]);
                let command = if dice.chance(0.5) {
                    command.to_ascii_lowercase()
                } else {
                    command
                };
                text.push(command);
                for index in 0..count {
                    if count == 7 && (index == 3 || index == 4) {
                        text.push_str(if dice.chance(0.5) { " 1" } else { " 0" });
                    } else {
                        text.push_str(&format!(" {}", Self::value(dice)));
                    }
                }
            }
            text
        }

        fn tolerance(dice: &mut Dice) -> f64 {
            if cfg!(miri) {
                dice.pick(&[1.0, 10.0])
            } else if dice.chance(0.1) {
                dice.pick(&[0.0, -1.0, 1e-6, 1e6, f64::NAN, f64::INFINITY])
            } else {
                dice.pick(&[0.01, 0.1, 1.0, 10.0])
            }
        }

        fn check(path: &Path, dice: &mut Dice, text: &str) {
            assert!(path.points() <= Path::POINTS, "{text:?}");
            assert!(
                path.length().is_finite() && path.length() >= 0.0,
                "{text:?}"
            );
            for _ in 0..8 {
                let distance = if dice.chance(0.2) {
                    dice.pick(&[0.0, -1.0, f64::NAN, f64::INFINITY, path.length()])
                } else {
                    dice.range(0.0, path.length().max(1.0))
                };
                let station = path.at(distance);
                assert!(
                    station.spot.x.is_finite()
                        && station.spot.y.is_finite()
                        && station.angle.is_finite(),
                    "{text:?} bei {distance}: {station:?}"
                );
            }
        }
    }

    #[test]
    fn fuzz_path_text_never_panics() {
        let mut dice = Dice::seed(0xF1);
        let mut rig = Rig::new(Options::default());
        let mut accepted = 0;
        for round in 0..Dice::rounds(3000) {
            let text = match round % 3 {
                0 => Scrawl::noise(&mut dice),
                1 => Scrawl::soup(&mut dice),
                _ => Scrawl::legal(&mut dice),
            };
            let tolerance = Scrawl::tolerance(&mut dice);
            let reply = rig.send(FormCommand::Path(&text, tolerance));
            match reply.handle() {
                Some(handle) => {
                    accepted += 1;
                    Scrawl::check(rig.world.path(handle).expect("Pfad"), &mut dice, &text);
                    assert_eq!(rig.send(FormCommand::Discard(handle)), Reply::NONE);
                    assert_eq!(rig.send(FormCommand::Discard(handle)), Reply::UNKNOWN);
                }
                None => assert_eq!(reply, Reply::REJECTED, "{text:?}"),
            }
        }
        assert!(cfg!(miri) || accepted > 100, "nur {accepted} Pfade gelesen");
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri")]
    fn path_commands_add_remove_and_stay_bounded() {
        let mut rig = Rig::new(Options::default());
        let steps = [
            PathStep::Move(Spot::new(0.0, 0.0)),
            PathStep::Line(Spot::new(6.0, 8.0)),
        ];
        let first = rig
            .send(FormCommand::Steps(&steps, 0.1))
            .handle()
            .expect("Pfad");
        assert_eq!(rig.world.path(first).map(Path::length), Some(10.0));
        assert_eq!(rig.send(FormCommand::Path("M0", 0.1)), Reply::REJECTED);
        assert_eq!(
            rig.send(FormCommand::Path("M0 0", f64::NAN)),
            Reply::REJECTED
        );
        for _ in 1..Forms::PATHS {
            assert!(rig.send(FormCommand::Path("M0 0", 0.1)).handle().is_some());
        }
        assert_eq!(rig.send(FormCommand::Path("M0 0", 0.1)), Reply::REJECTED);
        assert_eq!(rig.send(FormCommand::Discard(first)), Reply::NONE);
        assert!(rig.world.path(first).is_none());
        assert!(rig.send(FormCommand::Path("M0 0", 0.1)).handle().is_some());
        assert_eq!(rig.send(FormCommand::Discard(first)), Reply::UNKNOWN);
    }

    struct Atelier {
        rig: Rig,
        lanes: Vec<Handle>,
        paths: Vec<Handle>,
        forms: Vec<Handle>,
        made: [u64; 6],
        recomputed: u64,
        rested: u64,
        print: Fingerprint,
    }

    impl Atelier {
        fn new() -> Self {
            Self {
                rig: Rig::new(Options::default()),
                lanes: Vec::new(),
                paths: Vec::new(),
                forms: Vec::new(),
                made: [0; 6],
                recomputed: 0,
                rested: 0,
                print: Fingerprint::new(),
            }
        }

        fn any(dice: &mut Dice, pool: &[Handle]) -> Handle {
            if pool.is_empty() || dice.chance(0.03) {
                Handle::from_raw(dice.below(3) << 32 | dice.below(4))
            } else {
                dice.pick(pool)
            }
        }

        fn number(dice: &mut Dice) -> f64 {
            if dice.chance(0.15) {
                dice.pick(&[
                    0.0,
                    1.0,
                    -1.0,
                    1e308,
                    -1e308,
                    1e-300,
                    f64::NAN,
                    f64::INFINITY,
                ])
            } else {
                dice.range(-1.5, 2.5)
            }
        }

        fn feed(&self, dice: &mut Dice) -> Feed {
            if dice.chance(0.2) {
                Feed::Fixed(Self::number(dice))
            } else {
                Feed::Lane(
                    Self::any(dice, &self.lanes),
                    if dice.chance(0.2) {
                        dice.below(5) as u8
                    } else {
                        0
                    },
                )
            }
        }

        fn keep(pool: &mut Vec<Handle>, reply: Reply, limit: usize) -> bool {
            let made = reply.handle().filter(|_| pool.len() < limit);
            pool.extend(made);
            made.is_some()
        }

        fn family(dice: &mut Dice) -> Vec<Node> {
            (0..dice.below(7) as u32)
                .map(|at| {
                    let id = if dice.chance(0.03) { 0 } else { at };
                    let block = Block::new(
                        Self::number(dice).clamp(-1e9, 1e9) * 100.0,
                        dice.range(-100.0, 100.0),
                        dice.pick(&[0.0, 1e-300, 1.0, 40.0, 1e9]),
                        dice.range(0.0, 80.0),
                    );
                    let node = Node::new(id, block);
                    if at > 0 && dice.chance(0.6) {
                        node.within(dice.below(u64::from(at) + 1) as u32)
                    } else {
                        node
                    }
                })
                .collect()
        }

        fn step(&mut self, dice: &mut Dice) {
            match dice.below(18) {
                0 if self.lanes.len() < 24 => {
                    let reply = self.rig.send(LaneCommand::Add {
                        target: 0,
                        property: 0,
                        kind: Kind::Vector(dice.pick(&[1, 2, 3, 3, 4, 4])),
                        start: [dice.range(-1.0, 2.0), dice.unit(), 0.0, 0.0],
                    });
                    Self::keep(&mut self.lanes, reply, 24);
                }
                1 if dice.chance(0.3) && !self.lanes.is_empty() => {
                    let index = dice.below(self.lanes.len() as u64) as usize;
                    let lane = self.lanes.swap_remove(index);
                    if dice.chance(0.5) || self.lanes.is_empty() {
                        self.rig.send(LaneCommand::Remove(lane));
                    } else {
                        let other = self.lanes.swap_remove(0);
                        self.rig.send(LaneCommand::RemoveMany(&[lane, other]));
                    }
                }
                2 => {
                    let text = Scrawl::legal(dice);
                    let tolerance = dice.pick(&[0.1, 1.0, 100.0]);
                    let reply = self.rig.send(FormCommand::Path(&text, tolerance));
                    if reply.handle().is_some() && self.paths.len() >= 8 {
                        let old = self.paths.swap_remove(dice.below(8) as usize);
                        self.rig.send(FormCommand::Discard(old));
                    }
                    Self::keep(&mut self.paths, reply, 16);
                }
                3 => {
                    let mut spec = TrailSpec::new(
                        Self::any(dice, &self.paths),
                        self.feed(dice),
                        Self::any(dice, &self.lanes),
                    );
                    if dice.chance(0.3) {
                        spec = spec.shifted(Self::number(dice));
                    }
                    let reply = self.rig.send(FormCommand::Trail(spec));
                    self.made[0] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                4 => {
                    let spec = MorphSpec::new(
                        Self::any(dice, &self.paths),
                        Self::any(dice, &self.paths),
                        self.feed(dice),
                    )
                    .sampled(dice.below(40) as usize);
                    let reply = self.rig.send(FormCommand::Morph(spec));
                    self.made[1] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                5 => {
                    let length = if dice.chance(0.2) {
                        Self::number(dice)
                    } else {
                        dice.range(0.0, 2000.0)
                    };
                    let spec =
                        StrokeSpec::new(length, self.feed(dice), Self::any(dice, &self.lanes))
                            .starting(self.feed(dice));
                    let reply = self.rig.send(FormCommand::Stroke(spec));
                    self.made[2] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                6 if dice.chance(0.4) && !self.forms.is_empty() => {
                    let index = dice.below(self.forms.len() as u64) as usize;
                    let form = self.forms.swap_remove(index);
                    self.rig.send(FormCommand::Remove(form));
                }
                7 => {
                    let path = Self::any(dice, &self.paths);
                    self.rig.send(FormCommand::Discard(path));
                }
                8 => {
                    let lanes = [Self::any(dice, &self.lanes)];
                    let keys = [Key::between(0.0, dice.range(0.0, 1.5)).lasting(50.0)];
                    let tracks = [TrackSpec::new(&lanes, &keys)];
                    let spec = ClipSpec {
                        tracks: &tracks,
                        playback: Playback::default(),
                    };
                    self.rig.send(ClipCommand::Create(&spec));
                }
                14 => {
                    let start = Scrawl::soup(dice);
                    let end = Scrawl::noise(dice);
                    let pool = if dice.chance(0.1) { "" } else { "\u{e9}x9" };
                    let spec = ScrambleSpec::new(&start, &end, self.feed(dice))
                        .drawn_from(pool)
                        .revealed(dice.pick(&[
                            Reveal::Left,
                            Reveal::Right,
                            Reveal::Center,
                            Reveal::Random,
                        ]))
                        .seeded(dice.next() as u32)
                        .settling(dice.range(-0.1, 1.1), dice.below(200) as u32);
                    let reply = self.rig.send(FormCommand::Scramble(&spec));
                    self.made[3] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                15 => {
                    let words: Vec<Block> = (0..dice.below(12))
                        .map(|_| {
                            Block::new(
                                Self::number(dice),
                                Self::number(dice) * 20.0,
                                dice.range(-0.05, 40.0),
                                dice.range(0.0, 20.0),
                            )
                        })
                        .collect();
                    let reply = self.rig.send(FormCommand::Lines(&words));
                    self.made[4] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                16 => {
                    let before = Self::family(dice);
                    let after = Self::family(dice);
                    let mut spec = FlipSpec::new(&before, &after, self.feed(dice));
                    if dice.chance(0.5) {
                        spec = spec.continuing(Self::any(dice, &self.forms));
                    }
                    let reply = self.rig.send(FormCommand::Flip(&spec));
                    if reply.handle().is_some() {
                        self.forms
                            .retain(|form| self.rig.world.form(*form).is_some());
                    }
                    self.made[5] += u64::from(Self::keep(&mut self.forms, reply, 64));
                }
                9 | 10 => {
                    let value = [Self::number(dice), Self::number(dice), 0.0, 0.0];
                    self.rig
                        .send(LaneCommand::Set(Self::any(dice, &self.lanes), value));
                }
                _ => {
                    let count = dice.below(4) as usize + 1;
                    self.rig.frames(count);
                }
            }
            self.rig.world.drain().for_each(drop);
        }

        fn state(&self) -> (Vec<u64>, Vec<u64>) {
            let world = &self.rig.world;
            let values = world.values().iter().map(|value| value.to_bits()).collect();
            let forms = self
                .forms
                .iter()
                .filter_map(|form| world.form(*form).map(Form::revision))
                .collect();
            (values, forms)
        }

        fn check(&mut self, context: &str) {
            let world = &self.rig.world;
            assert!(
                world.values().iter().all(|value| value.is_finite()),
                "{context}"
            );
            for form in &self.forms {
                self.print.add(world.text(*form).as_bytes());
                assert!(
                    world.points(*form).iter().all(|value| value.is_finite()),
                    "{context}"
                );
                for value in world.points(*form).iter().take(4) {
                    self.print.add(&value.to_bits().to_le_bytes());
                }
                self.recomputed += u64::from(world.form(*form).is_some_and(|f| f.revision() > 1));
            }
            for value in world.values() {
                self.print.add(&value.to_bits().to_le_bytes());
            }
            if !world.needs_frame() {
                let before = self.state();
                self.rig.frames(1);
                assert_eq!(self.state(), before, "{context}: Ruhe verändert");
                self.rested += 1;
            }
        }

        fn run(mut dice: Dice, rounds: usize) -> ([u64; 6], u64, u64, u64) {
            let mut made = [0; 6];
            let (mut recomputed, mut rested) = (0, 0);
            let mut print = Fingerprint::new();
            for round in 0..rounds {
                let mut atelier = Atelier::new();
                for step in 0..250 {
                    atelier.step(&mut dice);
                    atelier.check(&format!("Runde {round}, Schritt {step}"));
                }
                for (total, part) in made.iter_mut().zip(atelier.made) {
                    *total += part;
                }
                recomputed += atelier.recomputed;
                rested += atelier.rested;
                print.add(&atelier.print.value.to_le_bytes());
            }
            (made, recomputed, rested, print.value)
        }
    }

    #[test]
    fn fuzz_forms_hold_invariants() {
        let rounds = Dice::rounds(60);
        let (made, recomputed, rested, print) = Atelier::run(Dice::seed(0xF2), rounds);
        if !cfg!(miri) {
            assert!(made.iter().all(|&count| count > 0), "{made:?}");
            assert!(recomputed > 0 && rested > 0, "{recomputed} {rested}");
            assert_eq!(Atelier::run(Dice::seed(0xF2), rounds).3, print);
        }
    }

    #[test]
    fn a_form_sees_the_clip_of_the_same_frame() {
        let mut rig = Rig::new(Options::default());
        let lane = |rig: &mut Rig, width: u8| {
            rig.send(LaneCommand::Add {
                target: 0,
                property: 0,
                kind: Kind::Vector(width),
                start: [0.0; 4],
            })
            .handle()
            .expect("Spur")
        };
        let progress = lane(&mut rig, 1);
        let out = lane(&mut rig, 3);
        let path = rig
            .send(FormCommand::Path("M0 0 H200", 0.1))
            .handle()
            .expect("Pfad");
        let trail = rig
            .send(FormCommand::Trail(TrailSpec::new(
                path,
                Feed::Lane(progress, 0),
                out,
            )))
            .handle()
            .expect("Trail");
        let lanes = [progress];
        let keys = [Key::to(1.0).lasting(100.0).eased(Easing::Linear)];
        let tracks = [TrackSpec::new(&lanes, &keys)];
        let spec = ClipSpec {
            tracks: &tracks,
            playback: Playback::default(),
        };
        rig.send(ClipCommand::Create(&spec));
        let mut moved = 0;
        for _ in 0..12 {
            rig.frames(1);
            let at = rig.world.lanes().value(progress).expect("Fortschritt")[0];
            let x = rig.world.lanes().value(out).expect("Ort")[0];
            assert!((x - 200.0 * at).abs() < 1e-9, "{x} bei {at}");
            if rig.world.changed().contains(&progress.index()) {
                assert!(rig.world.changed().contains(&out.index()));
                moved += 1;
            }
        }
        assert!(moved > 3);
        assert_eq!(rig.world.lanes().value(out).expect("Ort")[0], 200.0);
        assert!(!rig.world.needs_frame());
        let revision = rig.world.form(trail).map(Form::revision);
        rig.send(LaneCommand::Set(progress, [0.25, 0.0, 0.0, 0.0]));
        assert!(rig.world.needs_frame());
        rig.frames(1);
        assert!((rig.world.lanes().value(out).expect("Ort")[0] - 50.0).abs() < 1e-9);
        assert_eq!(
            rig.world.form(trail).map(Form::revision),
            revision.map(|r| r + 1)
        );
    }

    #[test]
    #[ignore]
    fn messung_path_point() {
        let path = Path::parse(Measure::OUTLINE, Path::TOLERANCE).expect("Pfad");
        println!("path.points={} length={:.3}", path.points(), path.length());
        Measure::timed("path.point", 4_000_000, Measure::POINT_BUDGET_NS, |index| {
            let at = path.length() * ((index * 7919) % 1000) as f64 / 1000.0;
            path.at(black_box(at)).spot.x
        });
    }

    #[test]
    #[ignore]
    fn messung_path_parse() {
        Measure::timed("path.parse", 20_000, Measure::PARSE_BUDGET_NS, |_| {
            Path::parse(black_box(Measure::OUTLINE), Path::TOLERANCE)
                .map_or(0.0, |path| path.length())
        });
    }

    #[test]
    #[ignore]
    fn messung_form_morph() {
        let mut world = Measure::world();
        let mut path = |text: &str| {
            world
                .dispatch(FormCommand::Path(text, Path::TOLERANCE))
                .handle()
                .expect("Pfad")
        };
        let from = path(Measure::OUTLINE);
        let to = path("M0 0 H200 V120 H0 Z");
        let progress = Choreo::lanes(&mut world, 1)[0];
        let morph = world
            .dispatch(FormCommand::Morph(
                MorphSpec::new(from, to, Feed::Lane(progress, 0)).sampled(256),
            ))
            .handle()
            .expect("Morph");
        let mut now = 0.0;
        Measure::timed(
            "form.morph.256",
            200_000,
            Measure::MORPH_BUDGET_NS,
            |index| {
                let value = (index % 997) as f64 / 997.0;
                world.dispatch(LaneCommand::Set(
                    progress,
                    [black_box(value), 0.0, 0.0, 0.0],
                ));
                now += 1000.0 / 120.0;
                world.dispatch(Command::Frame(now));
                world.drain().count();
                world.points(morph)[7]
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_form_scramble() {
        let mut world = Measure::world();
        let progress = Choreo::lanes(&mut world, 1)[0];
        let (start, end) = ("a".repeat(256), "b".repeat(256));
        let spec = ScrambleSpec::new(&start, &end, Feed::Lane(progress, 0)).settling(1.0, 1000);
        let form = world
            .dispatch(FormCommand::Scramble(&spec))
            .handle()
            .expect("Text");
        let mut now = 0.0;
        Measure::timed(
            "form.scramble.256",
            100_000,
            Measure::SCRAMBLE_BUDGET_NS,
            |index| {
                let value = (index % 997 + 1) as f64 / 999.0;
                world.dispatch(LaneCommand::Set(
                    progress,
                    [black_box(value), 0.0, 0.0, 0.0],
                ));
                now += 1000.0 / 120.0;
                world.dispatch(Command::Frame(now));
                world.drain().count();
                f64::from(world.text(form).as_bytes()[7])
            },
        );
    }

    #[test]
    #[ignore]
    fn messung_form_flip() {
        let mut world = Measure::world();
        let progress = Choreo::lanes(&mut world, 1)[0];
        let nodes = |shift: f64| -> Vec<Node> {
            (0..1000u32)
                .map(|id| {
                    let at = f64::from(id) + shift;
                    let node = Node::new(id, Block::new(at, 2.0 * at, 100.0 + shift, 20.0));
                    if id == 0 {
                        node
                    } else {
                        node.within((id - 1) / 4)
                    }
                })
                .collect()
        };
        let (before, after) = (nodes(0.0), nodes(37.0));
        let spec = FlipSpec::new(&before, &after, Feed::Lane(progress, 0));
        let flip = world
            .dispatch(FormCommand::Flip(&spec))
            .handle()
            .expect("Flip");
        let mut now = 0.0;
        Measure::timed("form.flip.1000", 20_000, Measure::FLIP_BUDGET_NS, |index| {
            let value = (index % 997) as f64 / 997.0;
            world.dispatch(LaneCommand::Set(
                progress,
                [black_box(value), 0.0, 0.0, 0.0],
            ));
            now += 1000.0 / 120.0;
            world.dispatch(Command::Frame(now));
            world.drain().count();
            world.points(flip)[400]
        });
    }
    struct Console;

    impl Console {
        fn world() -> World {
            World::new(
                Options::default(),
                Dimensions::new(800.0, 600.0, 800.0, 3000.0),
                0.0,
            )
            .expect("Welt")
        }

        fn answer(world: &mut World, line: &str) -> Json {
            Json::parse(&Remote::run(world, line)).expect("Antwort ist JSON")
        }
    }

    #[test]
    fn script_moves_the_world_and_reads_it_back() {
        let mut world = Console::world();
        assert_eq!(
            Remote::run(&mut world, "{\"command\":\"scroll.to\",\"value\":1000}"),
            "{\"ok\":true}"
        );
        let lane = Console::answer(&mut world, "{\"command\":\"lane.add\",\"start\":5}");
        let handle = lane
            .get("handle")
            .and_then(Json::text)
            .expect("Spur")
            .to_owned();
        let line = format!(
            "{{\"command\":\"clip.create\",\"tracks\":[{{\"lanes\":[\"{handle}\"],\"to\":100,\"duration\":500,\"easing\":\"outQuad\"}}]}}"
        );
        let clip = Console::answer(&mut world, &line);
        assert_eq!(clip.get("ok"), Some(&Json::Bool(true)), "{clip:?}");
        assert!(clip.get("handle").is_some());
        let mut time = 0.0;
        while world.needs_frame() && time < 5000.0 {
            let line = format!("{{\"command\":\"world.frame\",\"time\":{time}}}");
            assert_eq!(
                Console::answer(&mut world, &line).get("ok"),
                Some(&Json::Bool(true))
            );
            time += Gap::FRAME_MS;
        }
        assert!(time < 5000.0, "Welt kommt zur Ruhe");
        let state = Json::parse(&Remote::read(&mut world)).expect("Lesebild ist JSON");
        assert_eq!(
            state.get("scroll").and_then(|scroll| scroll.get("value")),
            Some(&Json::Number(1000.0))
        );
        assert_eq!(state.get("needs_frame"), Some(&Json::Bool(false)));
        let values: Vec<Json> = world.values().iter().copied().map(Json::Number).collect();
        assert_eq!(
            state.get("values").and_then(Json::list),
            Some(values.as_slice())
        );
        assert!(values.contains(&Json::Number(100.0)));
        let events = state
            .get("events")
            .and_then(Json::list)
            .expect("Ereignisse");
        assert!(
            events
                .iter()
                .any(|event| event.get("area") == Some(&Json::Text("clip".into())))
        );
        assert!(
            events
                .iter()
                .any(|event| event.get("area") == Some(&Json::Text("scroll".into())))
        );
        let again = Json::parse(&Remote::read(&mut world)).expect("JSON");
        assert_eq!(
            again.get("events"),
            Some(&Json::List(Vec::new())),
            "Lesen leert die Ereignisse"
        );
    }

    #[test]
    fn script_names_every_failure_precisely() {
        let mut world = Console::world();
        for (line, answer) in [
            ("{", "{\"ok\":false,\"error\":\"malformed json\"}"),
            (
                "[]",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"command\"}",
            ),
            (
                "{\"command\":\"world.fly\"}",
                "{\"ok\":false,\"error\":\"unknown command\",\"field\":\"command\"}",
            ),
            (
                "{\"command\":\"world.frame\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"time\"}",
            ),
            (
                "{\"command\":\"world.frame\",\"time\":\"1\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"time\"}",
            ),
            (
                "{\"command\":\"lane.set\",\"lane\":\"x\",\"value\":1}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"lane\"}",
            ),
            (
                "{\"command\":\"lane.set\",\"lane\":1.5,\"value\":1}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"lane\"}",
            ),
            (
                "{\"command\":\"lane.set\",\"lane\":\"1\",\"value\":[1,2,3,4,5]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"value\"}",
            ),
            (
                "{\"command\":\"lane.add\",\"kind\":\"vector\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"width\"}",
            ),
            (
                "{\"command\":\"lane.add\",\"kind\":7}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"kind\"}",
            ),
            (
                "{\"command\":\"lane.add\",\"start\":[1,2]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"start\"}",
            ),
            (
                "{\"command\":\"scroll.input\",\"kind\":\"pinch\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"kind\"}",
            ),
            (
                "{\"command\":\"scroll.input\",\"kind\":\"wheel\",\"mode\":\"inch\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"mode\"}",
            ),
            (
                "{\"command\":\"pointer.down\",\"button\":70000}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"button\"}",
            ),
            (
                "{\"command\":\"link.click\",\"links\":[]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"current\"}",
            ),
            (
                "{\"command\":\"link.click\",\"current\":\"a\",\"links\":[1]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"links\"}",
            ),
            (
                "{\"command\":\"snap.init\",\"threshold\":{\"percent\":1,\"absolute\":2}}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"threshold\"}",
            ),
            (
                "{\"command\":\"snap.element\",\"top\":0,\"height\":10,\"align\":[\"middle\"]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"align\"}",
            ),
            (
                "{\"command\":\"snap.go\",\"index\":1.5}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"index\"}",
            ),
            (
                "{\"command\":\"clip.add\",\"clip\":\"1\",\"open\":\"1\",\"sync\":\"1\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"sync\"}",
            ),
            (
                "{\"command\":\"clip.add\",\"clip\":\"1\",\"plus\":1,\"minus\":1,\"tracks\":[]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"plus\"}",
            ),
            (
                "{\"command\":\"clip.add\",\"clip\":\"1\",\"place\":\"later\",\"tracks\":[]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"place\"}",
            ),
            (
                "{\"command\":\"state.define\",\"state\":1,\"values\":[[\"1\"]]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"values\"}",
            ),
            (
                "{\"command\":\"watch.add\",\"start\":0,\"size\":1,\"coupling\":\"eased\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"easing\"}",
            ),
            (
                "{\"command\":\"watch.add\",\"start\":0,\"size\":1,\"enter\":{\"container\":\"top\",\"target\":\"start\"}}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"enter\"}",
            ),
            (
                "{\"command\":\"watch.link\",\"watch\":\"1\",\"link\":{\"clip\":\"1\",\"cues\":[\"play\"]}}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"cues\"}",
            ),
            (
                "{\"command\":\"drag.add\",\"axis\":\"diagonal\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"axis\"}",
            ),
            (
                "{\"command\":\"drag.add\",\"start\":[1]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"start\"}",
            ),
            (
                "{\"command\":\"drag.add\",\"rubber\":{\"factor\":-1,\"limit\":1}}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"rubber\"}",
            ),
            (
                "{\"command\":\"drag.in_view\",\"drag\":\"1\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"bounds\"}",
            ),
            (
                "{\"command\":\"drag.down\",\"drag\":\"1\",\"time\":0,\"x\":0,\"y\":0,\"pointer_kind\":\"pen\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"pointer_kind\"}",
            ),
            (
                "{\"command\":\"path.add\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"d\"}",
            ),
            (
                "{\"command\":\"form.trail\",\"path\":\"1\",\"out\":\"1\",\"progress\":\"half\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"progress\"}",
            ),
            (
                "{\"command\":\"form.scramble\",\"start\":\"a\",\"end\":\"b\",\"progress\":0,\"reveal\":\"up\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"reveal\"}",
            ),
            (
                "{\"command\":\"form.flip\",\"before\":[{\"id\":1}],\"after\":[],\"progress\":0}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"x\"}",
            ),
            (
                "{\"command\":\"scroll.to\",\"value\":\"middle\"}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"value\"}",
            ),
            (
                "{\"command\":\"clip.create\",\"tracks\":[{\"lanes\":[],\"to\":1,\"easing\":\"wobble\"}]}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"easing\"}",
            ),
            (
                "{\"command\":\"clip.create\",\"tracks\":[],\"loop\":1.5}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"loop\"}",
            ),
            (
                "{\"command\":\"group.pause\",\"group\":4294967296}",
                "{\"ok\":false,\"error\":\"missing or invalid field\",\"field\":\"group\"}",
            ),
            (
                "{\"command\":\"lane.remove\",\"lane\":\"1\"}",
                "{\"ok\":false,\"flags\":[\"unknown\"]}",
            ),
            (
                "{\"command\":\"world.speed\",\"value\":-1}",
                "{\"ok\":false,\"flags\":[\"rejected\"]}",
            ),
        ] {
            assert_eq!(Remote::run(&mut world, line), answer, "{line}");
        }
    }

    #[test]
    fn every_script_name_reaches_its_own_command() {
        let mut broken = Vec::new();
        for name in Remote::NAMES {
            let mut world = Console::world();
            let extra = match name {
                "world.hidden" | "world.pace" | "motion.reduce" | "overflow.set"
                | "drag.enable" => ",\"value\":true",
                "scroll.input" => ",\"kind\":\"wheel\"",
                "drag.add" => ",\"start\":[0,0]",
                "form.scramble" => ",\"start\":\"a\",\"end\":\"b\"",
                "form.morph" => ",\"from\":\"1\",\"to\":\"1\"",
                "nested.detach" => ",\"nested\":1",
                "drag.in_view" => ",\"bounds\":{\"min\":[0,0],\"max\":[1,1]}",
                _ => "",
            };
            let line = format!(
                "{{\"command\":\"{name}\",\"time\":0,\"value\":1,\"capacity\":0,\"width\":800,\"height\":600,\"scroll_width\":800,\"scroll_height\":2000,\"lane\":\"1\",\"clip\":\"1\",\"group\":1,\"decimals\":2,\"follower\":\"1\",\"watch\":\"1\",\"drag\":\"1\",\"gesture\":\"1\",\"form\":\"1\",\"duration\":100,\"tracks\":[],\"path\":\"1\",\"out\":\"1\",\"label\":1,\"marker\":1,\"state\":1,\"id\":1,\"index\":0,\"top\":0,\"current\":\"https://a.test/\",\"x\":0,\"y\":0,\"start\":0,\"size\":100,\"d\":\"M0 0 L1 1\",\"progress\":0.5,\"to\":1,\"length\":10,\"blocks\":[],\"before\":[],\"after\":[],\"values\":[],\"lanes\":[\"1\"]{extra}}}"
            );
            let answer = Console::answer(&mut world, &line);
            if answer.get("error").is_some() {
                broken.push(format!("{name}: {}", answer.written()));
            }
        }
        assert_eq!(broken, Vec::<String>::new());
        let mut unique = Remote::NAMES.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), Remote::NAMES.len());
    }

    #[test]
    fn remote_moves_every_area_through_text() {
        let mut world = Console::world();
        let mut time = 0.0;
        let mut events: Vec<Json> = Vec::new();
        let run = |world: &mut World, line: &str| {
            let answer = Console::answer(world, line);
            assert_eq!(
                answer.get("ok"),
                Some(&Json::Bool(true)),
                "{line} -> {answer:?}"
            );
            answer
                .get("handle")
                .and_then(Json::text)
                .map(str::to_owned)
                .unwrap_or_default()
        };
        let settle = |world: &mut World, time: &mut f64, events: &mut Vec<Json>, ms: f64| {
            let end = *time + ms;
            while *time < end {
                *time += Gap::FRAME_MS;
                world.dispatch(Command::Frame(*time));
            }
            let state = Json::parse(&Remote::read(world)).expect("Lesebild");
            events.extend(
                state
                    .get("events")
                    .and_then(Json::list)
                    .unwrap_or(&[])
                    .iter()
                    .cloned(),
            );
            state
        };
        run(
            &mut world,
            "{\"command\":\"scroll.input\",\"kind\":\"wheel\",\"dy\":300}",
        );
        settle(&mut world, &mut time, &mut events, 2000.0);
        assert_eq!(world.root().scroll(), 300.0, "Mausrad");
        run(
            &mut world,
            "{\"command\":\"snap.init\",\"kind\":\"mandatory\",\"threshold\":\"viewport\"}",
        );
        run(&mut world, "{\"command\":\"snap.add\",\"value\":0}");
        run(&mut world, "{\"command\":\"snap.add\",\"value\":1200}");
        run(&mut world, "{\"command\":\"snap.go\",\"index\":1}");
        settle(&mut world, &mut time, &mut events, 3000.0);
        assert_eq!(world.root().scroll(), 1200.0, "Snap");
        run(&mut world, "{\"command\":\"snap.stop\"}");
        let drag = run(
            &mut world,
            "{\"command\":\"drag.add\",\"axis\":\"horizontal\"}",
        );
        for (verb, at, x) in [
            ("down", 0.0, 0.0),
            ("move", 16.0, 30.0),
            ("move", 32.0, 60.0),
            ("up", 48.0, 60.0),
        ] {
            let stamp = time + at;
            run(
                &mut world,
                &format!(
                    "{{\"command\":\"drag.{verb}\",\"drag\":\"{drag}\",\"time\":{stamp},\"x\":{x},\"y\":{x}}}"
                ),
            );
        }
        settle(&mut world, &mut time, &mut events, 3000.0);
        let handle = Handle::from_raw(drag.parse().expect("Handle"));
        let position = world.drag(handle).expect("Drag").position();
        assert!(
            position[0] > 60.0 && position[1] == 0.0,
            "Wurf nur waagerecht: {position:?}"
        );
        let gesture = run(&mut world, "{\"command\":\"gesture.add\"}");
        for (verb, at) in [("down", 0.0), ("up", 40.0)] {
            let stamp = time + at;
            run(
                &mut world,
                &format!(
                    "{{\"command\":\"gesture.{verb}\",\"gesture\":\"{gesture}\",\"time\":{stamp},\"x\":5,\"y\":5,\"pointer_kind\":\"touch\"}}"
                ),
            );
        }
        settle(&mut world, &mut time, &mut events, 1000.0);
        let lane = run(&mut world, "{\"command\":\"lane.add\"}");
        let watch = run(
            &mut world,
            "{\"command\":\"watch.add\",\"start\":0,\"size\":2000,\"enter\":{\"container\":\"start\",\"target\":\"start\"},\"leave\":{\"container\":\"start\",\"target\":\"end\"}}",
        );
        run(
            &mut world,
            &format!(
                "{{\"command\":\"watch.link\",\"watch\":\"{watch}\",\"link\":{{\"lane\":\"{lane}\",\"from\":0,\"to\":100}}}}"
            ),
        );
        run(
            &mut world,
            "{\"command\":\"scroll.to\",\"value\":1000,\"immediate\":true}",
        );
        settle(&mut world, &mut time, &mut events, 500.0);
        let linked = world
            .lanes()
            .value(Handle::from_raw(lane.parse().expect("Handle")))
            .map(|values| values[0]);
        assert_eq!(linked, Some(50.0), "Watch schreibt die Spur");
        let path = run(
            &mut world,
            "{\"command\":\"path.add\",\"d\":\"M0 0 L100 0\"}",
        );
        let out = run(
            &mut world,
            "{\"command\":\"lane.add\",\"kind\":\"vector\",\"width\":3}",
        );
        run(
            &mut world,
            &format!(
                "{{\"command\":\"form.trail\",\"path\":\"{path}\",\"progress\":0.25,\"out\":\"{out}\"}}"
            ),
        );
        settle(&mut world, &mut time, &mut events, 100.0);
        let spot = world
            .lanes()
            .value(Handle::from_raw(out.parse().expect("Handle")))
            .map(|values| values[0]);
        assert_eq!(spot, Some(25.0), "Trail");
        let target = run(&mut world, "{\"command\":\"lane.add\"}");
        let timeline = run(&mut world, "{\"command\":\"clip.open\",\"autoplay\":false}");
        run(
            &mut world,
            &format!(
                "{{\"command\":\"clip.add\",\"clip\":\"{timeline}\",\"tracks\":[{{\"lanes\":[\"{target}\"],\"to\":40,\"duration\":200}}]}}"
            ),
        );
        run(
            &mut world,
            &format!(
                "{{\"command\":\"clip.marker\",\"clip\":\"{timeline}\",\"marker\":7,\"at\":100}}"
            ),
        );
        run(
            &mut world,
            &format!("{{\"command\":\"clip.seal\",\"clip\":\"{timeline}\"}}"),
        );
        run(
            &mut world,
            &format!("{{\"command\":\"clip.play\",\"clip\":\"{timeline}\"}}"),
        );
        settle(&mut world, &mut time, &mut events, 1000.0);
        let reached = world
            .lanes()
            .value(Handle::from_raw(target.parse().expect("Handle")))
            .map(|values| values[0]);
        assert_eq!(reached, Some(40.0), "Timeline");
        run(
            &mut world,
            &format!("{{\"command\":\"lane.remove_many\",\"lanes\":[\"{target}\",\"{out}\"]}}"),
        );
        assert!(
            world
                .lanes()
                .value(Handle::from_raw(target.parse().expect("Handle")))
                .is_none()
        );
        let signal = |area: &str, signal: &str| {
            events.iter().any(|event| {
                event.get("area") == Some(&Json::Text(area.into()))
                    && event.get("signal") == Some(&Json::Text(signal.into()))
            })
        };
        for (area, name) in [
            ("scroll", "snap_complete"),
            ("drag", "grabbed"),
            ("drag", "released"),
            ("gesture", "tap"),
            ("watch", "enter"),
            ("clip", "marker"),
            ("clip", "completed"),
        ] {
            assert!(signal(area, name), "Ereignis {area}.{name} fehlt");
        }
    }

    #[test]
    fn remote_drag_takes_decay_and_spring() {
        let throw = |extra: &str| {
            let mut world = Console::world();
            let answer =
                Console::answer(&mut world, &format!("{{\"command\":\"drag.add\"{extra}}}"));
            assert_eq!(
                answer.get("ok"),
                Some(&Json::Bool(true)),
                "{extra}: {answer:?}"
            );
            let drag = answer
                .get("handle")
                .and_then(Json::text)
                .expect("Handle")
                .to_owned();
            for (verb, time, x) in [
                ("down", 0.0, 0.0),
                ("move", 16.0, 30.0),
                ("move", 32.0, 60.0),
                ("up", 48.0, 60.0),
            ] {
                Console::answer(
                    &mut world,
                    &format!(
                        "{{\"command\":\"drag.{verb}\",\"drag\":\"{drag}\",\"time\":{time},\"x\":{x},\"y\":0}}"
                    ),
                );
            }
            let mut time = 48.0;
            while time < 5000.0 {
                time += Gap::FRAME_MS;
                world.dispatch(Command::Frame(time));
            }
            world
                .drag(Handle::from_raw(drag.parse().expect("Handle")))
                .expect("Drag")
                .position()[0]
        };
        let standard = throw("");
        let short = throw(",\"decay\":{\"exponential\":0.05}");
        let braked = throw(",\"decay\":{\"brake\":0.01}");
        assert!(
            standard > 60.0 && short > 60.0 && short < standard,
            "{standard} {short}"
        );
        assert!(braked > 60.0 && braked != standard, "{braked}");
        throw(",\"spring\":{\"bounce\":0.2,\"duration\":400}");
        throw(",\"spring\":{\"stiffness\":200,\"damping\":20}");
        let mut world = Console::world();
        for (extra, field) in [
            (",\"decay\":{\"exponential\":0}", "decay"),
            (",\"decay\":{\"exponential\":1,\"brake\":1}", "decay"),
            (",\"decay\":7", "decay"),
            (",\"spring\":{\"damping\":1}", "stiffness"),
            (",\"spring\":{\"bounce\":0.2}", "duration"),
        ] {
            let answer =
                Console::answer(&mut world, &format!("{{\"command\":\"drag.add\"{extra}}}"));
            assert_eq!(
                answer.get("field"),
                Some(&Json::Text(field.into())),
                "{extra}: {answer:?}"
            );
        }
    }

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

    #[test]
    fn fuzz_script_lines_always_answer_in_json() {
        const KEYS: [&str; 36] = [
            "time", "value", "lane", "clip", "start", "kind", "width", "tracks", "to", "from",
            "duration", "easing", "loop", "group", "nested", "decimals", "drag", "gesture", "path",
            "out", "progress", "x", "y", "dx", "dy", "index", "id", "top", "height", "state",
            "watch", "size", "layers", "axis", "bounds", "d",
        ];
        let mut dice = Dice::seed(0x5C21);
        let rounds = Dice::rounds(40);
        for _ in 0..rounds {
            let mut world = Console::world();
            let mut handles: Vec<String> = Vec::new();
            for step in 0..120 {
                let name = if dice.chance(0.05) {
                    "world.nothing"
                } else {
                    dice.pick(&Remote::NAMES)
                };
                let mut fields = vec![("command".to_owned(), Json::Text(name.into()))];
                for _ in 0..dice.below(5) {
                    fields.push((dice.pick(&KEYS).to_owned(), dice.json(&handles, 2)));
                }
                if name == "world.frame" {
                    fields.push(("time".into(), Json::Number(step as f64 * Gap::FRAME_MS)));
                }
                let mut line = Json::Object(fields).written();
                if dice.chance(0.05) {
                    let mut cut = dice.below(line.len() as u64) as usize;
                    while !line.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    line.truncate(cut);
                }
                let answer =
                    Json::parse(&Remote::run(&mut world, &line)).expect("Antwort ist JSON");
                assert!(
                    answer.get("ok").and_then(Json::boolean).is_some(),
                    "{line} -> {answer:?}"
                );
                if let Some(handle) = answer.get("handle").and_then(Json::text) {
                    handles.push(handle.to_owned());
                }
                assert!(
                    world.values().iter().all(|value| value.is_finite()),
                    "{line}"
                );
            }
            let state = Json::parse(&Remote::read(&mut world)).expect("Lesebild ist JSON");
            assert!(state.get("events").and_then(Json::list).is_some());
        }
    }

    #[test]
    fn fuzz_json_round_trips_and_never_panics() {
        let mut dice = Dice::seed(0x7A50);
        let rounds = Dice::rounds(40);
        for _ in 0..rounds * 50 {
            let value = dice.json(&[], 4);
            let text = value.written();
            assert_eq!(Json::parse(&text), Ok(value), "{text}");
            let bytes: Vec<u8> = text
                .bytes()
                .map(|byte| {
                    if dice.chance(0.05) {
                        b"{}[],:\"\\-0e.tn \x01"[dice.below(15) as usize]
                    } else {
                        byte
                    }
                })
                .collect();
            let _ = Json::parse(&String::from_utf8_lossy(&bytes));
        }
    }
}

#[cfg(test)]
mod order_tests {
    struct Order;

    impl Order {
        const FILES: [(&'static str, &'static str); 6] = [
            ("base.rs", include_str!("base.rs")),
            ("tween.rs", include_str!("tween.rs")),
            ("scroll.rs", include_str!("scroll.rs")),
            ("drag.rs", include_str!("drag.rs")),
            ("form.rs", include_str!("form.rs")),
            ("lib.rs", include_str!("lib.rs")),
        ];
        const CRATES: [&'static str; 2] = ["ruanim-mcp/src/main.rs", "ruanim-web/src/lib.rs"];
        const BRIDGE: &'static str = "ruanim-web/src/lib.rs";
        const SAFE: &'static str = "#![forbid(unsafe_code)]";
        const ENTRY: &'static str = "fn main() -> ExitCode {";
        const CLASSES: [&'static [&'static str]; 6] = [
            &[
                "Maths",
                "Text",
                "Ticks",
                "Pace",
                "Gap",
                "Throttle",
                "TempoCommand",
                "Tempo",
                "Handle",
                "Slots",
                "Random",
                "Shape",
                "Jump",
                "Bezier",
                "Stops",
                "Spring",
                "Decay",
                "Easing",
                "Countdown",
                "Motion",
                "Curve",
                "Step",
                "Animate",
                "Cue",
                "Reply",
                "Invalid",
                "Spill",
                "Json",
                "Space",
                "Color",
                "Matrix",
                "Tracker",
                "Detents",
                "Rubber",
                "Kind",
                "LaneCommand",
                "Lane",
                "Lanes",
                "TraceEntry",
                "Trace",
            ],
            &[
                "Origin",
                "Course",
                "Stagger",
                "Spread",
                "Each",
                "Goal",
                "Key",
                "Percent",
                "Composition",
                "Modifier",
                "Rule",
                "TrackSpec",
                "Repeat",
                "Playback",
                "ClipSpec",
                "Nudge",
                "Position",
                "Piece",
                "Part",
                "Pane",
                "Script",
                "Draft",
                "Segment",
                "Run",
                "Strand",
                "Timing",
                "Window",
                "Track",
                "Stage",
                "Playhead",
                "ClipSignal",
                "ClipEvent",
                "ClipCommand",
                "Claim",
                "Desk",
                "Clip",
                "FollowCommand",
                "GroupCommand",
                "Defaults",
                "Follower",
                "Bundle",
                "Followers",
                "Clips",
                "Sample",
                "Sense",
                "Knot",
                "Bake",
            ],
            &[
                "Axis",
                "Gestures",
                "Dimensions",
                "DeltaMode",
                "Input",
                "Phase",
                "Gesture",
                "VirtualScroll",
                "Layer",
                "Selection",
                "Url",
                "Flags",
                "UserData",
                "Scrolling",
                "Nesting",
                "Element",
                "Target",
                "Request",
                "Inertia",
                "Options",
                "Signal",
                "Flight",
                "Band",
                "Outcome",
                "Engine",
                "SnapKind",
                "Threshold",
                "SnapOptions",
                "Side",
                "Offset",
                "Mark",
                "Edge",
                "Align",
                "SnapRect",
                "SnapElement",
                "Snap",
                "Scope",
                "Source",
                "ScrollEvent",
                "ScrollCommand",
                "Nest",
                "Scrollers",
                "Coupling",
                "WatchSpec",
                "Link",
                "WatchOrder",
                "WatchCommand",
                "WatchSignal",
                "WatchEvent",
                "Zone",
                "Watch",
                "Watches",
            ],
            &[
                "ContactKind",
                "Contact",
                "DragAxis",
                "DragBounds",
                "DragSnap",
                "Rail",
                "Throw",
                "DragEdge",
                "DragSpec",
                "DragCommand",
                "DragPhase",
                "DragSignal",
                "DragEvent",
                "Hold",
                "Ride",
                "Drag",
                "Drags",
                "RecognizerSpec",
                "RecognizerCommand",
                "Heading",
                "RecognizerSignal",
                "RecognizerEvent",
                "Finger",
                "Duo",
                "Recognizer",
                "Recognizers",
            ],
            &[
                "Spot",
                "PathStep",
                "Scanner",
                "Cubic",
                "Bow",
                "Leg",
                "Station",
                "Pen",
                "Path",
                "Feed",
                "TrailSpec",
                "MorphSpec",
                "StrokeSpec",
                "Trail",
                "Morph",
                "Stroke",
                "Block",
                "Reveal",
                "ScrambleSpec",
                "Scramble",
                "Lines",
                "Node",
                "Change",
                "FlipSpec",
                "FlipNode",
                "Flip",
                "Craft",
                "Form",
                "FormCommand",
                "Forms",
            ],
            &["Command", "Event", "World", "Remote"],
        ];
        const FORBIDDEN: [&'static str; 14] = [
            "!command.finite()",
            "Rc<",
            "RefCell",
            "dyn ",
            "thread_local",
            "static mut",
            "unsafe {",
            "unsafe fn",
            "unsafe impl",
            "panic!",
            ".unwrap(",
            ".expect(",
            "println!",
            "eprintln!",
        ];
        const FORMULAS: [&'static str; 13] = [
            ".exp(", ".powf(", ".powi(", ".sqrt(", ".cbrt(", ".hypot(", ".atan2(", ".ln(",
            ".log2(", ".log10(", ".sin(", ".cos(", ".tan(",
        ];
        const FORMULA_RATCHET: [usize; 6] = [usize::MAX, 0, 0, 0, 0, 0];
        const LOOSE: [&'static str; 4] = ["fn ", "const ", "static ", "type "];
        const WASM_PROFILE: [&'static str; 5] = [
            "inherits = \"release\"",
            "opt-level = \"z\"",
            "lto = true",
            "codegen-units = 1",
            "panic = \"abort\"",
        ];

        fn wasm_profile_misses(manifest: &str) -> Vec<&'static str> {
            let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
            let section: Vec<&str> = lines
                .iter()
                .position(|line| *line == "[profile.wasm]")
                .map_or(&[][..], |start| &lines[start + 1..])
                .iter()
                .take_while(|line| !line.starts_with('['))
                .copied()
                .collect();
            Order::WASM_PROFILE
                .into_iter()
                .filter(|setting| !section.contains(setting))
                .collect()
        }

        fn wasm_builds_use_profile(readme: &str) -> bool {
            let builds: Vec<&str> = readme
                .lines()
                .filter(|line| {
                    line.contains("cargo build") && line.contains("wasm32-unknown-unknown")
                })
                .collect();
            !builds.is_empty() && builds.iter().all(|line| line.contains("--profile wasm"))
        }

        fn every() -> Vec<(&'static str, String)> {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            let mut files: Vec<(&'static str, String)> = Order::FILES
                .iter()
                .map(|(name, text)| (*name, (*text).to_owned()))
                .collect();
            for name in Order::CRATES {
                match std::fs::read_to_string(root.join(name)) {
                    Ok(text) => files.push((name, text)),
                    Err(_) => println!("Wächter: {name} fehlt, geprüft wird nur der Kern"),
                }
            }
            files
        }

        fn code(text: &str) -> String {
            let mut kept = String::new();
            let mut rest = text;
            while let Some(start) = rest.find("\n#[cfg(test)]") {
                kept.push_str(&rest[..=start]);
                let block = &rest[start + 1..];
                rest = block.find("\n}\n").map_or("", |end| &block[end + 3..]);
            }
            kept.push_str(rest);
            kept.split_inclusive('\n')
                .map(|line| {
                    let trimmed = line.trim_start();
                    if trimmed.starts_with("///") || trimmed.starts_with("//!") {
                        "\n"
                    } else {
                        line
                    }
                })
                .collect()
        }

        fn comments(text: &str) -> Vec<usize> {
            let mut found = Vec::new();
            let mut line = 1;
            let mut quoted = false;
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\n' => line += 1,
                    '\\' if quoted => {
                        if chars.next() == Some('\n') {
                            line += 1;
                        }
                    }
                    '"' => quoted = !quoted,
                    '\'' if !quoted => {
                        let mut ahead = chars.clone();
                        let literal = match ahead.next() {
                            Some('\\') => ahead.position(|next| next == '\'').map(|at| at + 2),
                            Some(_) => (ahead.next() == Some('\'')).then_some(2),
                            None => None,
                        };
                        for _ in 0..literal.unwrap_or(0) {
                            chars.next();
                        }
                    }
                    '/' if !quoted && matches!(chars.peek(), Some('/' | '*')) => {
                        found.push(line);
                        if chars.peek() == Some(&'/') {
                            for next in chars.by_ref() {
                                if next == '\n' {
                                    line += 1;
                                    break;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            let lines: Vec<&str> = text.lines().collect();
            found.retain(|&number| !Self::documented(&lines, number - 1));
            found
        }

        fn documented(lines: &[&str], index: usize) -> bool {
            let line = lines.get(index).map_or("", |line| line.trim_start());
            if line.starts_with("//!") {
                return lines[..index].iter().all(|line| line.starts_with("//!"));
            }
            if line != "///" && !line.starts_with("/// ") {
                return false;
            }
            let Some(item) = lines[index + 1..].iter().find(|line| {
                let line = line.trim_start();
                !line.starts_with("///") && !line.starts_with("#[")
            }) else {
                return false;
            };
            let trimmed = item.trim_start();
            if trimmed.starts_with("pub ") || trimmed.starts_with(|c: char| c.is_ascii_uppercase())
            {
                return true;
            }
            let indent = item.len() - trimmed.len();
            let field = trimmed
                .split_once(": ")
                .is_some_and(|(name, _)| name.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
            field
                && lines[..index]
                    .iter()
                    .rev()
                    .find(|line| {
                        let open = line.trim_start();
                        !open.is_empty()
                            && !open.starts_with("///")
                            && line.len() - open.len() < indent
                    })
                    .map(|open| open.trim())
                    .is_some_and(|open| {
                        open.starts_with(|c: char| c.is_ascii_uppercase()) && open.ends_with('{')
                    })
        }

        fn classes(text: &str) -> Vec<String> {
            Self::code(text)
                .lines()
                .filter_map(|line| {
                    let line = line
                        .strip_prefix("pub(crate) ")
                        .or_else(|| line.strip_prefix("pub "))
                        .unwrap_or(line);
                    let rest = ["struct ", "enum ", "trait "]
                        .iter()
                        .find_map(|kind| line.strip_prefix(kind))?;
                    let end = rest
                        .find(|c: char| !c.is_alphanumeric() && c != '_')
                        .unwrap_or(rest.len());
                    Some(rest[..end].to_owned())
                })
                .collect()
        }

        fn mentions(text: &str, word: &str) -> bool {
            let bytes = text.as_bytes();
            let inside = |index: usize| {
                bytes
                    .get(index)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
            };
            let quoted = |start: usize| {
                bytes.get(start.wrapping_sub(1)) == Some(&b'"')
                    && bytes.get(start + word.len()) == Some(&b'"')
            };
            text.match_indices(word).any(|(start, _)| {
                !inside(start.wrapping_sub(1)) && !inside(start + word.len()) && !quoted(start)
            })
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_files_are_exactly_the_areas() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found: Vec<String> = std::fs::read_dir(folder)
            .expect("src lesbar")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        let mut listed: Vec<String> = Order::FILES
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect();
        listed.sort();
        assert_eq!(
            found, listed,
            "neue Dateien nur nach ausdrücklicher Entscheidung des Nutzers"
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_wasm_profile_is_small_and_release_stays() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml lesbar");
        assert_eq!(
            Order::wasm_profile_misses(&manifest),
            Vec::<&str>::new(),
            "fehlt in [profile.wasm]"
        );
        let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
        assert!(
            !lines.contains(&"[profile.release]"),
            "release bleibt unverändert für Messtests und Fuzzing"
        );
        let readme = std::fs::read_to_string(root.join("README.md")).expect("README lesbar");
        assert!(
            Order::wasm_builds_use_profile(&readme),
            "der WASM-Bauaufruf im README benutzt --profile wasm"
        );
        assert!(
            readme.contains(
                "cargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown"
            )
        );
        assert!(readme.contains("target/wasm32-unknown-unknown/wasm/ruanim_web.wasm"));
        assert!(!readme.contains("about 575 KB"));
    }

    #[test]
    fn order_wasm_guard_sees_every_missing_setting() {
        let good = "[package]\nname = \"x\"\n\n[profile.wasm]\ninherits = \"release\"\nopt-level = \"z\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\n";
        assert_eq!(Order::wasm_profile_misses(good), Vec::<&str>::new());
        assert_eq!(Order::wasm_profile_misses("[package]\n").len(), 5);
        let loose = good.replace("lto = true", "lto = false");
        assert_eq!(Order::wasm_profile_misses(&loose), ["lto = true"]);
        let fast = good.replace("opt-level = \"z\"", "opt-level = 3");
        assert_eq!(Order::wasm_profile_misses(&fast), ["opt-level = \"z\""]);
        let alone = good.replace("inherits = \"release\"\n", "");
        assert_eq!(
            Order::wasm_profile_misses(&alone),
            ["inherits = \"release\""]
        );
        let elsewhere =
            good.replace("panic = \"abort\"\n", "") + "\n[profile.dev]\npanic = \"abort\"\n";
        assert_eq!(
            Order::wasm_profile_misses(&elsewhere),
            ["panic = \"abort\""]
        );
        let units = good.replace("codegen-units = 1", "codegen-units = 16");
        assert_eq!(Order::wasm_profile_misses(&units), ["codegen-units = 1"]);
        let profiled = "```sh\ncargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown\n```\n";
        assert!(Order::wasm_builds_use_profile(profiled));
        let released = profiled.replace("--profile wasm", "--release");
        assert!(!Order::wasm_builds_use_profile(&released));
        assert!(!Order::wasm_builds_use_profile("no build here\n"));
        assert!(!Order::wasm_builds_use_profile(&format!(
            "{profiled}{released}"
        )));
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_has_no_comments() {
        for (name, text) in Order::every() {
            assert_eq!(
                Order::comments(&text),
                Vec::<usize>::new(),
                "Kommentare in {name}"
            );
        }
    }

    #[test]
    fn order_guards_see_through_strings_and_every_test_block() {
        let text = "a\n// eins\nlet x = \"https://a\"; // zwei\nlet c = '\"'; /* drei */\nlet q = '\\'';\n";
        assert_eq!(Order::comments(text), [2, 3, 4]);
        let text = "//! crate\n/// don't \"x\"\n#[derive(Debug)]\npub struct A;\n/// hidden\nstruct B;\nfn c() {\n    //! inner\n}\n//// four\npub fn d() {}\n";
        assert_eq!(Order::comments(text), [5, 8, 10]);
        let text = "fn a() {}\n#[cfg(test)]\nmod t {\n    x\n}\nfn b() {}\n#[cfg(test)]\nmod u {\n}\nfn c() {}\n";
        assert_eq!(Order::code(text), "fn a() {}\nfn b() {}\nfn c() {}\n");
        assert!(Order::mentions("x = Cubic::new();", "Cubic"));
        assert!(!Order::mentions(
            "\"Cubic\" => 3, \"inCubic\", MyCubic",
            "Cubic"
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_only_classes_live_at_the_top() {
        for (name, text) in Order::every() {
            for line in Order::code(&text).lines() {
                let line = line
                    .strip_prefix("pub(crate) ")
                    .or_else(|| line.strip_prefix("pub "))
                    .unwrap_or(line);
                assert!(
                    !Order::LOOSE.iter().any(|loose| line.starts_with(loose))
                        || line == Order::ENTRY,
                    "freies Element außerhalb einer Klasse in {name}: {line}"
                );
            }
        }
    }

    #[test]
    fn order_every_class_has_one_place() {
        let mut all = Vec::new();
        for ((name, text), expected) in Order::FILES.iter().zip(Order::CLASSES) {
            assert_eq!(
                Order::classes(text),
                expected,
                "Klassen in {name} weichen von der Tabelle ab (Reihenfolge der Datei)"
            );
            all.extend_from_slice(expected);
        }
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "Klassenname doppelt vergeben");
    }

    #[test]
    fn order_areas_use_only_lower_areas() {
        for (level, (name, text)) in Order::FILES.iter().enumerate() {
            let code = Order::code(text);
            for higher in &Order::CLASSES[level + 1..] {
                for class in *higher {
                    assert!(
                        !Order::mentions(&code, class),
                        "{name} verweist nach oben auf {class}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_forbidden_words_stay_out() {
        for (name, text) in Order::every() {
            let code = Order::code(&text);
            let bridge = name == Order::BRIDGE;
            for word in Order::FORBIDDEN {
                if !(bridge && word.starts_with("unsafe")) {
                    assert!(!code.contains(word), "{word} in {name}");
                }
            }
            assert!(
                bridge
                    || name != "lib.rs" && !name.starts_with("ruanim-")
                    || code.contains(Order::SAFE),
                "{name} ohne {}",
                Order::SAFE
            );
        }
    }

    #[test]
    fn order_every_command_is_a_text_command() {
        let mut named: Vec<String> = Order::FILES
            .iter()
            .flat_map(|(_, text)| {
                let code = Order::code(text);
                code.match_indices("=> \"")
                    .filter_map(|(at, marker)| {
                        let rest = &code[at + marker.len()..];
                        let name = &rest[..rest.find('"')?];
                        let mut parts = name.split('.');
                        let area = parts.next()?;
                        let verb = parts.next()?;
                        let word = |part: &str| {
                            !part.is_empty()
                                && part.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                        };
                        (parts.next().is_none() && word(area) && word(verb))
                            .then(|| name.to_owned())
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        named.sort_unstable();
        named.dedup();
        let mut listed: Vec<String> = crate::Remote::NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        listed.sort_unstable();
        assert_eq!(
            named, listed,
            "jeder Befehlsname steht genau einmal in Remote::NAMES"
        );
    }

    #[test]
    fn order_formulas_live_in_the_foundation() {
        for ((name, text), allowed) in Order::FILES.iter().zip(Order::FORMULA_RATCHET) {
            let code = Order::code(text);
            let count: usize = Order::FORMULAS
                .iter()
                .map(|formula| code.matches(formula).count())
                .sum();
            assert!(
                count <= allowed,
                "Fachrechnung außerhalb des Fundaments in {name}: {count}, erlaubt {allowed}"
            );
            if allowed != usize::MAX {
                assert_eq!(
                    count, allowed,
                    "Ratsche in {name} senken: jetzt {count}, Tabelle {allowed}"
                );
            }
        }
    }
}
