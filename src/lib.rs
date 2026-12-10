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
#![cfg_attr(
    not(all(
        feature = "scroll",
        feature = "tween",
        feature = "drag",
        feature = "form"
    )),
    allow(dead_code)
)]

pub mod base;
#[cfg(feature = "drag")]
pub mod drag;
#[cfg(feature = "form")]
pub mod form;
#[cfg(feature = "scroll")]
pub mod scroll;
#[cfg(feature = "tween")]
pub mod tween;

/// The small set of names most hosts need: the world, its commands and events,
/// the remote text interface, replies, handles, easings and the per-area commands.
/// Everything else lives in its area module.
pub mod prelude {
    #[cfg(feature = "remote")]
    pub use crate::Remote;
    pub use crate::base::{Easing, Handle, LaneCommand, Reply, TempoCommand};
    #[cfg(feature = "drag")]
    pub use crate::drag::{DragCommand, RecognizerCommand};
    #[cfg(feature = "form")]
    pub use crate::form::FormCommand;
    #[cfg(feature = "scroll")]
    pub use crate::scroll::{ScrollCommand, WatchCommand};
    #[cfg(feature = "tween")]
    pub use crate::tween::{ClipCommand, FollowCommand, GroupCommand};
    pub use crate::{Command, Event, World};
}

use base::*;
#[cfg(feature = "drag")]
use drag::*;
#[cfg(feature = "form")]
use form::*;
#[cfg(feature = "scroll")]
use scroll::*;
#[cfg(feature = "tween")]
use tween::*;

/// Every operation the host can trigger. Each one has a name `area.verb` ([`Command::name`])
/// and runs through [`World::dispatch`]. Commands with non-finite numbers are rejected there.
#[derive(Clone, Copy, Debug)]
pub enum Command<'a> {
    /// Advances the world to the host time in milliseconds (`requestAnimationFrame`).
    Frame(f64),
    /// Input, targets, sizes and snap for the root and nested scroll areas.
    #[cfg(feature = "scroll")]
    Scroll(ScrollCommand<'a>),
    /// Creates, writes and removes lanes, the output channels read by the host.
    Lane(LaneCommand<'a>),
    /// Time-driven clips and timelines.
    #[cfg(feature = "tween")]
    Clip(ClipCommand<'a>),
    /// Followers that chase a lane with a spring or damping.
    #[cfg(feature = "tween")]
    Follow(FollowCommand<'a>),
    /// Pauses, resumes, reverts or removes everything tagged with a group.
    #[cfg(feature = "tween")]
    Group(GroupCommand),
    /// Scroll-linked watches that scrub clips or write lanes.
    #[cfg(feature = "scroll")]
    Watch(WatchCommand<'a>),
    /// Draggable elements with throw, snap and edge scrolling.
    #[cfg(feature = "drag")]
    Drag(DragCommand<'a>),
    /// Gesture recognizers for tap, double tap, long press, swipe, pinch and turn.
    #[cfg(feature = "drag")]
    Recognizer(RecognizerCommand),
    /// Paths, morphs, strokes, flips and text forms.
    #[cfg(feature = "form")]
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
            #[cfg(feature = "scroll")]
            Command::Scroll(command) => command.name(),
            Command::Lane(command) => command.name(),
            #[cfg(feature = "tween")]
            Command::Clip(command) => command.name(),
            #[cfg(feature = "tween")]
            Command::Follow(command) => command.name(),
            #[cfg(feature = "tween")]
            Command::Group(command) => command.name(),
            #[cfg(feature = "scroll")]
            Command::Watch(command) => command.name(),
            #[cfg(feature = "drag")]
            Command::Drag(command) => command.name(),
            #[cfg(feature = "drag")]
            Command::Recognizer(command) => command.name(),
            #[cfg(feature = "form")]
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
            #[cfg(feature = "tween")]
            Command::Clip(command) => command.finite(),
            #[cfg(feature = "tween")]
            Command::Follow(command) => command.finite(),
            #[cfg(feature = "scroll")]
            Command::Watch(command) => command.finite(),
            #[cfg(feature = "drag")]
            Command::Drag(command) => command.finite(),
            #[cfg(feature = "drag")]
            Command::Recognizer(command) => command.finite(),
            #[cfg(feature = "form")]
            Command::Form(command) => command.finite(),
            Command::Tempo(command) => command.finite(),
            #[cfg(feature = "scroll")]
            Command::Scroll(command) => command.finite(),
            #[cfg(feature = "tween")]
            Command::Group(_) => true,
            Command::Trace(_) | Command::Pace(_) => true,
        }
    }
}

#[cfg(feature = "scroll")]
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

#[cfg(feature = "tween")]
impl<'a> From<FollowCommand<'a>> for Command<'a> {
    fn from(command: FollowCommand<'a>) -> Self {
        Command::Follow(command)
    }
}

#[cfg(feature = "scroll")]
impl<'a> From<WatchCommand<'a>> for Command<'a> {
    fn from(command: WatchCommand<'a>) -> Self {
        Command::Watch(command)
    }
}

#[cfg(feature = "drag")]
impl<'a> From<DragCommand<'a>> for Command<'a> {
    fn from(command: DragCommand<'a>) -> Self {
        Command::Drag(command)
    }
}

#[cfg(feature = "drag")]
impl From<RecognizerCommand> for Command<'_> {
    fn from(command: RecognizerCommand) -> Self {
        Command::Recognizer(command)
    }
}

#[cfg(feature = "form")]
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

#[cfg(feature = "tween")]
impl From<GroupCommand> for Command<'_> {
    fn from(command: GroupCommand) -> Self {
        Command::Group(command)
    }
}

#[cfg(feature = "tween")]
impl<'a> From<ClipCommand<'a>> for Command<'a> {
    fn from(command: ClipCommand<'a>) -> Self {
        Command::Clip(command)
    }
}

/// Everything the world reports back, read with [`World::drain`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Scroll movement, start, completion, interruption and snap.
    #[cfg(feature = "scroll")]
    Scroll(ScrollEvent),
    /// Clip began, looped, marker, paused, completed and cancelled.
    #[cfg(feature = "tween")]
    Clip(ClipEvent),
    /// Watch enter, leave, progress and done.
    #[cfg(feature = "scroll")]
    Watch(WatchEvent),
    /// Drag grabbed, moved, snapped, released and settled.
    #[cfg(feature = "drag")]
    Drag(DragEvent),
    /// Recognized tap, double tap, long press, swipe, pinch and turn.
    #[cfg(feature = "drag")]
    Recognizer(RecognizerEvent),
    /// Number of oldest events dropped because the host did not drain in time.
    Lost(u64),
}

impl Event {
    /// The scroll event, if this is one.
    #[cfg(feature = "scroll")]
    pub fn scroll(self) -> Option<ScrollEvent> {
        match self {
            Event::Scroll(event) => Some(event),
            #[cfg(feature = "tween")]
            Event::Clip(_) => None,
            #[cfg(feature = "scroll")]
            Event::Watch(_) => None,
            #[cfg(feature = "drag")]
            Event::Drag(_) => None,
            #[cfg(feature = "drag")]
            Event::Recognizer(_) => None,
            Event::Lost(_) => None,
        }
    }

    /// The clip event, if this is one.
    #[cfg(feature = "tween")]
    pub fn clip(self) -> Option<ClipEvent> {
        match self {
            Event::Clip(event) => Some(event),
            #[cfg(feature = "scroll")]
            Event::Scroll(_) => None,
            #[cfg(feature = "scroll")]
            Event::Watch(_) => None,
            #[cfg(feature = "drag")]
            Event::Drag(_) => None,
            #[cfg(feature = "drag")]
            Event::Recognizer(_) => None,
            Event::Lost(_) => None,
        }
    }

    /// The watch event, if this is one.
    #[cfg(feature = "scroll")]
    pub fn watch(self) -> Option<WatchEvent> {
        match self {
            Event::Watch(event) => Some(event),
            #[cfg(feature = "scroll")]
            Event::Scroll(_) => None,
            #[cfg(feature = "tween")]
            Event::Clip(_) => None,
            #[cfg(feature = "drag")]
            Event::Drag(_) => None,
            #[cfg(feature = "drag")]
            Event::Recognizer(_) => None,
            Event::Lost(_) => None,
        }
    }

    /// The drag event, if this is one.
    #[cfg(feature = "drag")]
    pub fn drag(self) -> Option<DragEvent> {
        match self {
            Event::Drag(event) => Some(event),
            #[cfg(feature = "scroll")]
            Event::Scroll(_) => None,
            #[cfg(feature = "tween")]
            Event::Clip(_) => None,
            #[cfg(feature = "scroll")]
            Event::Watch(_) => None,
            #[cfg(feature = "drag")]
            Event::Recognizer(_) => None,
            Event::Lost(_) => None,
        }
    }

    /// The gesture, if this is one.
    #[cfg(feature = "drag")]
    pub fn recognizer(self) -> Option<RecognizerEvent> {
        match self {
            Event::Recognizer(event) => Some(event),
            #[cfg(feature = "scroll")]
            Event::Scroll(_) => None,
            #[cfg(feature = "tween")]
            Event::Clip(_) => None,
            #[cfg(feature = "scroll")]
            Event::Watch(_) => None,
            #[cfg(feature = "drag")]
            Event::Drag(_) => None,
            Event::Lost(_) => None,
        }
    }

    /// The number of dropped events, if this reports a loss.
    pub fn lost(self) -> Option<u64> {
        match self {
            Event::Lost(count) => Some(count),
            #[cfg(feature = "scroll")]
            Event::Scroll(_) => None,
            #[cfg(feature = "tween")]
            Event::Clip(_) => None,
            #[cfg(feature = "scroll")]
            Event::Watch(_) => None,
            #[cfg(feature = "drag")]
            Event::Drag(_) => None,
            #[cfg(feature = "drag")]
            Event::Recognizer(_) => None,
        }
    }
}

/// The switchboard. Owns every area, routes each [`Command`] to it and collects the answers.
#[derive(Debug)]
pub struct World {
    #[cfg(feature = "scroll")]
    scroll: Scrollers,
    lanes: Lanes,
    #[cfg(feature = "tween")]
    clips: Clips,
    #[cfg(feature = "scroll")]
    watches: Watches,
    #[cfg(feature = "drag")]
    drags: Drags,
    #[cfg(feature = "drag")]
    recognizers: Recognizers,
    #[cfg(feature = "form")]
    forms: Forms,
    trace: Trace,
    clock: Ticks,
    pace: Option<Pace>,
    tempo: Tempo,
    spill: Spill,
}

impl World {
    /// Most nested scroll areas alive at once; when full, the least recently used area at rest makes room, and a new area is rejected only while all are moving.
    #[cfg(feature = "scroll")]
    pub const NESTED_LIMIT: usize = Scrollers::NESTED_LIMIT;

    /// Creates a world for a root scroll area with the given options, sizes and current scroll
    /// position. Fails with [`Invalid`] on non-finite numbers.
    #[cfg(feature = "scroll")]
    pub fn new(options: Options, dimensions: Dimensions, actual: f64) -> Result<Self, Invalid> {
        Ok(Self::bare(Scrollers::new(options, dimensions, actual)?))
    }

    /// Creates a world without a scroll area, for builds without the `scroll` feature.
    #[cfg(not(feature = "scroll"))]
    pub fn new() -> Self {
        Self::bare()
    }

    fn bare(#[cfg(feature = "scroll")] scroll: Scrollers) -> Self {
        Self {
            #[cfg(feature = "scroll")]
            scroll,
            lanes: Lanes::new(),
            #[cfg(feature = "tween")]
            clips: Clips::new(),
            #[cfg(feature = "scroll")]
            watches: Watches::new(),
            #[cfg(feature = "drag")]
            drags: Drags::new(),
            #[cfg(feature = "drag")]
            recognizers: Recognizers::new(),
            #[cfg(feature = "form")]
            forms: Forms::new(),
            trace: Trace::default(),
            clock: Ticks::ZERO,
            pace: None,
            tempo: Tempo::new(),
            spill: Spill::default(),
        }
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
            Command::Frame(time) => self.frame(time),
            #[cfg(feature = "scroll")]
            Command::Scroll(command) => self.scroll.dispatch(command),
            Command::Lane(command) => self.lanes.dispatch(command),
            #[cfg(feature = "tween")]
            Command::Clip(command) => self.clips.dispatch(command, &mut self.lanes),
            #[cfg(feature = "tween")]
            Command::Follow(command) => self.clips.follow(command, &mut self.lanes),
            #[cfg(feature = "tween")]
            Command::Group(command) => self.group(command),
            #[cfg(feature = "scroll")]
            Command::Watch(command) => self.watches.dispatch(command),
            #[cfg(feature = "drag")]
            Command::Drag(command) => self.drags.dispatch(command),
            #[cfg(feature = "drag")]
            Command::Recognizer(command) => self.recognizers.dispatch(command),
            #[cfg(feature = "form")]
            Command::Form(command) => self.forms.dispatch(command, &mut self.lanes),
            Command::Trace(capacity) => self.trace.set(capacity),
            Command::Pace(on) => {
                self.pace = on.then(Pace::new);
                Reply::NONE
            }
            Command::Tempo(command) => self.tempo.dispatch(command),
        }
    }

    fn frame(&mut self, time: f64) -> Reply {
        let time = self.pace.as_mut().map_or(time, |pace| pace.steady(time));
        if let Some(clock) = self.tempo.advance(time) {
            self.clock = clock;
        }
        self.lanes.begin_frame();
        #[cfg(feature = "drag")]
        {
            let push = self.drags.frame(time);
            self.drags.carry(self.scroll.push(push));
            self.recognizers.frame(time);
        }
        #[cfg(feature = "scroll")]
        let reply = self.scroll.frame(time);
        #[cfg(not(feature = "scroll"))]
        let reply = Reply::NONE;
        #[cfg(feature = "scroll")]
        {
            self.watches.frame(time, &self.scroll);
            for order in self.watches.orders() {
                match order {
                    #[cfg(feature = "tween")]
                    WatchOrder::Scrub(clip, progress) => {
                        self.clips.scrub(clip, progress, &mut self.lanes)
                    }
                    #[cfg(feature = "tween")]
                    WatchOrder::Cue(clip, cue) => self.clips.cue(clip, cue, &mut self.lanes),
                    #[cfg(not(feature = "tween"))]
                    WatchOrder::Scrub(..) | WatchOrder::Cue(..) => {}
                    WatchOrder::Put(lane, channel, value) => {
                        self.lanes.put(lane, usize::from(channel), value)
                    }
                }
            }
        }
        #[cfg(feature = "tween")]
        self.clips.frame(self.clock, &mut self.lanes);
        #[cfg(feature = "form")]
        self.forms.frame(&mut self.lanes);
        self.lanes.end_frame();
        reply
    }

    #[cfg(feature = "tween")]
    #[cfg(feature = "tween")]
    fn group(&mut self, command: GroupCommand) -> Reply {
        let reply = self.clips.group(command, &mut self.lanes);
        #[cfg(feature = "scroll")]
        if reply.is_none() {
            match command {
                GroupCommand::Pause(group) => {
                    #[cfg(feature = "scroll")]
                    self.watches.pause(group, true);
                    #[cfg(feature = "drag")]
                    {
                        self.drags.pause(group, true);
                        self.recognizers.pause(group, true);
                    }
                }
                GroupCommand::Resume(group) => {
                    #[cfg(feature = "scroll")]
                    self.watches.pause(group, false);
                    #[cfg(feature = "drag")]
                    {
                        self.drags.pause(group, false);
                        self.recognizers.pause(group, false);
                    }
                }
                GroupCommand::Revert(group) => {
                    #[cfg(feature = "scroll")]
                    self.watches.discard(group);
                    #[cfg(feature = "drag")]
                    {
                        self.drags.discard(group, true);
                        self.recognizers.discard(group);
                    }
                }
                GroupCommand::Remove(group) => {
                    #[cfg(feature = "scroll")]
                    self.watches.discard(group);
                    #[cfg(feature = "drag")]
                    {
                        self.drags.discard(group, false);
                        self.recognizers.discard(group);
                    }
                }
            }
        }
        reply
    }

    /// Takes every event reported since the last drain. Undrained events are bounded; the loss is
    /// reported once as [`Event::Lost`].
    pub fn drain(&mut self) -> impl Iterator<Item = Event> + '_ {
        let events = std::iter::empty();
        #[cfg(feature = "drag")]
        let events = events
            .chain(self.drags.drain().map(Event::Drag))
            .chain(self.recognizers.drain().map(Event::Recognizer));
        #[cfg(feature = "scroll")]
        let events = events
            .chain(self.scroll.drain().map(Event::Scroll))
            .chain(self.watches.drain().map(Event::Watch));
        #[cfg(feature = "tween")]
        let events = events.chain(self.clips.drain().map(Event::Clip));
        events.chain(self.spill.take().map(Event::Lost))
    }

    fn contain(&mut self) {
        #[cfg(feature = "drag")]
        {
            self.drags.spill(&mut self.spill);
            self.recognizers.spill(&mut self.spill);
        }
        #[cfg(feature = "scroll")]
        {
            self.scroll.spill(&mut self.spill);
            self.watches.spill(&mut self.spill);
        }
        #[cfg(feature = "tween")]
        self.clips.spill(&mut self.spill);
    }

    /// The root scroll engine.
    #[cfg(feature = "scroll")]
    pub fn root(&self) -> &Engine {
        self.scroll.root()
    }

    /// A nested scroll engine by id.
    #[cfg(feature = "scroll")]
    pub fn nested(&self, id: u64) -> Option<&Engine> {
        self.scroll.nested(id)
    }

    /// Ids of all nested scroll areas.
    #[cfg(feature = "scroll")]
    pub fn nested_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.scroll.nested_ids()
    }

    /// The snap setup of the root, if any.
    #[cfg(feature = "scroll")]
    pub fn snap(&self) -> Option<&Snap> {
        self.scroll.snap()
    }

    /// The anchor the last click scrolled to, empty if none.
    #[cfg(feature = "scroll")]
    pub fn anchor(&self) -> &str {
        self.scroll.anchor()
    }

    /// Width and height of the window, the root size until the host names one.
    #[cfg(feature = "scroll")]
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
    #[cfg(feature = "tween")]
    pub fn clip(&self, handle: Handle) -> Option<&Clip> {
        self.clips.get(handle)
    }

    /// A watch by handle.
    #[cfg(feature = "scroll")]
    pub fn watch(&self, handle: Handle) -> Option<&Watch> {
        self.watches.get(handle)
    }

    /// A drag by handle.
    #[cfg(feature = "drag")]
    pub fn drag(&self, handle: Handle) -> Option<&Drag> {
        self.drags.get(handle)
    }

    /// A gesture recognizer by handle.
    #[cfg(feature = "drag")]
    pub fn recognizer(&self, handle: Handle) -> Option<&Recognizer> {
        self.recognizers.get(handle)
    }

    /// A follower by handle.
    #[cfg(feature = "tween")]
    pub fn follower(&self, handle: Handle) -> Option<&Follower> {
        self.clips.follower(handle)
    }

    /// Slots currently reserved by clips, watches, drags, recognizers and forms.
    pub fn capacity(&self) -> usize {
        #[cfg_attr(
            not(any(feature = "scroll", feature = "tween", feature = "form")),
            allow(unused_mut)
        )]
        let mut slots = 0;
        #[cfg(feature = "tween")]
        {
            slots += self.clips.capacity();
        }
        #[cfg(feature = "scroll")]
        {
            slots += self.watches.capacity();
        }
        #[cfg(feature = "drag")]
        {
            slots += self.drags.capacity() + self.recognizers.capacity();
        }
        #[cfg(feature = "form")]
        {
            slots += self.forms.capacity();
        }
        slots
    }

    /// A parsed path by handle.
    #[cfg(feature = "form")]
    pub fn path(&self, handle: Handle) -> Option<&Path> {
        self.forms.path(handle)
    }

    /// A form by handle.
    #[cfg(feature = "form")]
    pub fn form(&self, handle: Handle) -> Option<&Form> {
        self.forms.get(handle)
    }

    /// The current points of a form as `x, y` pairs, empty if unknown.
    #[cfg(feature = "form")]
    pub fn points(&self, handle: Handle) -> &[f64] {
        self.forms.get(handle).map_or(&[], Form::points)
    }

    /// The current text of a form, empty if unknown.
    #[cfg(feature = "form")]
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
        #[cfg_attr(
            not(any(feature = "scroll", feature = "tween", feature = "form")),
            allow(unused_mut)
        )]
        let mut busy = false;
        #[cfg(feature = "drag")]
        {
            busy = busy || self.drags.needs_frame() || self.recognizers.needs_frame();
        }
        #[cfg(feature = "scroll")]
        {
            busy = busy || self.scroll.needs_frame() || self.watches.needs_frame(&self.scroll);
        }
        #[cfg(feature = "tween")]
        {
            busy = busy || (self.clips.running() && self.tempo.flowing());
        }
        #[cfg(feature = "form")]
        {
            busy = busy || self.forms.stale(&self.lanes);
        }
        busy
    }
}

/// The kind of value a [`FieldSpec`] holds.
#[cfg(feature = "remote")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldShape {
    /// A finite number.
    Number,
    /// A whole number from 0, as a JSON number or a decimal string.
    Whole,
    /// `true` or `false`.
    Flag,
    /// A string.
    Text,
    /// A handle, as a decimal string or a whole JSON number.
    Handle,
    /// An array.
    List,
    /// An object.
    Object,
    /// Several JSON types are accepted; the command checks the rest.
    Any,
}

#[cfg(feature = "remote")]
impl FieldShape {
    /// The type name used by [`Remote::describe`].
    pub const fn name(self) -> &'static str {
        match self {
            FieldShape::Number => "number",
            FieldShape::Whole => "integer",
            FieldShape::Flag => "flag",
            FieldShape::Text => "text",
            FieldShape::Handle => "handle",
            FieldShape::List => "list",
            FieldShape::Object => "object",
            FieldShape::Any => "any",
        }
    }

    /// A valid value of this shape as JSON text.
    pub const fn sample(self) -> &'static str {
        match self {
            FieldShape::Number | FieldShape::Whole | FieldShape::Any => "1",
            FieldShape::Flag => "true",
            FieldShape::Text => "\"a\"",
            FieldShape::Handle => "\"1\"",
            FieldShape::List => "[]",
            FieldShape::Object => "{}",
        }
    }

    /// Whether `value` has this shape.
    pub fn fits(self, value: &Json) -> bool {
        match self {
            FieldShape::Number => matches!(value, Json::Number(_)),
            FieldShape::Whole | FieldShape::Handle => Remote::raw(value).is_some(),
            FieldShape::Flag => matches!(value, Json::Bool(_)),
            FieldShape::Text => matches!(value, Json::Text(_)),
            FieldShape::List => matches!(value, Json::List(_)),
            FieldShape::Object => matches!(value, Json::Object(_)),
            FieldShape::Any => true,
        }
    }
}

/// One field of a text command: its key, shape and, when it may be left out, its default.
#[cfg(feature = "remote")]
#[derive(Clone, Copy, Debug)]
pub struct FieldSpec {
    /// The key in the command object.
    pub name: &'static str,
    /// The kind of value.
    pub shape: FieldShape,
    /// Whether the field must be present and not `null`.
    pub required: bool,
    /// The value used when an optional field is left out, as JSON text. Empty when required.
    pub default: &'static str,
    /// A valid value as JSON text.
    pub sample: &'static str,
}

#[cfg(feature = "remote")]
impl FieldSpec {
    /// A required field.
    pub const fn need(name: &'static str, shape: FieldShape) -> Self {
        Self {
            name,
            shape,
            required: true,
            default: "",
            sample: shape.sample(),
        }
    }

    /// An optional field with its default as JSON text; the default is also its sample.
    pub const fn pick(name: &'static str, shape: FieldShape, default: &'static str) -> Self {
        Self {
            name,
            shape,
            required: false,
            default,
            sample: default,
        }
    }

    /// An optional field that is `null` when left out.
    pub const fn none(name: &'static str, shape: FieldShape) -> Self {
        Self {
            name,
            shape,
            required: false,
            default: "null",
            sample: shape.sample(),
        }
    }

    /// The same field with another valid sample value as JSON text.
    pub const fn like(self, sample: &'static str) -> Self {
        Self { sample, ..self }
    }

    /// Reads this field from a command object: `Err` carries the key when it is missing or
    /// has the wrong shape.
    pub fn check(&self, json: &Json) -> Result<(), &'static str> {
        match json.get(self.name) {
            None | Some(Json::Null) if self.required => Err(self.name),
            None | Some(Json::Null) => Ok(()),
            Some(value) if self.shape.fits(value) => Ok(()),
            Some(_) => Err(self.name),
        }
    }

    /// This field as JSON: `name`, `type`, `required`, `default` when optional, and `example`.
    pub fn described(&self) -> Json {
        let literal = |text: &str| Json::parse(text).unwrap_or(Json::Null);
        let mut fields = vec![
            ("name".into(), Json::Text(self.name.into())),
            ("type".into(), Json::Text(self.shape.name().into())),
            ("required".into(), Json::Bool(self.required)),
        ];
        if !self.required {
            fields.push(("default".into(), literal(self.default)));
        }
        fields.push(("example".into(), literal(self.sample)));
        Json::Object(fields)
    }
}

/// A text command and the fields it reads, in several parts so commands can share parts.
#[cfg(feature = "remote")]
#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    /// The `area.verb` name.
    pub name: &'static str,
    /// The parts of its fields, in reading order.
    pub parts: &'static [&'static [FieldSpec]],
}

#[cfg(feature = "remote")]
impl CommandSpec {
    /// Every field of the command in reading order.
    pub fn fields(&self) -> impl Iterator<Item = &'static FieldSpec> + use<> {
        self.parts.iter().flat_map(|part| part.iter())
    }

    /// Reads all fields of a command object, see [`FieldSpec::check`].
    pub fn check(&self, json: &Json) -> Result<(), &'static str> {
        self.fields().try_for_each(|field| field.check(json))
    }

    /// This command as JSON: `command` and `fields`.
    pub fn described(&self) -> Json {
        Json::Object(vec![
            ("command".into(), Json::Text(self.name.into())),
            (
                "fields".into(),
                Json::List(self.fields().map(FieldSpec::described).collect()),
            ),
        ])
    }
}

/// Text commands: one JSON object per line in, one JSON object per line out.
///
/// A line names its command in `"command"` with the same `area.verb` as [`Command::name`],
/// for example `{"command":"scroll.to","value":1000}`. Handles travel as decimal strings.
#[cfg(feature = "remote")]
#[derive(Clone, Copy, Debug, Default)]
pub struct Remote;

#[cfg(feature = "remote")]
impl Remote {
    /// The number of entries in [`Remote::NAMES`] for the enabled features.
    pub const COUNT: usize = 13
        + if cfg!(feature = "scroll") { 33 } else { 0 }
        + if cfg!(feature = "tween") { 28 } else { 0 }
        + if cfg!(feature = "drag") { 18 } else { 0 }
        + if cfg!(feature = "form") { 9 } else { 0 };
    /// Every `"command"` a line can carry.
    pub const NAMES: [&'static str; Self::COUNT] = [
        #[cfg(feature = "scroll")]
        "anchor.go",
        #[cfg(feature = "tween")]
        "clip.add",
        #[cfg(feature = "tween")]
        "clip.cancel",
        #[cfg(feature = "tween")]
        "clip.complete",
        #[cfg(feature = "tween")]
        "clip.create",
        #[cfg(feature = "tween")]
        "clip.label",
        #[cfg(feature = "tween")]
        "clip.marker",
        #[cfg(feature = "tween")]
        "clip.open",
        #[cfg(feature = "tween")]
        "clip.pause",
        #[cfg(feature = "tween")]
        "clip.play",
        #[cfg(feature = "tween")]
        "clip.rate",
        #[cfg(feature = "tween")]
        "clip.refresh",
        #[cfg(feature = "tween")]
        "clip.remove",
        #[cfg(feature = "tween")]
        "clip.restart",
        #[cfg(feature = "tween")]
        "clip.resume",
        #[cfg(feature = "tween")]
        "clip.reverse",
        #[cfg(feature = "tween")]
        "clip.revert",
        #[cfg(feature = "tween")]
        "clip.seal",
        #[cfg(feature = "tween")]
        "clip.seek",
        #[cfg(feature = "tween")]
        "clip.stretch",
        #[cfg(feature = "drag")]
        "drag.add",
        #[cfg(feature = "drag")]
        "drag.bounds",
        #[cfg(feature = "drag")]
        "drag.cancel",
        #[cfg(feature = "drag")]
        "drag.down",
        #[cfg(feature = "drag")]
        "drag.enable",
        #[cfg(feature = "drag")]
        "drag.in_view",
        #[cfg(feature = "drag")]
        "drag.move",
        #[cfg(feature = "drag")]
        "drag.remove",
        #[cfg(feature = "drag")]
        "drag.reset",
        #[cfg(feature = "drag")]
        "drag.set",
        #[cfg(feature = "drag")]
        "drag.stop",
        #[cfg(feature = "drag")]
        "drag.up",
        #[cfg(feature = "tween")]
        "follow.motion",
        #[cfg(feature = "tween")]
        "follow.remove",
        #[cfg(feature = "tween")]
        "follow.set",
        #[cfg(feature = "form")]
        "form.flip",
        #[cfg(feature = "form")]
        "form.lines",
        #[cfg(feature = "form")]
        "form.morph",
        #[cfg(feature = "form")]
        "form.remove",
        #[cfg(feature = "form")]
        "form.scramble",
        #[cfg(feature = "form")]
        "form.stroke",
        #[cfg(feature = "form")]
        "form.trail",
        #[cfg(feature = "drag")]
        "gesture.add",
        #[cfg(feature = "drag")]
        "gesture.cancel",
        #[cfg(feature = "drag")]
        "gesture.down",
        #[cfg(feature = "drag")]
        "gesture.move",
        #[cfg(feature = "drag")]
        "gesture.remove",
        #[cfg(feature = "drag")]
        "gesture.up",
        #[cfg(feature = "tween")]
        "group.pause",
        #[cfg(feature = "tween")]
        "group.remove",
        #[cfg(feature = "tween")]
        "group.resume",
        #[cfg(feature = "tween")]
        "group.revert",
        "lane.add",
        "lane.precision",
        "lane.remove",
        "lane.remove_many",
        "lane.set",
        #[cfg(feature = "scroll")]
        "link.click",
        #[cfg(feature = "scroll")]
        "motion.reduce",
        #[cfg(feature = "scroll")]
        "nested.detach",
        #[cfg(feature = "scroll")]
        "overflow.set",
        #[cfg(feature = "form")]
        "path.add",
        #[cfg(feature = "form")]
        "path.remove",
        #[cfg(feature = "scroll")]
        "pointer.down",
        #[cfg(feature = "scroll")]
        "scroll.input",
        #[cfg(feature = "scroll")]
        "scroll.lock",
        #[cfg(feature = "scroll")]
        "scroll.measure",
        #[cfg(feature = "scroll")]
        "scroll.native",
        #[cfg(feature = "scroll")]
        "scroll.reset",
        #[cfg(feature = "scroll")]
        "scroll.resize",
        #[cfg(feature = "scroll")]
        "scroll.shown",
        #[cfg(feature = "scroll")]
        "scroll.start",
        #[cfg(feature = "scroll")]
        "scroll.stop",
        #[cfg(feature = "scroll")]
        "scroll.to",
        #[cfg(feature = "scroll")]
        "scroll.unlock",
        #[cfg(feature = "scroll")]
        "scroll.viewport",
        #[cfg(feature = "scroll")]
        "selection.set",
        #[cfg(feature = "scroll")]
        "snap.add",
        #[cfg(feature = "scroll")]
        "snap.element",
        #[cfg(feature = "scroll")]
        "snap.go",
        #[cfg(feature = "scroll")]
        "snap.init",
        #[cfg(feature = "scroll")]
        "snap.next",
        #[cfg(feature = "scroll")]
        "snap.previous",
        #[cfg(feature = "scroll")]
        "snap.remove",
        #[cfg(feature = "scroll")]
        "snap.start",
        #[cfg(feature = "scroll")]
        "snap.stop",
        #[cfg(feature = "scroll")]
        "snap.update",
        #[cfg(feature = "tween")]
        "state.define",
        #[cfg(feature = "tween")]
        "state.go",
        "trace.set",
        #[cfg(feature = "scroll")]
        "watch.add",
        #[cfg(feature = "scroll")]
        "watch.link",
        #[cfg(feature = "scroll")]
        "watch.remove",
        #[cfg(feature = "scroll")]
        "watch.update",
        "world.fps",
        "world.frame",
        "world.hidden",
        "world.pace",
        "world.pause",
        "world.resume",
        "world.speed",
    ];
    #[cfg(feature = "scroll")]
    const SCOPE: [FieldSpec; 1] = [FieldSpec::none("nested", FieldShape::Whole)];
    #[cfg(any(feature = "scroll", feature = "tween"))]
    const MOTION: [FieldSpec; 3] = [
        FieldSpec::none("lerp", FieldShape::Number),
        FieldSpec::none("duration", FieldShape::Number),
        FieldSpec::none("easing", FieldShape::Text).like("\"linear\""),
    ];
    #[cfg(feature = "tween")]
    const PLAYBACK: [FieldSpec; 11] = [
        FieldSpec::pick("loop", FieldShape::Any, "false").like("2"),
        FieldSpec::pick("gap", FieldShape::Number, "0"),
        FieldSpec::pick("alternate", FieldShape::Flag, "false"),
        FieldSpec::pick("reversed", FieldShape::Flag, "false"),
        FieldSpec::pick("speed", FieldShape::Number, "1"),
        FieldSpec::none("easing", FieldShape::Text).like("\"linear\""),
        FieldSpec::pick("autoplay", FieldShape::Flag, "true"),
        FieldSpec::pick("duration", FieldShape::Number, "0"),
        FieldSpec::pick("group", FieldShape::Whole, "0"),
        FieldSpec::pick("muted", FieldShape::Flag, "false"),
        FieldSpec::none("frame_rate", FieldShape::Number).like("30"),
    ];
    #[cfg(feature = "tween")]
    const POSITION: [FieldSpec; 6] = [
        FieldSpec::none("at", FieldShape::Number),
        FieldSpec::none("plus", FieldShape::Number),
        FieldSpec::none("minus", FieldShape::Number),
        FieldSpec::none("times", FieldShape::Number),
        FieldSpec::pick("place", FieldShape::Text, "\"end\"").like("\"after_previous\""),
        FieldSpec::none("at_label", FieldShape::Whole),
    ];
    #[cfg(feature = "drag")]
    const CONTACT: [FieldSpec; 5] = [
        FieldSpec::pick("pointer", FieldShape::Whole, "0"),
        FieldSpec::need("time", FieldShape::Number),
        FieldSpec::need("x", FieldShape::Number),
        FieldSpec::need("y", FieldShape::Number),
        FieldSpec::pick("pointer_kind", FieldShape::Text, "\"mouse\"").like("\"touch\""),
    ];
    #[cfg(feature = "scroll")]
    const SIZES: [FieldSpec; 4] = [
        FieldSpec::need("width", FieldShape::Number),
        FieldSpec::need("height", FieldShape::Number),
        FieldSpec::need("scroll_width", FieldShape::Number),
        FieldSpec::need("scroll_height", FieldShape::Number),
    ];
    #[cfg(feature = "scroll")]
    const LAYERS: [FieldSpec; 1] = [FieldSpec::none("layers", FieldShape::List)];
    #[cfg(feature = "scroll")]
    const RECT: [FieldSpec; 4] = [
        FieldSpec::need("top", FieldShape::Number),
        FieldSpec::need("height", FieldShape::Number),
        FieldSpec::pick("left", FieldShape::Number, "0"),
        FieldSpec::pick("width", FieldShape::Number, "0"),
    ];
    /// Every command with the fields it reads, in the order of [`Remote::NAMES`].
    pub const FIELDS: [CommandSpec; Self::COUNT] = [
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "anchor.go",
            parts: &[&[FieldSpec::need("value", FieldShape::Any)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.add",
            parts: &[
                &[
                    FieldSpec::need("clip", FieldShape::Handle),
                    FieldSpec::none("open", FieldShape::Handle),
                    FieldSpec::none("sync", FieldShape::Handle),
                    FieldSpec::none("tracks", FieldShape::List),
                ],
                &Self::POSITION,
                &Self::PLAYBACK,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.cancel",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.complete",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.create",
            parts: &[
                &[FieldSpec::need("tracks", FieldShape::List)],
                &Self::PLAYBACK,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.label",
            parts: &[
                &[
                    FieldSpec::need("clip", FieldShape::Handle),
                    FieldSpec::need("label", FieldShape::Whole),
                ],
                &Self::POSITION,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.marker",
            parts: &[
                &[
                    FieldSpec::need("clip", FieldShape::Handle),
                    FieldSpec::need("marker", FieldShape::Whole),
                ],
                &Self::POSITION,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.open",
            parts: &[&Self::PLAYBACK],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.pause",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.play",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.rate",
            parts: &[&[
                FieldSpec::need("clip", FieldShape::Handle),
                FieldSpec::need("value", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.refresh",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.remove",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.restart",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.resume",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.reverse",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.revert",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.seal",
            parts: &[&[FieldSpec::need("clip", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.seek",
            parts: &[&[
                FieldSpec::need("clip", FieldShape::Handle),
                FieldSpec::need("time", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "clip.stretch",
            parts: &[&[
                FieldSpec::need("clip", FieldShape::Handle),
                FieldSpec::need("duration", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.add",
            parts: &[&[
                FieldSpec::pick("start", FieldShape::List, "[0,0]").like("[0,0]"),
                FieldSpec::pick("axis", FieldShape::Text, "\"both\"").like("\"horizontal\""),
                FieldSpec::none("bounds", FieldShape::Object)
                    .like("{\"min\":[0,0],\"max\":[100,100]}"),
                FieldSpec::none("rubber", FieldShape::Object)
                    .like("{\"factor\":0.5,\"limit\":100}"),
                FieldSpec::none("snap_x", FieldShape::Any).like("[10]"),
                FieldSpec::none("snap_y", FieldShape::Any).like("[10]"),
                FieldSpec::pick("fastest", FieldShape::Number, "20"),
                FieldSpec::pick("slowest", FieldShape::Number, "0"),
                FieldSpec::pick("multiplier", FieldShape::Number, "1"),
                FieldSpec::none("decay", FieldShape::Object).like("{\"exponential\":0.3}"),
                FieldSpec::none("spring", FieldShape::Object)
                    .like("{\"stiffness\":100,\"damping\":10}"),
                FieldSpec::none("edge", FieldShape::Object)
                    .like("{\"min\":[0,0],\"max\":[100,100],\"zone\":10,\"speed\":1}"),
                FieldSpec::pick("group", FieldShape::Whole, "0"),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.bounds",
            parts: &[&[
                FieldSpec::need("drag", FieldShape::Handle),
                FieldSpec::none("bounds", FieldShape::Object)
                    .like("{\"min\":[0,0],\"max\":[100,100]}"),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.cancel",
            parts: &[&[FieldSpec::need("drag", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.down",
            parts: &[
                &[FieldSpec::need("drag", FieldShape::Handle)],
                &Self::CONTACT,
            ],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.enable",
            parts: &[&[
                FieldSpec::need("drag", FieldShape::Handle),
                FieldSpec::need("value", FieldShape::Flag),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.in_view",
            parts: &[&[
                FieldSpec::need("drag", FieldShape::Handle),
                FieldSpec::need("bounds", FieldShape::Object)
                    .like("{\"min\":[0,0],\"max\":[100,100]}"),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.move",
            parts: &[
                &[FieldSpec::need("drag", FieldShape::Handle)],
                &Self::CONTACT,
                &Self::LAYERS,
            ],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.remove",
            parts: &[&[FieldSpec::need("drag", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.reset",
            parts: &[&[FieldSpec::need("drag", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.set",
            parts: &[&[
                FieldSpec::need("drag", FieldShape::Handle),
                FieldSpec::none("x", FieldShape::Number),
                FieldSpec::none("y", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.stop",
            parts: &[&[FieldSpec::need("drag", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "drag.up",
            parts: &[
                &[FieldSpec::need("drag", FieldShape::Handle)],
                &Self::CONTACT,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "follow.motion",
            parts: &[
                &[
                    FieldSpec::need("lane", FieldShape::Handle),
                    FieldSpec::pick("channel", FieldShape::Whole, "0"),
                    FieldSpec::pick("group", FieldShape::Whole, "0"),
                ],
                &Self::MOTION,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "follow.remove",
            parts: &[&[FieldSpec::need("follower", FieldShape::Handle)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "follow.set",
            parts: &[&[
                FieldSpec::need("follower", FieldShape::Handle),
                FieldSpec::need("value", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.flip",
            parts: &[&[
                FieldSpec::need("before", FieldShape::List),
                FieldSpec::need("after", FieldShape::List),
                FieldSpec::need("progress", FieldShape::Any),
                FieldSpec::none("previous", FieldShape::Handle),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.lines",
            parts: &[&[FieldSpec::need("blocks", FieldShape::List)]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.morph",
            parts: &[&[
                FieldSpec::need("from", FieldShape::Handle),
                FieldSpec::need("to", FieldShape::Handle),
                FieldSpec::need("progress", FieldShape::Any),
                FieldSpec::pick("points", FieldShape::Whole, "64"),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.remove",
            parts: &[&[FieldSpec::need("form", FieldShape::Handle)]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.scramble",
            parts: &[&[
                FieldSpec::need("start", FieldShape::Text),
                FieldSpec::need("end", FieldShape::Text),
                FieldSpec::need("progress", FieldShape::Any),
                FieldSpec::pick("seed", FieldShape::Whole, "0"),
                FieldSpec::pick("settle", FieldShape::Number, "0.3"),
                FieldSpec::pick("churn", FieldShape::Whole, "30"),
                FieldSpec::pick("reveal", FieldShape::Text, "\"left\"").like("\"right\""),
                FieldSpec::none("pool", FieldShape::Text),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.stroke",
            parts: &[&[
                FieldSpec::need("length", FieldShape::Number),
                FieldSpec::need("to", FieldShape::Any),
                FieldSpec::need("out", FieldShape::Handle),
                FieldSpec::none("from", FieldShape::Any),
                FieldSpec::none("scale", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "form.trail",
            parts: &[&[
                FieldSpec::need("path", FieldShape::Handle),
                FieldSpec::need("progress", FieldShape::Any),
                FieldSpec::need("out", FieldShape::Handle),
                FieldSpec::pick("offset", FieldShape::Number, "0"),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.add",
            parts: &[&[
                FieldSpec::pick("press_ms", FieldShape::Number, "500"),
                FieldSpec::pick("double_ms", FieldShape::Number, "300"),
                FieldSpec::pick("swipe_distance", FieldShape::Number, "40"),
                FieldSpec::pick("swipe_speed", FieldShape::Number, "0.3"),
                FieldSpec::pick("group", FieldShape::Whole, "0"),
            ]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.cancel",
            parts: &[&[FieldSpec::need("gesture", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.down",
            parts: &[
                &[FieldSpec::need("gesture", FieldShape::Handle)],
                &Self::CONTACT,
            ],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.move",
            parts: &[
                &[FieldSpec::need("gesture", FieldShape::Handle)],
                &Self::CONTACT,
            ],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.remove",
            parts: &[&[FieldSpec::need("gesture", FieldShape::Handle)]],
        },
        #[cfg(feature = "drag")]
        CommandSpec {
            name: "gesture.up",
            parts: &[
                &[FieldSpec::need("gesture", FieldShape::Handle)],
                &Self::CONTACT,
            ],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "group.pause",
            parts: &[&[FieldSpec::need("group", FieldShape::Whole)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "group.remove",
            parts: &[&[FieldSpec::need("group", FieldShape::Whole)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "group.resume",
            parts: &[&[FieldSpec::need("group", FieldShape::Whole)]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "group.revert",
            parts: &[&[FieldSpec::need("group", FieldShape::Whole)]],
        },
        CommandSpec {
            name: "lane.add",
            parts: &[&[
                FieldSpec::pick("target", FieldShape::Whole, "0"),
                FieldSpec::pick("property", FieldShape::Whole, "0"),
                FieldSpec::pick("kind", FieldShape::Text, "\"scalar\""),
                FieldSpec::none("width", FieldShape::Whole),
                FieldSpec::pick("start", FieldShape::Any, "0"),
            ]],
        },
        CommandSpec {
            name: "lane.precision",
            parts: &[&[FieldSpec::none("decimals", FieldShape::Whole)]],
        },
        CommandSpec {
            name: "lane.remove",
            parts: &[&[FieldSpec::need("lane", FieldShape::Handle)]],
        },
        CommandSpec {
            name: "lane.remove_many",
            parts: &[&[FieldSpec::need("lanes", FieldShape::List)]],
        },
        CommandSpec {
            name: "lane.set",
            parts: &[&[
                FieldSpec::need("lane", FieldShape::Handle),
                FieldSpec::need("value", FieldShape::Any),
            ]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "link.click",
            parts: &[&[
                FieldSpec::need("current", FieldShape::Text).like("\"https://a.test/\""),
                FieldSpec::none("links", FieldShape::List),
            ]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "motion.reduce",
            parts: &[&[FieldSpec::need("value", FieldShape::Flag)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "nested.detach",
            parts: &[&[FieldSpec::need("nested", FieldShape::Whole)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "overflow.set",
            parts: &[&[FieldSpec::need("value", FieldShape::Flag)]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "path.add",
            parts: &[&[
                FieldSpec::need("d", FieldShape::Text).like("\"M0 0 L1 1\""),
                FieldSpec::pick("tolerance", FieldShape::Number, "0.01"),
            ]],
        },
        #[cfg(feature = "form")]
        CommandSpec {
            name: "path.remove",
            parts: &[&[FieldSpec::need("path", FieldShape::Handle)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "pointer.down",
            parts: &[
                &[FieldSpec::pick("button", FieldShape::Whole, "0")],
                &Self::LAYERS,
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.input",
            parts: &[
                &[
                    FieldSpec::need("kind", FieldShape::Text).like("\"wheel\""),
                    FieldSpec::pick("dx", FieldShape::Number, "0"),
                    FieldSpec::pick("dy", FieldShape::Number, "0"),
                    FieldSpec::pick("mode", FieldShape::Text, "\"pixel\""),
                    FieldSpec::pick("ctrl", FieldShape::Flag, "false"),
                    FieldSpec::none("x", FieldShape::Number),
                    FieldSpec::none("y", FieldShape::Number),
                    FieldSpec::pick("cancelable", FieldShape::Flag, "true"),
                ],
                &Self::LAYERS,
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.lock",
            parts: &[&Self::SCOPE],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.measure",
            parts: &[&Self::SCOPE, &Self::SIZES],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.native",
            parts: &[
                &Self::SCOPE,
                &[FieldSpec::need("value", FieldShape::Number)],
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.reset",
            parts: &[&Self::SCOPE],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.resize",
            parts: &[&Self::SCOPE, &Self::SIZES],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.shown",
            parts: &[
                &Self::SCOPE,
                &[FieldSpec::need("value", FieldShape::Number)],
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.start",
            parts: &[&Self::SCOPE],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.stop",
            parts: &[&Self::SCOPE],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.to",
            parts: &[
                &[
                    FieldSpec::pick("offset", FieldShape::Number, "0"),
                    FieldSpec::pick("immediate", FieldShape::Flag, "false"),
                    FieldSpec::pick("lock", FieldShape::Flag, "false"),
                    FieldSpec::pick("force", FieldShape::Flag, "false"),
                ],
                &Self::SCOPE,
                &[FieldSpec::need("value", FieldShape::Any)],
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.unlock",
            parts: &[&Self::SCOPE],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "scroll.viewport",
            parts: &[&[
                FieldSpec::need("width", FieldShape::Number),
                FieldSpec::need("height", FieldShape::Number),
            ]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "selection.set",
            parts: &[&[FieldSpec::none("selection", FieldShape::Object)
                .like("{\"start_x\":0,\"start_y\":0,\"end_x\":1,\"end_y\":1}")]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.add",
            parts: &[&[FieldSpec::need("value", FieldShape::Number)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.element",
            parts: &[&Self::RECT, &[FieldSpec::none("align", FieldShape::List)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.go",
            parts: &[&[FieldSpec::need("index", FieldShape::Number)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.init",
            parts: &[
                &[
                    FieldSpec::pick("kind", FieldShape::Text, "\"proximity\"")
                        .like("\"mandatory\""),
                    FieldSpec::pick("threshold", FieldShape::Any, "{\"percent\":50}")
                        .like("\"viewport\""),
                    FieldSpec::pick("debounce", FieldShape::Number, "500"),
                    FieldSpec::pick("landing", FieldShape::Flag, "false"),
                ],
                &Self::MOTION,
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.next",
            parts: &[],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.previous",
            parts: &[],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.remove",
            parts: &[&[FieldSpec::need("id", FieldShape::Whole)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.start",
            parts: &[],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.stop",
            parts: &[],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "snap.update",
            parts: &[&[FieldSpec::need("id", FieldShape::Whole)], &Self::RECT],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "state.define",
            parts: &[&[
                FieldSpec::need("state", FieldShape::Whole),
                FieldSpec::need("values", FieldShape::List),
            ]],
        },
        #[cfg(feature = "tween")]
        CommandSpec {
            name: "state.go",
            parts: &[&[FieldSpec::need("state", FieldShape::Whole)]],
        },
        CommandSpec {
            name: "trace.set",
            parts: &[&[FieldSpec::pick("capacity", FieldShape::Whole, "0")]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "watch.add",
            parts: &[
                &[
                    FieldSpec::need("start", FieldShape::Number),
                    FieldSpec::need("size", FieldShape::Number),
                ],
                &Self::SCOPE,
                &[
                    FieldSpec::pick(
                        "enter",
                        FieldShape::Object,
                        "{\"container\":\"end\",\"target\":\"start\"}",
                    )
                    .like("{\"container\":\"start\",\"target\":\"end\"}"),
                    FieldSpec::pick(
                        "leave",
                        FieldShape::Object,
                        "{\"container\":\"start\",\"target\":\"end\"}",
                    )
                    .like("{\"container\":\"end\",\"target\":\"start\"}"),
                    FieldSpec::pick("coupling", FieldShape::Text, "\"direct\""),
                    FieldSpec::pick("once", FieldShape::Flag, "false"),
                    FieldSpec::pick("group", FieldShape::Whole, "0"),
                ],
                &Self::MOTION,
            ],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "watch.link",
            parts: &[&[
                FieldSpec::need("watch", FieldShape::Handle),
                FieldSpec::none("link", FieldShape::Object).like("{\"clip\":\"1\"}"),
            ]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "watch.remove",
            parts: &[&[FieldSpec::need("watch", FieldShape::Handle)]],
        },
        #[cfg(feature = "scroll")]
        CommandSpec {
            name: "watch.update",
            parts: &[&[
                FieldSpec::need("watch", FieldShape::Handle),
                FieldSpec::need("start", FieldShape::Number),
                FieldSpec::need("size", FieldShape::Number),
            ]],
        },
        CommandSpec {
            name: "world.fps",
            parts: &[&[FieldSpec::none("value", FieldShape::Number)]],
        },
        CommandSpec {
            name: "world.frame",
            parts: &[&[FieldSpec::need("time", FieldShape::Number)]],
        },
        CommandSpec {
            name: "world.hidden",
            parts: &[&[FieldSpec::need("value", FieldShape::Flag)]],
        },
        CommandSpec {
            name: "world.pace",
            parts: &[&[FieldSpec::need("value", FieldShape::Flag)]],
        },
        CommandSpec {
            name: "world.pause",
            parts: &[],
        },
        CommandSpec {
            name: "world.resume",
            parts: &[],
        },
        CommandSpec {
            name: "world.speed",
            parts: &[&[FieldSpec::need("value", FieldShape::Number)]],
        },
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

    /// The fields of one command, `None` for a name that is not in [`Remote::NAMES`].
    pub fn spec_of(name: &str) -> Option<&'static CommandSpec> {
        Self::FIELDS.iter().find(|spec| spec.name == name)
    }

    /// The fields of one command or of all, as one JSON line:
    /// `{"ok":true,"commands":[{"command":…,"fields":[{"name":…,"type":…,"required":…,"default":…,"example":…}]}]}`.
    /// Types are `number`, `integer`, `flag`, `text`, `handle`, `list`, `object` and `any`.
    /// An unknown name answers like [`Remote::run`] does.
    pub fn describe(name: Option<&str>) -> String {
        let commands = match name {
            None => Ok(Self::FIELDS.iter().map(CommandSpec::described).collect()),
            Some(name) => Self::spec_of(name)
                .map(|spec| vec![spec.described()])
                .ok_or((Self::UNKNOWN_COMMAND, Some("command"))),
        };
        match commands {
            Ok(commands) => Json::Object(vec![
                ("ok".into(), Json::Bool(true)),
                ("commands".into(), Json::List(commands)),
            ]),
            Err((invalid, field)) => Self::failure(invalid, field),
        }
        .written()
    }

    /// A snapshot as one JSON line: clock, whether frames are still needed, root scroll, lane
    /// values, changed lanes and every event since the last read. Reading drains the events.
    pub fn read(world: &mut World) -> String {
        let mut fields = vec![
            ("clock_ms".into(), Json::Number(world.clock().ms())),
            ("needs_frame".into(), Json::Bool(world.needs_frame())),
        ];
        #[cfg(feature = "scroll")]
        {
            let root = world.root();
            fields.push((
                "scroll".into(),
                Json::Object(vec![
                    ("value".into(), Json::Number(root.scroll())),
                    ("target".into(), Json::Number(root.target())),
                    ("limit".into(), Json::Number(root.limit())),
                ]),
            ));
        }
        fields.push((
            "values".into(),
            Json::List(world.values().iter().copied().map(Json::Number).collect()),
        ));
        fields.push((
            "changed".into(),
            Json::List(
                world
                    .changed()
                    .iter()
                    .map(|&index| Json::Number(f64::from(index)))
                    .collect(),
            ),
        ));
        let events = world.drain().map(Self::event).collect();
        fields.push(("events".into(), Json::List(events)));
        Json::Object(fields).written()
    }

    fn event(event: Event) -> Json {
        let text = |value: &str| Json::Text(value.into());
        #[cfg(any(feature = "scroll", feature = "tween"))]
        let handle = |handle: Handle| Json::Text(handle.raw().to_string());
        #[cfg(feature = "drag")]
        let pair = |pair: [f64; 2]| Json::List(vec![Json::Number(pair[0]), Json::Number(pair[1])]);
        let (area, signal, mut fields): (&str, &str, Vec<(&str, Json)>) = match event {
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "tween")]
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
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "drag")]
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
            #[cfg(feature = "drag")]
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
        Self::spec_of(name)
            .ok_or((Self::UNKNOWN_COMMAND, Some("command")))?
            .check(json)
            .map_err(|field| (Self::BAD_FIELD, Some(field)))?;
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
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "scroll")]
            "scroll.viewport" => {
                ScrollCommand::Viewport(Self::number(json, "width")?, Self::number(json, "height")?)
                    .into()
            }
            #[cfg(feature = "scroll")]
            "scroll.start" => ScrollCommand::Start(Self::scope(json)?).into(),
            #[cfg(feature = "scroll")]
            "scroll.stop" => ScrollCommand::Stop(Self::scope(json)?).into(),
            #[cfg(feature = "scroll")]
            "scroll.reset" => ScrollCommand::Reset(Self::scope(json)?).into(),
            #[cfg(feature = "scroll")]
            "scroll.lock" => ScrollCommand::Lock(Self::scope(json)?).into(),
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "tween")]
            "clip.create" => return Self::create(world, json),
            #[cfg(feature = "tween")]
            "clip.play" => ClipCommand::Play(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.pause" => ClipCommand::Pause(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.resume" => ClipCommand::Resume(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.restart" => ClipCommand::Restart(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.reverse" => ClipCommand::Reverse(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.seek" => {
                ClipCommand::Seek(Self::handle(json, "clip")?, Self::number(json, "time")?).into()
            }
            #[cfg(feature = "tween")]
            "clip.rate" => {
                ClipCommand::Rate(Self::handle(json, "clip")?, Self::number(json, "value")?).into()
            }
            #[cfg(feature = "tween")]
            "clip.stretch" => {
                ClipCommand::Stretch(Self::handle(json, "clip")?, Self::number(json, "duration")?)
                    .into()
            }
            #[cfg(feature = "tween")]
            "clip.refresh" => ClipCommand::Refresh(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.complete" => ClipCommand::Complete(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.cancel" => ClipCommand::Cancel(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.revert" => ClipCommand::Revert(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "clip.remove" => ClipCommand::Remove(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "group.pause" => Command::Group(GroupCommand::Pause(Self::group(json)?)),
            #[cfg(feature = "tween")]
            "group.resume" => Command::Group(GroupCommand::Resume(Self::group(json)?)),
            #[cfg(feature = "tween")]
            "group.revert" => Command::Group(GroupCommand::Revert(Self::group(json)?)),
            #[cfg(feature = "tween")]
            "group.remove" => Command::Group(GroupCommand::Remove(Self::group(json)?)),
            #[cfg(feature = "tween")]
            "follow.remove" => {
                Command::Follow(FollowCommand::Remove(Self::handle(json, "follower")?))
            }
            #[cfg(feature = "scroll")]
            "watch.remove" => Command::Watch(WatchCommand::Remove(Self::handle(json, "watch")?)),
            #[cfg(feature = "drag")]
            "drag.remove" => Command::Drag(DragCommand::Remove(Self::handle(json, "drag")?)),
            #[cfg(feature = "drag")]
            "gesture.remove" => {
                Command::Recognizer(RecognizerCommand::Remove(Self::handle(json, "gesture")?))
            }
            #[cfg(feature = "form")]
            "form.remove" => Command::Form(FormCommand::Remove(Self::handle(json, "form")?)),
            #[cfg(feature = "scroll")]
            "scroll.input" => {
                let input = Self::input(json)?;
                let layers = Self::layers(json)?;
                return Self::dispatch(world, name, ScrollCommand::Input(input, &layers).into());
            }
            #[cfg(feature = "scroll")]
            "scroll.native" => {
                ScrollCommand::NativeScroll(Self::scope(json)?, Self::number(json, "value")?).into()
            }
            #[cfg(feature = "scroll")]
            "scroll.shown" => {
                ScrollCommand::Shown(Self::scope(json)?, Self::number(json, "value")?).into()
            }
            #[cfg(feature = "scroll")]
            "scroll.measure" => {
                ScrollCommand::Measure(Self::scope(json)?, Self::dimensions(json)?).into()
            }
            #[cfg(feature = "scroll")]
            "motion.reduce" => ScrollCommand::ReducedMotion(Self::flag(json, "value")?).into(),
            #[cfg(feature = "scroll")]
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
            #[cfg(feature = "scroll")]
            "overflow.set" => ScrollCommand::Overflow(Self::flag(json, "value")?).into(),
            #[cfg(feature = "scroll")]
            "pointer.down" => {
                let button = Self::whole(json, "button", Some(0), u64::from(u16::MAX))? as u16;
                let layers = Self::layers(json)?;
                return Self::dispatch(world, name, ScrollCommand::Pointer(button, &layers).into());
            }
            #[cfg(feature = "scroll")]
            "link.click" => {
                let current = json
                    .get("current")
                    .and_then(Json::text)
                    .ok_or((Self::BAD_FIELD, Some("current")))?;
                let links = Self::texts(json, "links")?;
                return Self::dispatch(world, name, ScrollCommand::Click(current, &links).into());
            }
            #[cfg(feature = "scroll")]
            "anchor.go" => ScrollCommand::Anchor(Self::target(json)?).into(),
            #[cfg(feature = "scroll")]
            "nested.detach" => {
                ScrollCommand::Detach(Self::whole(json, "nested", None, u64::MAX)?).into()
            }
            #[cfg(feature = "scroll")]
            "snap.init" => ScrollCommand::SnapInit(Self::snap(json)?).into(),
            #[cfg(feature = "scroll")]
            "snap.add" => ScrollCommand::SnapAdd(Self::number(json, "value")?).into(),
            #[cfg(feature = "scroll")]
            "snap.element" => {
                let rect = Self::rect(json)?;
                let aligns = Self::aligns(json)?;
                return Self::dispatch(
                    world,
                    name,
                    ScrollCommand::SnapAddElement(rect, &aligns).into(),
                );
            }
            #[cfg(feature = "scroll")]
            "snap.update" => {
                ScrollCommand::SnapUpdate(Self::index(json, "id")?, Self::rect(json)?).into()
            }
            #[cfg(feature = "scroll")]
            "snap.remove" => ScrollCommand::SnapRemove(Self::index(json, "id")?).into(),
            #[cfg(feature = "scroll")]
            "snap.go" => ScrollCommand::SnapGoTo(Self::signed(json, "index")?).into(),
            #[cfg(feature = "scroll")]
            "snap.next" => ScrollCommand::SnapNext.into(),
            #[cfg(feature = "scroll")]
            "snap.previous" => ScrollCommand::SnapPrevious.into(),
            #[cfg(feature = "scroll")]
            "snap.start" => ScrollCommand::SnapStart.into(),
            #[cfg(feature = "scroll")]
            "snap.stop" => ScrollCommand::SnapStop.into(),
            "lane.remove_many" => {
                let lanes = Self::handles(json, "lanes")?;
                return Self::dispatch(world, name, LaneCommand::RemoveMany(&lanes).into());
            }
            #[cfg(feature = "tween")]
            "clip.open" => ClipCommand::Open(Self::playback(json)?).into(),
            #[cfg(feature = "tween")]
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
            #[cfg(feature = "tween")]
            "clip.label" => ClipCommand::Label(
                Self::handle(json, "clip")?,
                Self::index(json, "label")?,
                Self::position(json)?,
            )
            .into(),
            #[cfg(feature = "tween")]
            "clip.marker" => ClipCommand::Marker(
                Self::handle(json, "clip")?,
                Self::index(json, "marker")?,
                Self::position(json)?,
            )
            .into(),
            #[cfg(feature = "tween")]
            "clip.seal" => ClipCommand::Seal(Self::handle(json, "clip")?).into(),
            #[cfg(feature = "tween")]
            "follow.motion" => Command::Follow(FollowCommand::Motion {
                lane: Self::handle(json, "lane")?,
                channel: Self::whole(json, "channel", Some(0), u64::from(u8::MAX))? as u8,
                motion: Self::motion(json)?,
                group: Self::whole(json, "group", Some(0), u64::from(u32::MAX))? as u32,
            }),
            #[cfg(feature = "tween")]
            "follow.set" => Command::Follow(FollowCommand::Set(
                Self::handle(json, "follower")?,
                Self::number(json, "value")?,
            )),
            #[cfg(feature = "tween")]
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
            #[cfg(feature = "tween")]
            "state.go" => Command::Follow(FollowCommand::Go(Self::index(json, "state")?)),
            #[cfg(feature = "scroll")]
            "watch.add" => {
                let spec = Self::watch(json)?;
                return Self::dispatch(world, name, Command::Watch(WatchCommand::Add(&spec)));
            }
            #[cfg(feature = "scroll")]
            "watch.update" => Command::Watch(WatchCommand::Update(
                Self::handle(json, "watch")?,
                Self::number(json, "start")?,
                Self::number(json, "size")?,
            )),
            #[cfg(feature = "scroll")]
            "watch.link" => Command::Watch(WatchCommand::Link(
                Self::handle(json, "watch")?,
                Self::link(json)?,
            )),
            #[cfg(feature = "drag")]
            "drag.add" => {
                let points = [Self::points(json, "snap_x")?, Self::points(json, "snap_y")?];
                let spec = Self::drag(json, &points)?;
                return Self::dispatch(world, name, Command::Drag(DragCommand::Add(&spec)));
            }
            #[cfg(feature = "drag")]
            "drag.bounds" => Command::Drag(DragCommand::Bounds(
                Self::handle(json, "drag")?,
                Self::bounds(json, "bounds")?,
            )),
            #[cfg(feature = "drag")]
            "drag.down" => Command::Drag(DragCommand::Down(
                Self::handle(json, "drag")?,
                Self::contact(json)?,
            )),
            #[cfg(feature = "drag")]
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
            #[cfg(feature = "drag")]
            "drag.up" => Command::Drag(DragCommand::Up(
                Self::handle(json, "drag")?,
                Self::contact(json)?,
            )),
            #[cfg(feature = "drag")]
            "drag.cancel" => Command::Drag(DragCommand::Cancel(Self::handle(json, "drag")?)),
            #[cfg(feature = "drag")]
            "drag.enable" => Command::Drag(DragCommand::Enable(
                Self::handle(json, "drag")?,
                Self::flag(json, "value")?,
            )),
            #[cfg(feature = "drag")]
            "drag.set" => Command::Drag(DragCommand::Set(
                Self::handle(json, "drag")?,
                [Self::optional(json, "x")?, Self::optional(json, "y")?],
            )),
            #[cfg(feature = "drag")]
            "drag.stop" => Command::Drag(DragCommand::Stop(Self::handle(json, "drag")?)),
            #[cfg(feature = "drag")]
            "drag.reset" => Command::Drag(DragCommand::Reset(Self::handle(json, "drag")?)),
            #[cfg(feature = "drag")]
            "drag.in_view" => Command::Drag(DragCommand::InView(
                Self::handle(json, "drag")?,
                Self::bounds(json, "bounds")?.ok_or((Self::BAD_FIELD, Some("bounds")))?,
            )),
            #[cfg(feature = "drag")]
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
            #[cfg(feature = "drag")]
            "gesture.down" => Command::Recognizer(RecognizerCommand::Down(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            #[cfg(feature = "drag")]
            "gesture.move" => Command::Recognizer(RecognizerCommand::Move(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            #[cfg(feature = "drag")]
            "gesture.up" => Command::Recognizer(RecognizerCommand::Up(
                Self::handle(json, "gesture")?,
                Self::contact(json)?,
            )),
            #[cfg(feature = "drag")]
            "gesture.cancel" => {
                Command::Recognizer(RecognizerCommand::Cancel(Self::handle(json, "gesture")?))
            }
            #[cfg(feature = "form")]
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
            #[cfg(feature = "form")]
            "path.remove" => Command::Form(FormCommand::Discard(Self::handle(json, "path")?)),
            #[cfg(feature = "form")]
            "form.trail" => Command::Form(FormCommand::Trail(
                TrailSpec::new(
                    Self::handle(json, "path")?,
                    Self::feed(json, "progress")?,
                    Self::handle(json, "out")?,
                )
                .shifted(Self::number_or(json, "offset", 0.0)?),
            )),
            #[cfg(feature = "form")]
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
            #[cfg(feature = "form")]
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
            #[cfg(feature = "form")]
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
            #[cfg(feature = "form")]
            "form.lines" => {
                let blocks = Self::blocks(json)?;
                return Self::dispatch(world, name, Command::Form(FormCommand::Lines(&blocks)));
            }
            #[cfg(feature = "form")]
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

    #[cfg(feature = "tween")]
    fn create(world: &mut World, json: &Json) -> Result<Reply, (Invalid, Option<&'static str>)> {
        Self::spec(json, |spec| {
            Self::dispatch(world, "clip.create", ClipCommand::Create(spec).into())
        })
    }

    #[cfg(feature = "tween")]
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

    #[cfg(feature = "tween")]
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

    #[cfg(feature = "tween")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
    fn dimensions(json: &Json) -> Result<Dimensions, (Invalid, Option<&'static str>)> {
        Ok(Dimensions::new(
            Self::number(json, "width")?,
            Self::number(json, "height")?,
            Self::number(json, "scroll_width")?,
            Self::number(json, "scroll_height")?,
        ))
    }

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
    fn rect(json: &Json) -> Result<SnapRect, (Invalid, Option<&'static str>)> {
        Ok(SnapRect {
            top: Self::number(json, "top")?,
            left: Self::number_or(json, "left", 0.0)?,
            width: Self::number_or(json, "width", 0.0)?,
            height: Self::number(json, "height")?,
        })
    }

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(any(feature = "scroll", feature = "tween"))]
    fn motion(json: &Json) -> Result<Motion, (Invalid, Option<&'static str>)> {
        Ok(Motion {
            lerp: Self::optional(json, "lerp")?,
            duration: Self::optional(json, "duration")?,
            easing: Self::easing(json)?,
        })
    }

    #[cfg(feature = "drag")]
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

    #[cfg(feature = "drag")]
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

    #[cfg(feature = "drag")]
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

    #[cfg(feature = "drag")]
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

    #[cfg(feature = "drag")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "scroll")]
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

    #[cfg(feature = "form")]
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

    #[cfg(feature = "form")]
    fn blocks(json: &Json) -> Result<Vec<Block>, (Invalid, Option<&'static str>)> {
        json.get("blocks")
            .and_then(Json::list)
            .ok_or((Self::BAD_FIELD, Some("blocks")))?
            .iter()
            .map(Self::block)
            .collect()
    }

    #[cfg(feature = "form")]
    fn block(json: &Json) -> Result<Block, (Invalid, Option<&'static str>)> {
        Ok(Block {
            x: Self::number(json, "x")?,
            y: Self::number(json, "y")?,
            width: Self::number(json, "width")?,
            height: Self::number(json, "height")?,
        })
    }

    #[cfg(feature = "form")]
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

    #[cfg(feature = "scroll")]
    fn signed(json: &Json, key: &'static str) -> Result<i64, (Invalid, Option<&'static str>)> {
        Self::optional(json, key)?
            .filter(|number| number.fract() == 0.0 && number.abs() <= Self::EXACT)
            .map(|number| number as i64)
            .ok_or((Self::BAD_FIELD, Some(key)))
    }

    #[cfg(feature = "tween")]
    fn keys(track: &Json) -> Result<Vec<Key>, (Invalid, Option<&'static str>)> {
        match track.get("keys") {
            None => Ok(vec![Self::key(track)?]),
            Some(Json::List(items)) => items.iter().map(Self::key).collect(),
            Some(_) => Err((Self::BAD_FIELD, Some("keys"))),
        }
    }

    #[cfg(feature = "tween")]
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

    #[cfg(any(feature = "scroll", feature = "tween"))]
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

    #[cfg(feature = "scroll")]
    fn scope(json: &Json) -> Result<Scope, (Invalid, Option<&'static str>)> {
        Ok(match json.get("nested") {
            None | Some(Json::Null) => Scope::Root,
            Some(_) => Scope::Nested(Self::whole(json, "nested", None, u64::MAX)?),
        })
    }

    #[cfg(feature = "scroll")]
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
