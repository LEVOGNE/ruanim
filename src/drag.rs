//! Pointers and gestures: draggable elements, recognizers and contacts.
//! Builds on the foundation and the scroll area and is the only source of pointer state.

use crate::base::{
    Animate, Decay, Detents, Gap, Handle, Maths, Motion, Reply, Rubber, Slots, Spill, Spring,
    Ticks, Tracker,
};
use crate::scroll::Layer;
use std::vec::Drain;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Kind of pointer device that produced a contact.
pub enum ContactKind {
    #[default]
    /// Mouse pointer; uses the smaller movement slop.
    Mouse,
    /// Touch pointer; uses the larger movement slop.
    Touch,
}

impl ContactKind {
    /// Movement in pixels a press may drift before it counts as a drag or a stray.
    pub const fn slop(self) -> f64 {
        match self {
            ContactKind::Mouse => 3.0,
            ContactKind::Touch => 7.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// One pointer sample: which pointer, when, where and of what kind.
pub struct Contact {
    /// Pointer identifier; distinguishes fingers of a multi-touch gesture.
    pub pointer: u32,
    /// Sample time in milliseconds.
    pub time: f64,
    /// Horizontal position in pixels.
    pub x: f64,
    /// Vertical position in pixels.
    pub y: f64,
    /// Device kind of the pointer.
    pub kind: ContactKind,
}

impl Contact {
    /// Largest accepted absolute coordinate or distance in pixels; larger values are invalid.
    pub const REACH: f64 = 1e12;

    /// Creates a mouse contact for a pointer at time `time` (ms) and position (`x`, `y`) in pixels.
    pub const fn new(pointer: u32, time: f64, x: f64, y: f64) -> Self {
        Self {
            pointer,
            time,
            x,
            y,
            kind: ContactKind::Mouse,
        }
    }

    /// Returns this contact marked as a touch contact.
    pub const fn touch(mut self) -> Self {
        self.kind = ContactKind::Touch;
        self
    }

    fn point(self) -> [f64; 2] {
        [self.x, self.y]
    }

    fn within(value: f64) -> bool {
        value.abs() <= Self::REACH
    }

    fn valid(self) -> bool {
        Ticks::from_ms(self.time).is_some() && Self::within(self.x) && Self::within(self.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Which axes a draggable may move along.
pub enum DragAxis {
    #[default]
    /// Free movement on both axes.
    Both,
    /// Movement on the horizontal axis only.
    Horizontal,
    /// Movement on the vertical axis only.
    Vertical,
    /// Both axes open until the drag starts; then only the axis with the larger initial movement.
    Dominant,
}

impl DragAxis {
    fn open(self) -> [bool; 2] {
        match self {
            DragAxis::Both | DragAxis::Dominant => [true, true],
            DragAxis::Horizontal => [true, false],
            DragAxis::Vertical => [false, true],
        }
    }

    fn locked(self, delta: [f64; 2]) -> [bool; 2] {
        match self {
            DragAxis::Dominant => {
                let sideways = delta[0].abs() >= delta[1].abs();
                [sideways, !sideways]
            }
            _ => self.open(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Rectangular position limits of a draggable.
pub struct DragBounds {
    /// Lower limits `[x, y]` in pixels.
    pub min: [f64; 2],
    /// Upper limits `[x, y]` in pixels.
    pub max: [f64; 2],
}

impl DragBounds {
    /// Creates bounds from lower and upper limits `[x, y]` in pixels.
    pub const fn new(min: [f64; 2], max: [f64; 2]) -> Self {
        Self { min, max }
    }

    fn valid(&self) -> bool {
        (0..2).all(|axis| {
            Contact::within(self.min[axis])
                && Contact::within(self.max[axis])
                && self.min[axis] <= self.max[axis]
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
/// Snapping rule for one axis of a draggable.
pub enum DragSnap<'a> {
    #[default]
    /// No snapping.
    Free,
    /// Snap to a regular grid: `step` is the positive spacing and `origin` one grid line, both in pixels.
    Grid {
        /// Distance between two positions; positive.
        step: f64,
        /// One position on the grid.
        origin: f64,
    },
    /// Snap to the nearest of the given positions in pixels.
    Points(&'a [f64]),
}

impl DragSnap<'_> {
    /// Maximum number of snap points accepted in `Points`.
    pub const LIMIT: usize = 4096;

    fn valid(&self) -> bool {
        match *self {
            DragSnap::Free => true,
            DragSnap::Grid { step, origin } => {
                Detents::Grid { step, origin }.valid()
                    && Contact::within(step)
                    && Contact::within(origin)
            }
            DragSnap::Points(points) => {
                !points.is_empty()
                    && points.len() <= Self::LIMIT
                    && points.iter().all(|point| Contact::within(*point))
            }
        }
    }
}

#[derive(Debug)]
struct Rail {
    detents: Detents,
    points: Vec<f64>,
}

impl Rail {
    fn copy(snap: DragSnap<'_>) -> Rail {
        let mut rail = Rail {
            detents: Detents::Free,
            points: Vec::new(),
        };
        match snap {
            DragSnap::Free => {}
            DragSnap::Grid { step, origin } => rail.detents = Detents::Grid { step, origin },
            DragSnap::Points(points) => {
                rail.points = points.to_vec();
                rail.points.sort_unstable_by(f64::total_cmp);
            }
        }
        rail
    }

    fn active(&self) -> bool {
        self.detents != Detents::Free || !self.points.is_empty()
    }

    fn settle(&self, at: f64) -> f64 {
        let found = Detents::nearest(&self.points, at).unwrap_or_else(|| self.detents.settle(at));
        if Contact::within(found) { found } else { at }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Inertia settings applied when a drag is released.
pub struct Throw {
    /// Friction curve that carries the draggable after release.
    pub decay: Decay,
    /// Spring that settles the draggable on its target or back inside the bounds.
    pub spring: Spring,
    /// Upper limit of the release speed in pixels per millisecond.
    pub fastest: f64,
    /// Lower limit of the release speed in pixels per millisecond; a moving release is raised to it.
    pub slowest: f64,
    /// Factor applied to the measured release velocity.
    pub multiplier: f64,
}

impl Default for Throw {
    fn default() -> Self {
        Self {
            decay: Decay::Exponential(0.325),
            spring: Rubber::recoil(),
            fastest: 20.0,
            slowest: 0.0,
            multiplier: 1.0,
        }
    }
}

impl Throw {
    /// Largest accepted speed value in pixels per millisecond.
    pub const FASTEST: f64 = 1000.0;
    const SHORTEST: f64 = 0.5;
    const PER_SECOND: f64 = 1000.0;
    const BENT_LEAST: f64 = 0.6;
    const BENT_MOST: f64 = 3.0;

    fn valid(&self) -> bool {
        (0.0..=Self::FASTEST).contains(&self.fastest)
            && (0.0..=self.fastest).contains(&self.slowest)
            && (0.0..=Self::FASTEST).contains(&self.multiplier)
            && self.decay.valid()
            && Contact::within(self.decay.travel(self.fastest * Self::PER_SECOND))
    }

    fn carried(&self, velocity: f64) -> f64 {
        Maths::clamp(-self.fastest, velocity, self.fastest)
    }

    fn thrown(&self, velocity: f64) -> f64 {
        let scaled = velocity * self.multiplier;
        if scaled == 0.0 {
            return 0.0;
        }
        Maths::sign(scaled) * Maths::clamp(self.slowest, scaled.abs(), self.fastest)
    }

    fn launch(
        &self,
        ride: &mut Ride,
        from: f64,
        velocity: f64,
        rail: &Rail,
        rubber: Rubber,
        (low, high): (f64, f64),
    ) {
        let velocity = self.carried(velocity / Self::PER_SECOND) * Self::PER_SECOND;
        let travel = self.decay.travel(velocity);
        let projected = from + travel;
        let landing = rail.settle(rubber.stretch(projected, low, high));
        let target = Maths::clamp(low, landing, high);
        let brisk = travel.abs() >= Self::SHORTEST;
        ride.floor = from.min(low - rubber.reach());
        ride.ceiling = from.max(high + rubber.reach());
        ride.target = target;
        ride.wall = None;
        ride.animate.stop();
        if !brisk && (target - from).abs() < Self::SHORTEST {
            return;
        }
        if brisk && from == Maths::clamp(low, from, high) {
            if (projected > high && target == high) || (projected < low && target == low) {
                ride.wall = Some((self.spring, Maths::sign(velocity)));
                ride.animate.glide(from, velocity, self.decay);
                return;
            }
            if let Some(decay) = self.bent(velocity, target - from, travel) {
                ride.animate.glide(from, velocity, decay);
                return;
            }
        }
        ride.animate
            .fling(from, target, velocity, Motion::spring(self.spring));
    }

    fn bent(&self, velocity: f64, way: f64, travel: f64) -> Option<Decay> {
        if way == travel {
            return Some(self.decay);
        }
        (Self::BENT_LEAST..=Self::BENT_MOST)
            .contains(&(way / travel))
            .then(|| self.decay.reaching(velocity, way))
            .flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Edge scrolling region: dragging near its borders requests scrolling.
pub struct DragEdge {
    /// Lower corner `[x, y]` of the region in pixels.
    pub min: [f64; 2],
    /// Upper corner `[x, y]` of the region in pixels.
    pub max: [f64; 2],
    /// Width in pixels of the active band inside each border.
    pub zone: f64,
    /// Scroll speed at the border itself.
    pub speed: f64,
}

impl DragEdge {
    /// Largest accepted `speed`.
    pub const FASTEST: f64 = 1e6;

    fn valid(&self) -> bool {
        DragBounds::new(self.min, self.max).valid()
            && self.zone > 0.0
            && Contact::within(self.zone)
            && (0.0..=Self::FASTEST).contains(&self.speed)
    }

    fn push(&self, axis: usize, at: f64) -> f64 {
        let before = Maths::clamp(-1.0, (at - self.min[axis] - self.zone) / self.zone, 0.0);
        let after = Maths::clamp(0.0, (at - self.max[axis] + self.zone) / self.zone, 1.0);
        (before + after) * self.speed
    }
}

#[derive(Clone, Copy, Debug)]
/// Configuration of a draggable, passed to `DragCommand::Add`.
pub struct DragSpec<'a> {
    /// Initial position `[x, y]` in pixels; also the target of reset.
    pub start: [f64; 2],
    /// Axes the draggable may move along.
    pub axis: DragAxis,
    /// Position limits; `None` means unbounded.
    pub bounds: Option<DragBounds>,
    /// Elastic resistance applied beyond the bounds.
    pub rubber: Rubber,
    /// Snapping rules for the x and y axes.
    pub snap: [DragSnap<'a>; 2],
    /// Inertia settings applied on release.
    pub throw: Throw,
    /// Optional edge scrolling region.
    pub edge: Option<DragEdge>,
    /// Group id used to pause or discard several draggables together.
    pub group: u32,
    /// Optional function mapping each reported coordinate; non-finite results are ignored.
    pub modifier: Option<fn(f64) -> f64>,
}

impl Default for DragSpec<'_> {
    fn default() -> Self {
        Self::new([0.0, 0.0])
    }
}

impl DragSpec<'_> {
    /// Creates a spec starting at `start` (pixels) with default axis, rubber, throw and no bounds, snap or edge.
    pub fn new(start: [f64; 2]) -> Self {
        Self {
            start,
            axis: DragAxis::default(),
            bounds: None,
            rubber: Rubber::default(),
            snap: [DragSnap::Free; 2],
            throw: Throw::default(),
            edge: None,
            group: 0,
            modifier: None,
        }
    }

    fn valid(&self) -> bool {
        self.start.iter().all(|value| Contact::within(*value))
            && self.bounds.as_ref().is_none_or(DragBounds::valid)
            && self.snap.iter().all(DragSnap::valid)
            && self.throw.valid()
            && self.edge.as_ref().is_none_or(DragEdge::valid)
    }
}

#[derive(Clone, Copy, Debug)]
/// Command addressed to the drag layer.
pub enum DragCommand<'a> {
    /// Creates a draggable from a spec.
    Add(&'a DragSpec<'a>),
    /// Replaces the bounds of a draggable; `None` removes them.
    Bounds(Handle, Option<DragBounds>),
    /// Pointer pressed on a draggable.
    Down(Handle, Contact),
    /// Pointer moved; the layers are the scrollable ancestors that touch input may yield to.
    Move(Handle, Contact, &'a [Layer]),
    /// Pointer released; starts throw inertia.
    Up(Handle, Contact),
    /// Aborts a press or drag without throw momentum.
    Cancel(Handle),
    /// Enables or disables a draggable; disabling halts it.
    Enable(Handle, bool),
    /// Removes a draggable.
    Remove(Handle),
    /// Moves to the given pixel position per axis; `None` leaves that axis unchanged.
    Set(Handle, [Option<f64>; 2]),
    /// Stops inertia in place and settles inside the bounds.
    Stop(Handle),
    /// Returns to the start position.
    Reset(Handle),
    /// Moves the draggable inside the given view area, animated by the throw spring.
    InView(Handle, DragBounds),
}

impl DragCommand<'_> {
    /// Maximum number of scroll layers accepted in `Move`.
    pub const PATH_LIMIT: usize = 64;

    /// Command name in the form `drag.verb`.
    pub fn name(&self) -> &'static str {
        match self {
            DragCommand::Add(_) => "drag.add",
            DragCommand::Bounds(..) => "drag.bounds",
            DragCommand::Down(..) => "drag.down",
            DragCommand::Move(..) => "drag.move",
            DragCommand::Up(..) => "drag.up",
            DragCommand::Cancel(_) => "drag.cancel",
            DragCommand::Enable(..) => "drag.enable",
            DragCommand::Remove(_) => "drag.remove",
            DragCommand::Set(..) => "drag.set",
            DragCommand::Stop(_) => "drag.stop",
            DragCommand::Reset(_) => "drag.reset",
            DragCommand::InView(..) => "drag.in_view",
        }
    }

    pub(crate) fn finite(&self) -> bool {
        match self {
            DragCommand::Add(spec) => spec.valid(),
            DragCommand::Bounds(_, bounds) => bounds.as_ref().is_none_or(DragBounds::valid),
            DragCommand::Down(_, contact) | DragCommand::Up(_, contact) => contact.valid(),
            DragCommand::Move(_, contact, path) => {
                contact.valid() && path.len() <= Self::PATH_LIMIT && path.iter().all(Layer::finite)
            }
            DragCommand::Set(_, at) => at.iter().flatten().all(|value| Contact::within(*value)),
            DragCommand::InView(_, bounds) => bounds.valid(),
            DragCommand::Cancel(_)
            | DragCommand::Enable(..)
            | DragCommand::Remove(_)
            | DragCommand::Stop(_)
            | DragCommand::Reset(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Current phase of a draggable.
pub enum DragPhase {
    #[default]
    /// At rest.
    Idle,
    /// Pointer is down but the slop has not been exceeded.
    Pressed,
    /// Pointer is down and the draggable follows it.
    Dragging,
    /// Moving by inertia or a settling animation after release.
    Flying,
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Notification emitted by a draggable.
pub enum DragSignal {
    /// Pointer pressed on the draggable.
    Grabbed,
    /// Position changed; carries `[x, y]` in pixels.
    Moved([f64; 2]),
    /// Snap target changed; carries `[x, y]` in pixels.
    Snapped([f64; 2]),
    /// Pointer released; `velocity` is `[x, y]` in pixels per millisecond.
    Released {
        /// Velocity `[x, y]` in pixels per millisecond.
        velocity: [f64; 2],
    },
    /// Movement ended; carries the final `[x, y]` in pixels.
    Settled([f64; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// A drag signal tagged with the draggable that emitted it.
pub struct DragEvent {
    /// Draggable that emitted the signal.
    pub drag: Handle,
    /// The notification itself.
    pub signal: DragSignal,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    pointer: u32,
    time: f64,
    press: [f64; 2],
    point: [f64; 2],
    origin: [f64; 2],
    slop: f64,
    open: [bool; 2],
}

impl Hold {
    fn raw(&self, axis: usize) -> f64 {
        self.origin[axis] + (self.point[axis] - self.press[axis])
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Ride {
    animate: Animate,
    target: f64,
    floor: f64,
    ceiling: f64,
    wall: Option<(Spring, f64)>,
}

impl Ride {
    fn advance(&mut self, seconds: f64) -> Option<f64> {
        let step = self.animate.advance(seconds)?;
        if let Some((spring, heading)) = self.wall
            && (step.value - self.target) * heading > 0.0
        {
            self.wall = None;
            let velocity = self.animate.velocity();
            self.animate
                .fling(step.value, self.target, velocity, Motion::spring(spring));
            return Some(Maths::clamp(self.floor, step.value, self.ceiling));
        }
        Some(if step.completed {
            self.target
        } else {
            Maths::clamp(self.floor, step.value, self.ceiling)
        })
    }
}

#[derive(Debug)]
/// A draggable with bounds, rubber band, snapping, throw inertia and optional edge scrolling.
pub struct Drag {
    id: Handle,
    axis: DragAxis,
    bounds: Option<DragBounds>,
    rubber: Rubber,
    rails: [Rail; 2],
    group: u32,
    start: [f64; 2],
    position: [f64; 2],
    snapped: [f64; 2],
    hold: Option<Hold>,
    throw: Throw,
    edge: Option<DragEdge>,
    tracker: Tracker,
    modifier: Option<fn(f64) -> f64>,
    rides: [Ride; 2],
    clock: Gap,
    dragging: bool,
    caught: bool,
    enabled: bool,
    paused: bool,
}

impl Drag {
    /// Current phase: idle, pressed, dragging or flying.
    pub fn phase(&self) -> DragPhase {
        match self.hold {
            Some(_) if self.dragging => DragPhase::Dragging,
            Some(_) => DragPhase::Pressed,
            None if self.flying() => DragPhase::Flying,
            None => DragPhase::Idle,
        }
    }

    /// Position `[x, y]` in pixels each axis is heading to, or its current position when not animating.
    pub fn target(&self) -> [f64; 2] {
        [0, 1].map(|axis| {
            if self.rides[axis].animate.is_running() {
                self.rides[axis].target
            } else {
                self.position[axis]
            }
        })
    }

    /// Current velocity `[x, y]` in pixels per millisecond: tracked while held, animated while flying.
    pub fn velocity(&self) -> [f64; 2] {
        match self.hold {
            Some(hold) => self.tracker.velocity(hold.time),
            None => [0, 1].map(|axis| self.rides[axis].animate.velocity() / Throw::PER_SECOND),
        }
    }

    /// Requested edge scroll `[x, y]` while dragging inside the edge zone; zero otherwise.
    pub fn edge_scroll(&self) -> [f64; 2] {
        let Some((hold, edge)) = self.hold.filter(|_| self.dragging).zip(self.edge) else {
            return [0.0, 0.0];
        };
        [0, 1].map(|axis| {
            if hold.open[axis] {
                edge.push(axis, hold.point[axis])
            } else {
                0.0
            }
        })
    }

    fn flying(&self) -> bool {
        self.rides.iter().any(|ride| ride.animate.is_running())
    }

    fn pending(&self) -> bool {
        (self.flying() && !self.paused) || self.edge_scroll() != [0.0, 0.0]
    }

    /// Current position `[x, y]` in pixels, before the modifier is applied.
    pub fn position(&self) -> [f64; 2] {
        self.position
    }

    /// Last reported snap position `[x, y]` in pixels.
    pub fn snapped(&self) -> [f64; 2] {
        self.snapped
    }

    /// Current bounds, if any.
    pub fn bounds(&self) -> Option<DragBounds> {
        self.bounds
    }

    /// Whether the draggable accepts input.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Position within the bounds per axis as 0..1 progress; zero without bounds or on a zero-width axis.
    pub fn progress(&self) -> [f64; 2] {
        let Some(bounds) = self.bounds else {
            return [0.0, 0.0];
        };
        [0, 1].map(|axis| {
            let width = bounds.max[axis] - bounds.min[axis];
            if width > 0.0 {
                Maths::unit((self.position[axis] - bounds.min[axis]) / width)
            } else {
                0.0
            }
        })
    }

    fn range(&self, axis: usize) -> (f64, f64) {
        self.bounds
            .map_or((f64::NEG_INFINITY, f64::INFINITY), |bounds| {
                (bounds.min[axis], bounds.max[axis])
            })
    }

    fn inside(&self, axis: usize, at: f64) -> f64 {
        let (low, high) = self.range(axis);
        Maths::clamp(low, at, high)
    }

    fn notch(&self, axis: usize, at: f64) -> f64 {
        self.inside(axis, self.rails[axis].settle(at))
    }

    fn emit(&self, outbox: &mut Vec<DragEvent>, signal: DragSignal) {
        let signal = match signal {
            DragSignal::Moved(at) => DragSignal::Moved(self.shown(at)),
            DragSignal::Settled(at) => DragSignal::Settled(self.shown(at)),
            DragSignal::Snapped(at) => DragSignal::Snapped(self.shown(at)),
            other => other,
        };
        outbox.push(DragEvent {
            drag: self.id,
            signal,
        });
    }

    /// Maps a position through the modifier function; unchanged when none is set or the result is not finite.
    pub fn shown(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|value| Maths::shaped(value, self.modifier))
    }

    fn shift(&mut self, next: [f64; 2], outbox: &mut Vec<DragEvent>) {
        if next == self.position {
            return;
        }
        self.position = next;
        self.emit(outbox, DragSignal::Moved(next));
    }

    fn mark(&mut self, next: [f64; 2], outbox: &mut Vec<DragEvent>) {
        if next == self.snapped {
            return;
        }
        self.snapped = next;
        if self.rails.iter().any(Rail::active) {
            self.emit(outbox, DragSignal::Snapped(next));
        }
    }

    fn nearest(&self) -> [f64; 2] {
        [0, 1].map(|axis| self.notch(axis, self.position[axis]))
    }

    fn land(&mut self) {
        for ride in &mut self.rides {
            ride.animate.stop();
        }
    }

    fn down(&mut self, contact: Contact, outbox: &mut Vec<DragEvent>) -> Reply {
        if !self.enabled || self.paused || self.hold.is_some() {
            return Reply::REJECTED;
        }
        self.caught = self.flying();
        self.land();
        let origin = [0, 1].map(|axis| {
            let (low, high) = self.range(axis);
            self.rubber.relax(self.position[axis], low, high)
        });
        self.hold = Some(Hold {
            pointer: contact.pointer,
            time: contact.time,
            press: contact.point(),
            point: contact.point(),
            origin,
            slop: contact.kind.slop(),
            open: self.axis.open(),
        });
        self.dragging = false;
        self.tracker.reset();
        self.tracker.push(contact.time, self.position);
        self.emit(outbox, DragSignal::Grabbed);
        Reply::NONE
    }

    fn follows(&self, contact: Contact) -> bool {
        self.hold
            .is_some_and(|hold| hold.pointer == contact.pointer && contact.time >= hold.time)
    }

    fn yields(path: &[Layer], delta: [f64; 2]) -> bool {
        delta != [0.0, 0.0] && path.iter().any(|layer| layer.scrolls(-delta[0], -delta[1]))
    }

    fn placed(&self, hold: &Hold) -> [f64; 2] {
        [0, 1].map(|axis| {
            if !hold.open[axis] {
                return self.position[axis];
            }
            let (low, high) = self.range(axis);
            let raw = hold.raw(axis);
            self.rubber.stretch(raw, low, high)
        })
    }

    fn drag(
        &mut self,
        contact: Contact,
        path: &[Layer],
        still: bool,
        outbox: &mut Vec<DragEvent>,
    ) -> Reply {
        if !self.follows(contact) {
            return Reply::REJECTED;
        }
        let Some(mut hold) = self.hold else {
            return Reply::REJECTED;
        };
        let moved = contact.point() != hold.point;
        hold.time = contact.time;
        hold.point = contact.point();
        let delta = [0, 1].map(|axis| hold.point[axis] - hold.press[axis]);
        if !self.dragging {
            if contact.kind == ContactKind::Touch && Self::yields(path, delta) {
                hold.press = hold.point;
                self.hold = Some(hold);
                self.tracker.reset();
                self.tracker.push(contact.time, self.position);
                return Reply::NONE;
            }
            let open = self.axis.open();
            self.dragging = (0..2).any(|axis| open[axis] && delta[axis].abs() > hold.slop);
            if self.dragging {
                hold.open = self.axis.locked(delta);
            }
        }
        self.hold = Some(hold);
        if still || moved {
            let next = self.placed(&hold);
            self.tracker.push(contact.time, next);
        }
        if !self.dragging {
            return Reply::NONE;
        }
        self.place(outbox);
        Reply::PREVENT
    }

    fn carried(&mut self, moved: [f64; 2], outbox: &mut Vec<DragEvent>) {
        if let Some(hold) = self.hold.as_mut() {
            for (axis, amount) in moved.into_iter().enumerate() {
                if hold.open[axis] {
                    hold.origin[axis] += amount;
                }
            }
        }
        self.place(outbox);
    }

    fn place(&mut self, outbox: &mut Vec<DragEvent>) {
        let Some(hold) = self.hold.filter(|_| self.dragging) else {
            return;
        };
        let next = self.placed(&hold);
        self.shift(next, outbox);
        let snapped = self.nearest();
        self.mark(snapped, outbox);
    }

    fn up(&mut self, contact: Contact, outbox: &mut Vec<DragEvent>) -> Reply {
        let Some(hold) = self.hold.filter(|hold| hold.pointer == contact.pointer) else {
            return Reply::REJECTED;
        };
        let contact = Contact {
            time: contact.time.max(hold.time),
            ..contact
        };
        let reply = self.drag(contact, &[], false, outbox);
        if reply == Reply::REJECTED {
            return reply;
        }
        let velocity = self.tracker.velocity(contact.time);
        self.release(velocity, Some(contact.time), outbox);
        reply
    }

    fn release(&mut self, velocity: [f64; 2], time: Option<f64>, outbox: &mut Vec<DragEvent>) {
        let Some(hold) = self.hold.take() else {
            return;
        };
        let dragged = std::mem::take(&mut self.dragging);
        let caught = std::mem::take(&mut self.caught);
        let velocity = [0, 1].map(|axis| {
            if dragged && hold.open[axis] {
                self.throw.thrown(velocity[axis])
            } else {
                0.0
            }
        });
        self.emit(outbox, DragSignal::Released { velocity });
        if dragged || caught {
            self.fly(
                velocity.map(|value| value * Throw::PER_SECOND),
                time,
                outbox,
            );
        } else {
            let kept = [0, 1].map(|axis| self.inside(axis, self.position[axis]));
            self.shift(kept, outbox);
            self.emit(outbox, DragSignal::Settled(kept));
        }
    }

    fn fly(&mut self, velocity: [f64; 2], time: Option<f64>, outbox: &mut Vec<DragEvent>) {
        let open = self.axis.open();
        for axis in 0..2 {
            let range = self.range(axis);
            let from = self.position[axis];
            if open[axis] {
                self.throw.launch(
                    &mut self.rides[axis],
                    from,
                    velocity[axis],
                    &self.rails[axis],
                    self.rubber,
                    range,
                );
            } else {
                self.rides[axis].animate.stop();
                self.rides[axis].target = self.inside(axis, from);
            }
        }
        self.clock.mark(time);
        let target = [0, 1].map(|axis| self.rides[axis].target);
        self.mark(target, outbox);
        let rest = [0, 1].map(|axis| {
            if self.rides[axis].animate.is_running() {
                self.position[axis]
            } else {
                target[axis]
            }
        });
        self.shift(rest, outbox);
        if !self.flying() {
            self.emit(outbox, DragSignal::Settled(self.position));
        }
    }

    fn coast(&mut self, time: f64, outbox: &mut Vec<DragEvent>) {
        if self.paused || self.hold.is_some() || !self.flying() {
            return;
        }
        let seconds = self.clock.elapsed(time) / Throw::PER_SECOND;
        let next = [0, 1].map(|axis| {
            self.rides[axis]
                .advance(seconds)
                .unwrap_or(self.position[axis])
        });
        self.shift(next, outbox);
        if !self.flying() {
            self.emit(outbox, DragSignal::Settled(self.position));
        }
    }

    fn halt(&mut self, outbox: &mut Vec<DragEvent>) {
        let held = self.hold.take().is_some();
        let busy = held || self.flying();
        self.land();
        self.dragging = false;
        self.caught = false;
        let kept = [0, 1].map(|axis| self.inside(axis, self.position[axis]));
        let moved = kept != self.position;
        self.shift(kept, outbox);
        if held {
            self.emit(outbox, DragSignal::Released { velocity: [0.0; 2] });
        }
        if busy || moved {
            self.emit(outbox, DragSignal::Settled(kept));
        }
    }

    fn set(&mut self, at: [Option<f64>; 2], outbox: &mut Vec<DragEvent>) {
        let pulled = self
            .hold
            .filter(|_| self.dragging)
            .map_or([false; 2], |hold| hold.open);
        let flying = self.flying();
        let next = [0, 1].map(|axis| match at[axis] {
            Some(value) if !pulled[axis] => self.inside(axis, value),
            Some(_) | None => self.position[axis],
        });
        let moved = [0, 1].map(|axis| match (at[axis], self.hold) {
            (Some(value), Some(hold)) if pulled[axis] => self.inside(axis, value) - hold.raw(axis),
            _ => 0.0,
        });
        for (axis, value) in at.into_iter().enumerate() {
            if value.is_some() {
                self.rides[axis].animate.stop();
                self.rides[axis].target = next[axis];
            }
        }
        self.shift(next, outbox);
        if self.dragging {
            self.carried(moved, outbox);
        } else {
            let snapped = self.nearest();
            self.mark(snapped, outbox);
        }
        if let Some(hold) = self.hold.as_mut() {
            if !self.dragging {
                hold.origin = self.position;
            }
            self.tracker.reset();
            self.tracker.push(hold.time, self.position);
        }
        if flying && !self.flying() {
            self.emit(outbox, DragSignal::Settled(self.position));
        }
    }

    fn stop(&mut self, outbox: &mut Vec<DragEvent>) {
        if !self.flying() {
            return;
        }
        self.rest(outbox);
        let snapped = self.nearest();
        self.mark(snapped, outbox);
        self.emit(outbox, DragSignal::Settled(self.position));
    }

    fn rest(&mut self, outbox: &mut Vec<DragEvent>) {
        self.land();
        let kept = [0, 1].map(|axis| self.inside(axis, self.position[axis]));
        self.shift(kept, outbox);
    }

    fn reset(&mut self, outbox: &mut Vec<DragEvent>) {
        let held = self.hold.take().is_some();
        self.land();
        self.dragging = false;
        self.caught = false;
        self.tracker.reset();
        let start = [0, 1].map(|axis| self.inside(axis, self.start[axis]));
        self.shift(start, outbox);
        let snapped = self.nearest();
        self.mark(snapped, outbox);
        if held {
            self.emit(outbox, DragSignal::Released { velocity: [0.0; 2] });
        }
        self.emit(outbox, DragSignal::Settled(start));
    }

    fn in_view(&mut self, view: DragBounds, outbox: &mut Vec<DragEvent>) {
        if self.hold.is_some() {
            return;
        }
        let flying = self.flying();
        self.rest(outbox);
        let open = self.axis.open();
        let mut target = self.position;
        for axis in 0..2 {
            let from = self.position[axis];
            let (low, high) = self.range(axis);
            let (floor, ceiling) = (view.min[axis].max(low), view.max[axis].min(high));
            let inside = Maths::clamp(floor, from, ceiling);
            if !open[axis] || floor > ceiling || inside == from {
                continue;
            }
            let aim = [inside, floor, ceiling, floor + (ceiling - floor) / 2.0]
                .map(|at| self.notch(axis, at))
                .into_iter()
                .filter(|at| (floor..=ceiling).contains(at))
                .min_by(|a, b| (a - from).abs().total_cmp(&(b - from).abs()))
                .unwrap_or(inside);
            target[axis] = aim;
            let ride = &mut self.rides[axis];
            ride.floor = from.min(aim);
            ride.ceiling = from.max(aim);
            ride.target = aim;
            ride.wall = None;
            ride.animate
                .fling(from, aim, 0.0, Motion::spring(self.throw.spring));
        }
        let snapped = [0, 1].map(|axis| self.notch(axis, target[axis]));
        self.mark(snapped, outbox);
        let rest = [0, 1].map(|axis| {
            if self.rides[axis].animate.is_running() {
                self.position[axis]
            } else {
                target[axis]
            }
        });
        self.shift(rest, outbox);
        if flying && !self.flying() {
            self.emit(outbox, DragSignal::Settled(self.position));
        }
    }

    fn rebound(&mut self, bounds: Option<DragBounds>, outbox: &mut Vec<DragEvent>) {
        self.bounds = bounds;
        if self.dragging {
            self.place(outbox);
        } else if self.hold.is_none() && self.flying() {
            let velocity = [0, 1].map(|axis| self.rides[axis].animate.velocity());
            self.fly(velocity, self.clock.last(), outbox);
        } else if self.hold.is_none() {
            self.halt(outbox);
            let nearest = self.nearest();
            if nearest != self.position && self.rails.iter().any(Rail::active) {
                self.fly([0.0; 2], self.clock.last(), outbox);
            } else {
                self.mark(nearest, outbox);
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Drags {
    drags: Slots<Drag>,
    outbox: Vec<DragEvent>,
    gap: Gap,
    asked: [f64; 2],
    owed: [f64; 2],
}

impl Drags {
    pub const LIMIT: usize = 256;
    const OWED_MOST: f64 = 1.0;

    pub const fn new() -> Self {
        Self {
            drags: Slots::new(Self::LIMIT),
            outbox: Vec::new(),
            gap: Gap::new(),
            asked: [0.0; 2],
            owed: [0.0; 2],
        }
    }

    pub(crate) fn dispatch(&mut self, command: DragCommand<'_>) -> Reply {
        match command {
            DragCommand::Add(spec) => self.add(spec),
            DragCommand::Bounds(handle, bounds) => self.with(handle, |drag, outbox| {
                drag.rebound(bounds, outbox);
                Reply::NONE
            }),
            DragCommand::Down(handle, contact) => {
                self.with(handle, |drag, outbox| drag.down(contact, outbox))
            }
            DragCommand::Move(handle, contact, path) => self.with(handle, |drag, outbox| {
                drag.drag(contact, path, true, outbox)
            }),
            DragCommand::Up(handle, contact) => {
                self.with(handle, |drag, outbox| drag.up(contact, outbox))
            }
            DragCommand::Cancel(handle) => self.with(handle, |drag, outbox| {
                let time = drag.hold.map(|hold| hold.time);
                drag.release([0.0, 0.0], time, outbox);
                Reply::NONE
            }),
            DragCommand::Enable(handle, enabled) => self.with(handle, |drag, outbox| {
                drag.enabled = enabled;
                if !enabled {
                    drag.halt(outbox);
                }
                Reply::NONE
            }),
            DragCommand::Set(handle, at) => self.with(handle, |drag, outbox| {
                drag.set(at, outbox);
                Reply::NONE
            }),
            DragCommand::Stop(handle) => self.with(handle, |drag, outbox| {
                drag.stop(outbox);
                Reply::NONE
            }),
            DragCommand::Reset(handle) => self.with(handle, |drag, outbox| {
                drag.reset(outbox);
                Reply::NONE
            }),
            DragCommand::InView(handle, view) => self.with(handle, |drag, outbox| {
                drag.in_view(view, outbox);
                Reply::NONE
            }),
            DragCommand::Remove(handle) => match self.drags.remove(handle) {
                Some(_) => Reply::NONE,
                None => Reply::UNKNOWN,
            },
        }
    }

    fn add(&mut self, spec: &DragSpec<'_>) -> Reply {
        let mut drag = Drag {
            id: Handle::from_raw(0),
            axis: spec.axis,
            bounds: spec.bounds,
            rubber: spec.rubber,
            rails: spec.snap.map(Rail::copy),
            group: spec.group,
            start: spec.start,
            position: spec.start,
            snapped: spec.start,
            hold: None,
            throw: spec.throw,
            edge: spec.edge,
            tracker: Tracker::default(),
            modifier: spec.modifier,
            rides: [Ride::default(); 2],
            clock: Gap::new(),
            dragging: false,
            caught: false,
            enabled: true,
            paused: false,
        };
        drag.start = [0, 1].map(|axis| drag.inside(axis, spec.start[axis]));
        drag.position = drag.start;
        drag.snapped = drag.nearest();
        let Some(handle) = self.drags.insert(drag) else {
            return Reply::REJECTED;
        };
        if let Some(drag) = self.drags.at_mut(handle.index() as usize) {
            drag.id = handle;
        }
        Reply::created(handle.raw())
    }

    fn with(
        &mut self,
        handle: Handle,
        action: impl FnOnce(&mut Drag, &mut Vec<DragEvent>) -> Reply,
    ) -> Reply {
        let Some(index) = self.drags.slot(handle) else {
            return Reply::UNKNOWN;
        };
        match self.drags.at_mut(index) {
            Some(drag) => action(drag, &mut self.outbox),
            None => Reply::UNKNOWN,
        }
    }

    pub(crate) fn pause(&mut self, group: u32, paused: bool) {
        for index in 0..self.drags.span() {
            if let Some(drag) = self.drags.at_mut(index)
                && drag.group == group
            {
                drag.paused = paused;
                if paused {
                    drag.release([0.0, 0.0], None, &mut self.outbox);
                }
                drag.clock.mark(None);
            }
        }
    }

    pub(crate) fn discard(&mut self, group: u32, revert: bool) {
        for index in 0..self.drags.span() {
            let Some(drag) = self.drags.at_mut(index) else {
                continue;
            };
            if drag.group != group {
                continue;
            }
            if revert {
                drag.land();
                let start = drag.start;
                drag.shift(start, &mut self.outbox);
            }
            if let Some(handle) = self.drags.handle(index) {
                self.drags.remove(handle);
            }
        }
    }

    pub(crate) fn frame(&mut self, time: f64) -> [f64; 2] {
        let seconds = self.gap.elapsed(time) * 0.001;
        let mut push = [0.0; 2];
        for index in 0..self.drags.span() {
            if let Some(drag) = self.drags.at_mut(index) {
                drag.coast(time, &mut self.outbox);
                let speed = drag.edge_scroll();
                push = [push[0] + speed[0] * seconds, push[1] + speed[1] * seconds];
            }
        }
        self.asked = [0, 1].map(|axis| {
            if push[axis] == 0.0 {
                0.0
            } else {
                push[axis] + self.owed[axis]
            }
        });
        self.asked
    }

    pub(crate) fn carry(&mut self, moved: [f64; 2]) {
        self.owed = [0, 1].map(|axis| {
            Maths::clamp(
                -Self::OWED_MOST,
                self.asked[axis] - moved[axis],
                Self::OWED_MOST,
            )
        });
        if moved == [0.0, 0.0] {
            return;
        }
        for index in 0..self.drags.span() {
            if let Some(drag) = self.drags.at_mut(index)
                && drag.edge_scroll() != [0.0, 0.0]
            {
                drag.carried(moved, &mut self.outbox);
            }
        }
    }

    pub(crate) fn needs_frame(&self) -> bool {
        (0..self.drags.span()).any(|index| self.drags.peek(index).is_some_and(Drag::pending))
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&Drag> {
        self.drags.get(handle)
    }

    pub(crate) fn capacity(&self) -> usize {
        self.outbox.capacity()
    }

    pub(crate) fn drain(&mut self) -> Drain<'_, DragEvent> {
        self.outbox.drain(..)
    }

    pub(crate) fn spill(&mut self, spill: &mut Spill) {
        spill.trim(&mut self.outbox);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Configuration of a gesture recognizer, passed to `RecognizerCommand::Add`.
pub struct RecognizerSpec {
    /// Hold time in milliseconds before a still press becomes a long press.
    pub press_ms: f64,
    /// Maximum time in milliseconds between two taps for a double tap.
    pub double_ms: f64,
    /// Minimum travel in pixels for a swipe.
    pub swipe_distance: f64,
    /// Minimum release speed in pixels per millisecond for a swipe.
    pub swipe_speed: f64,
    /// Group id used to pause or discard several recognizers together.
    pub group: u32,
}

impl Default for RecognizerSpec {
    fn default() -> Self {
        Self {
            press_ms: 500.0,
            double_ms: 300.0,
            swipe_distance: 40.0,
            swipe_speed: 0.3,
            group: 0,
        }
    }
}

impl RecognizerSpec {
    /// Largest accepted `press_ms` or `double_ms` in milliseconds.
    pub const LONGEST_MS: f64 = 60_000.0;

    fn valid(&self) -> bool {
        self.press_ms > 0.0
            && self.press_ms <= Self::LONGEST_MS
            && (0.0..=Self::LONGEST_MS).contains(&self.double_ms)
            && self.swipe_distance > 0.0
            && Contact::within(self.swipe_distance)
            && self.swipe_speed >= 0.0
            && self.swipe_speed <= Throw::FASTEST
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Command addressed to the gesture recognizers.
pub enum RecognizerCommand {
    /// Creates a recognizer from a spec.
    Add(RecognizerSpec),
    /// A pointer was pressed.
    Down(Handle, Contact),
    /// A pointer moved.
    Move(Handle, Contact),
    /// A pointer was released.
    Up(Handle, Contact),
    /// Aborts the gesture in progress.
    Cancel(Handle),
    /// Removes a recognizer.
    Remove(Handle),
}

impl RecognizerCommand {
    /// Command name in the form `gesture.verb`.
    pub fn name(&self) -> &'static str {
        match self {
            RecognizerCommand::Add(_) => "gesture.add",
            RecognizerCommand::Down(..) => "gesture.down",
            RecognizerCommand::Move(..) => "gesture.move",
            RecognizerCommand::Up(..) => "gesture.up",
            RecognizerCommand::Cancel(_) => "gesture.cancel",
            RecognizerCommand::Remove(_) => "gesture.remove",
        }
    }

    /// Whether all numbers in the command are valid and within `Contact::REACH`.
    pub fn finite(&self) -> bool {
        match self {
            RecognizerCommand::Add(spec) => spec.valid(),
            RecognizerCommand::Down(_, contact)
            | RecognizerCommand::Move(_, contact)
            | RecognizerCommand::Up(_, contact) => contact.valid(),
            RecognizerCommand::Cancel(_) | RecognizerCommand::Remove(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Direction of a swipe.
pub enum Heading {
    /// Toward negative x.
    Left,
    /// Toward positive x.
    Right,
    /// Toward negative y.
    Up,
    /// Toward positive y.
    Down,
}

impl Heading {
    fn along(axis: usize, way: f64) -> Heading {
        match (axis, way < 0.0) {
            (0, true) => Heading::Left,
            (0, false) => Heading::Right,
            (_, true) => Heading::Up,
            (_, false) => Heading::Down,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Gesture reported by a recognizer.
pub enum RecognizerSignal {
    /// Short press without drifting; carries the press position `[x, y]` in pixels.
    Tap([f64; 2]),
    /// Second tap close to the first within the double tap time; carries `[x, y]` in pixels.
    DoubleTap([f64; 2]),
    /// Press held still past the long press time; carries the press position `[x, y]` in pixels.
    LongPress([f64; 2]),
    /// Fast release after enough travel along one axis; `velocity` is `[x, y]` in pixels per millisecond.
    Swipe {
        /// Dominant direction of the swipe.
        heading: Heading,
        /// Velocity `[x, y]` in pixels per millisecond.
        velocity: [f64; 2],
    },
    /// Two-finger distance change: `scale` is current over initial finger distance, `center` the midpoint in pixels.
    Pinch {
        /// Current finger distance divided by the initial one.
        scale: f64,
        /// Midpoint between the two fingers in pixels.
        center: [f64; 2],
    },
    /// Two-finger rotation: `degrees` accumulated since the second finger landed, `center` the midpoint in pixels.
    Turn {
        /// Rotation since the second finger landed, in degrees.
        degrees: f64,
        /// Midpoint between the two fingers in pixels.
        center: [f64; 2],
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// A recognizer signal tagged with the recognizer that emitted it.
pub struct RecognizerEvent {
    /// Recognizer that emitted the signal.
    pub recognizer: Handle,
    /// The gesture itself.
    pub signal: RecognizerSignal,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    contact: Contact,
    press: Contact,
}

impl Finger {
    fn strays(&self) -> bool {
        let [x, y] = self.contact.point();
        let [left, top] = self.press.point();
        Maths::length(x - left, y - top) > self.press.kind.slop()
    }
}

#[derive(Clone, Copy, Debug)]
struct Duo {
    span: f64,
    bearing: f64,
    scale: f64,
    degrees: f64,
}

impl Duo {
    const NARROWEST: f64 = 8.0;

    fn measure(fingers: &[Option<Finger>; 2]) -> Option<(f64, f64, [f64; 2])> {
        let [Some(first), Some(second)] = fingers else {
            return None;
        };
        let [left, top] = first.contact.point();
        let [right, bottom] = second.contact.point();
        let (across, down) = (right - left, bottom - top);
        let span = Maths::length(across, down);
        (span >= Self::NARROWEST).then(|| {
            (
                span,
                Maths::angle(down, across).to_degrees(),
                [left + across / 2.0, top + down / 2.0],
            )
        })
    }

    fn new((span, bearing, _): (f64, f64, [f64; 2])) -> Self {
        Self {
            span,
            bearing,
            scale: 1.0,
            degrees: 0.0,
        }
    }

    fn follow(
        &mut self,
        (span, bearing, center): (f64, f64, [f64; 2]),
    ) -> [Option<RecognizerSignal>; 2] {
        let scale = span / self.span;
        let turned = Maths::wrap(bearing - self.bearing, -180.0, 180.0);
        self.bearing = bearing;
        let pinch = (scale != self.scale).then_some(RecognizerSignal::Pinch { scale, center });
        self.scale = scale;
        let turn = (turned != 0.0).then(|| {
            self.degrees += turned;
            RecognizerSignal::Turn {
                degrees: self.degrees,
                center,
            }
        });
        [pinch, turn]
    }
}

#[derive(Debug)]
/// Recognizes tap, double tap, long press, swipe, pinch and turn from contacts.
pub struct Recognizer {
    id: Handle,
    spec: RecognizerSpec,
    fingers: [Option<Finger>; 2],
    duo: Option<Duo>,
    tracker: Tracker,
    tapped: Option<(f64, [f64; 2])>,
    time: f64,
    strayed: bool,
    spoiled: bool,
    held: bool,
    paused: bool,
}

impl Recognizer {
    /// Maximum distance in pixels between two taps for a double tap.
    pub const DOUBLE_REACH: f64 = 24.0;

    fn new(spec: RecognizerSpec) -> Self {
        Self {
            id: Handle::from_raw(0),
            spec,
            fingers: [None; 2],
            duo: None,
            tracker: Tracker::default(),
            tapped: None,
            time: 0.0,
            strayed: false,
            spoiled: false,
            held: false,
            paused: false,
        }
    }

    /// Number of fingers currently down (0..=2).
    pub fn fingers(&self) -> usize {
        self.fingers.iter().flatten().count()
    }

    /// Current pinch scale (1.0 at the start), or `None` without two fingers.
    pub fn scale(&self) -> Option<f64> {
        self.duo.map(|duo| duo.scale)
    }

    /// Accumulated rotation in degrees, or `None` without two fingers.
    pub fn degrees(&self) -> Option<f64> {
        self.duo.map(|duo| duo.degrees)
    }

    fn pending(&self) -> bool {
        !self.paused && !self.strayed && !self.spoiled && !self.held && self.fingers() == 1
    }

    fn emit(&self, signal: RecognizerSignal, outbox: &mut Vec<RecognizerEvent>) {
        outbox.push(RecognizerEvent {
            recognizer: self.id,
            signal,
        });
    }

    fn seat(&self, pointer: u32) -> Option<usize> {
        self.fingers
            .iter()
            .position(|finger| finger.is_some_and(|finger| finger.contact.pointer == pointer))
    }

    fn press(&mut self, time: f64, outbox: &mut Vec<RecognizerEvent>) {
        if !self.pending() {
            return;
        }
        let Some(finger) = self.fingers.iter().flatten().next() else {
            return;
        };
        if time - finger.press.time < self.spec.press_ms {
            return;
        }
        self.held = true;
        self.tapped = None;
        self.emit(RecognizerSignal::LongPress(finger.press.point()), outbox);
    }

    fn down(&mut self, contact: Contact) -> Reply {
        let count = self.fingers();
        if self.paused || contact.time < self.time || self.seat(contact.pointer).is_some() {
            return Reply::REJECTED;
        }
        let Some(free) = self.fingers.iter().position(Option::is_none) else {
            return Reply::REJECTED;
        };
        self.time = contact.time;
        self.fingers[free] = Some(Finger {
            contact,
            press: contact,
        });
        if count == 0 {
            self.strayed = false;
            self.spoiled = false;
            self.held = false;
            self.tracker.reset();
            self.tracker.push(contact.time, contact.point());
        } else {
            self.spoiled = true;
            self.tapped = None;
            self.duo = Duo::measure(&self.fingers).map(Duo::new);
        }
        Reply::NONE
    }

    fn follow(&mut self, contact: Contact, outbox: &mut Vec<RecognizerEvent>) -> Reply {
        if self.fingers() == 0 {
            return Reply::NONE;
        }
        let Some(seat) = self.seat(contact.pointer) else {
            return Reply::REJECTED;
        };
        if contact.time < self.time {
            return Reply::REJECTED;
        }
        self.time = contact.time;
        self.press(contact.time, outbox);
        let Some(finger) = self.fingers[seat].as_mut() else {
            return Reply::REJECTED;
        };
        let moved = finger.contact.point() != contact.point();
        finger.contact = contact;
        if !self.spoiled {
            self.strayed |= finger.strays();
            if moved {
                self.tracker.push(contact.time, contact.point());
            }
            return Reply::NONE;
        }
        let Some(found) = Duo::measure(&self.fingers) else {
            return Reply::NONE;
        };
        match self.duo.as_mut() {
            Some(duo) => {
                for signal in duo.follow(found).into_iter().flatten() {
                    outbox.push(RecognizerEvent {
                        recognizer: self.id,
                        signal,
                    });
                }
            }
            None => self.duo = Some(Duo::new(found)),
        }
        Reply::PREVENT
    }

    fn up(&mut self, contact: Contact, outbox: &mut Vec<RecognizerEvent>) -> Reply {
        if self.seat(contact.pointer).is_none() {
            return Reply::REJECTED;
        }
        let contact = Contact {
            time: contact.time.max(self.time),
            ..contact
        };
        let reply = self.follow(contact, outbox);
        if reply == Reply::REJECTED {
            return reply;
        }
        let Some(finger) = self
            .seat(contact.pointer)
            .and_then(|seat| self.fingers[seat].take())
        else {
            return Reply::REJECTED;
        };
        self.duo = None;
        if !self.spoiled && !self.held {
            if self.strayed {
                self.tapped = None;
                self.swipe(finger, outbox);
            } else {
                self.tap(finger.press.point(), contact.time, outbox);
            }
        }
        reply
    }

    fn tap(&mut self, at: [f64; 2], time: f64, outbox: &mut Vec<RecognizerEvent>) {
        let second = self.tapped.is_some_and(|(then, there)| {
            time - then <= self.spec.double_ms
                && Maths::length(at[0] - there[0], at[1] - there[1]) <= Self::DOUBLE_REACH
        });
        if second {
            self.tapped = None;
            self.emit(RecognizerSignal::DoubleTap(at), outbox);
        } else {
            self.tapped = Some((time, at));
            self.emit(RecognizerSignal::Tap(at), outbox);
        }
    }

    fn swipe(&mut self, finger: Finger, outbox: &mut Vec<RecognizerEvent>) {
        let [x, y] = finger.contact.point();
        let [left, top] = finger.press.point();
        let way = [x - left, y - top];
        let axis = usize::from(way[1].abs() > way[0].abs());
        let velocity = self.tracker.velocity(finger.contact.time);
        let along = velocity[axis] * Maths::sign(way[axis]);
        if way[axis].abs() >= self.spec.swipe_distance
            && along > 0.0
            && along >= self.spec.swipe_speed
        {
            self.emit(
                RecognizerSignal::Swipe {
                    heading: Heading::along(axis, way[axis]),
                    velocity,
                },
                outbox,
            );
        }
    }

    fn cancel(&mut self) {
        self.fingers = [None; 2];
        self.duo = None;
        self.tapped = None;
    }
}

#[derive(Debug)]
pub(crate) struct Recognizers {
    recognizers: Slots<Recognizer>,
    outbox: Vec<RecognizerEvent>,
}

impl Recognizers {
    pub const LIMIT: usize = 256;

    pub const fn new() -> Self {
        Self {
            recognizers: Slots::new(Self::LIMIT),
            outbox: Vec::new(),
        }
    }

    pub(crate) fn dispatch(&mut self, command: RecognizerCommand) -> Reply {
        match command {
            RecognizerCommand::Add(spec) => self.add(spec),
            RecognizerCommand::Down(handle, contact) => {
                self.with(handle, |recognizer, _| recognizer.down(contact))
            }
            RecognizerCommand::Move(handle, contact) => self.with(handle, |recognizer, outbox| {
                recognizer.follow(contact, outbox)
            }),
            RecognizerCommand::Up(handle, contact) => {
                self.with(handle, |recognizer, outbox| recognizer.up(contact, outbox))
            }
            RecognizerCommand::Cancel(handle) => self.with(handle, |recognizer, _| {
                recognizer.cancel();
                Reply::NONE
            }),
            RecognizerCommand::Remove(handle) => match self.recognizers.remove(handle) {
                Some(_) => Reply::NONE,
                None => Reply::UNKNOWN,
            },
        }
    }

    fn add(&mut self, spec: RecognizerSpec) -> Reply {
        let Some(handle) = self.recognizers.insert(Recognizer::new(spec)) else {
            return Reply::REJECTED;
        };
        if let Some(index) = self.recognizers.slot(handle)
            && let Some(recognizer) = self.recognizers.at_mut(index)
        {
            recognizer.id = handle;
        }
        Reply::created(handle.raw())
    }

    fn with(
        &mut self,
        handle: Handle,
        work: impl FnOnce(&mut Recognizer, &mut Vec<RecognizerEvent>) -> Reply,
    ) -> Reply {
        let Some(index) = self.recognizers.slot(handle) else {
            return Reply::UNKNOWN;
        };
        match self.recognizers.at_mut(index) {
            Some(recognizer) => work(recognizer, &mut self.outbox),
            None => Reply::UNKNOWN,
        }
    }

    pub(crate) fn pause(&mut self, group: u32, paused: bool) {
        for index in 0..self.recognizers.span() {
            if let Some(recognizer) = self.recognizers.at_mut(index)
                && recognizer.spec.group == group
            {
                recognizer.paused = paused;
                recognizer.cancel();
            }
        }
    }

    pub(crate) fn discard(&mut self, group: u32) {
        for index in 0..self.recognizers.span() {
            if self
                .recognizers
                .peek(index)
                .is_some_and(|recognizer| recognizer.spec.group == group)
                && let Some(handle) = self.recognizers.handle(index)
            {
                self.recognizers.remove(handle);
            }
        }
    }

    pub(crate) fn frame(&mut self, time: f64) {
        for index in 0..self.recognizers.span() {
            if let Some(recognizer) = self.recognizers.at_mut(index) {
                recognizer.press(time, &mut self.outbox);
            }
        }
    }

    pub(crate) fn needs_frame(&self) -> bool {
        (0..self.recognizers.span()).any(|index| {
            self.recognizers
                .peek(index)
                .is_some_and(Recognizer::pending)
        })
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&Recognizer> {
        self.recognizers.get(handle)
    }

    pub(crate) fn capacity(&self) -> usize {
        self.outbox.capacity()
    }

    pub(crate) fn drain(&mut self) -> Drain<'_, RecognizerEvent> {
        self.outbox.drain(..)
    }

    pub(crate) fn spill(&mut self, spill: &mut Spill) {
        spill.trim(&mut self.outbox);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Dimensions, Event, GroupCommand, Layer, Options, World};

    struct Hand {
        world: World,
    }

    impl Hand {
        fn new() -> Self {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 5000.0),
                0.0,
            )
            .expect("Welt");
            world.drain().for_each(drop);
            Self { world }
        }

        fn add(&mut self, spec: DragSpec<'_>) -> Handle {
            let reply = self.send(DragCommand::Add(&spec));
            reply.handle().expect("Zieh-Objekt")
        }

        fn boxed() -> DragSpec<'static> {
            DragSpec {
                bounds: Some(DragBounds::new([0.0, 0.0], [100.0, 200.0])),
                rubber: Rubber::new(0.5, 40.0).expect("Gummiband"),
                ..DragSpec::new([10.0, 20.0])
            }
        }

        fn send(&mut self, command: DragCommand<'_>) -> Reply {
            self.world.dispatch(command)
        }

        fn down(&mut self, drag: Handle, time: f64, x: f64, y: f64) -> Reply {
            self.send(DragCommand::Down(drag, Contact::new(1, time, x, y)))
        }

        fn to(&mut self, drag: Handle, time: f64, x: f64, y: f64) -> Reply {
            self.send(DragCommand::Move(drag, Contact::new(1, time, x, y), &[]))
        }

        fn rest(&mut self, drag: Handle, from: f64) -> usize {
            let mut now = from;
            for frames in 0..6000 {
                if self.drag(drag).phase() == DragPhase::Idle {
                    return frames;
                }
                now += 1000.0 / 60.0;
                self.world.dispatch(Command::Frame(now));
            }
            panic!("Fahrt endet nicht");
        }

        fn up(&mut self, drag: Handle, time: f64, x: f64, y: f64) -> Reply {
            self.send(DragCommand::Up(drag, Contact::new(1, time, x, y)))
        }

        fn drag(&self, drag: Handle) -> &Drag {
            self.world.drag(drag).expect("vorhanden")
        }

        fn at(&self, drag: Handle) -> [f64; 2] {
            self.drag(drag).position()
        }

        fn signals(&mut self) -> Vec<DragSignal> {
            self.world
                .drain()
                .filter_map(Event::drag)
                .map(|event| event.signal)
                .collect()
        }
    }

    struct Fling {
        released: f64,
        point: f64,
    }

    impl Hand {
        const FRAME: f64 = 1000.0 / 60.0;

        fn swipe(&mut self, drag: Handle, hz: f64, speed: f64, span: f64) -> Fling {
            let count = (span * hz / 1000.0).round() as u32;
            self.down(drag, 0.0, 0.0, 0.0);
            for sample in 1..=count {
                let time = f64::from(sample) * 1000.0 / hz;
                self.to(drag, time, speed * time, 0.0);
                self.world.dispatch(Command::Frame(time));
            }
            let released = f64::from(count) * 1000.0 / hz;
            self.up(drag, released, speed * released, 0.0);
            Fling {
                released,
                point: speed * released,
            }
        }

        fn flight(&mut self, drag: Handle, from: f64, hz: f64) -> Vec<f64> {
            let mut seen = vec![self.at(drag)[0]];
            for frame in 1..20_000 {
                if self.drag(drag).phase() != DragPhase::Flying {
                    return seen;
                }
                self.world
                    .dispatch(Command::Frame(from + f64::from(frame) * 1000.0 / hz));
                seen.push(self.at(drag)[0]);
            }
            panic!("Fahrt endet nicht");
        }

        fn released(&mut self) -> [f64; 2] {
            self.signals()
                .into_iter()
                .find_map(|signal| match signal {
                    DragSignal::Released { velocity } => Some(velocity),
                    _ => None,
                })
                .expect("losgelassen")
        }
    }

    fn sideways<'a>(bounds: Option<(f64, f64)>) -> DragSpec<'a> {
        DragSpec {
            axis: DragAxis::Horizontal,
            bounds: bounds.map(|(low, high)| DragBounds::new([low, 0.0], [high, 0.0])),
            rubber: Rubber::new(0.5, 60.0).expect("Gummiband"),
            ..DragSpec::new([0.0, 0.0])
        }
    }

    #[test]
    fn the_first_flight_step_continues_the_last_drag_step() {
        let grid = DragSnap::Grid {
            step: 100.0,
            origin: 0.0,
        };
        let brake = Throw {
            decay: Decay::Brake(3000.0),
            ..Throw::default()
        };
        for (name, spec) in [
            ("frei", sideways(None)),
            ("innen", sideways(Some((0.0, 5000.0)))),
            ("über die Grenze", sideways(Some((0.0, 450.0)))),
            (
                "Raster",
                DragSpec {
                    snap: [grid, DragSnap::Free],
                    ..sideways(None)
                },
            ),
            (
                "Bremsen",
                DragSpec {
                    throw: brake,
                    ..sideways(None)
                },
            ),
            (
                "Bremsen über die Grenze",
                DragSpec {
                    throw: brake,
                    ..sideways(Some((0.0, 450.0)))
                },
            ),
        ] {
            for speed in [1.5, -1.5] {
                let mut spec = spec;
                if speed < 0.0 {
                    spec.bounds = spec.bounds.map(|bounds| {
                        DragBounds::new([-bounds.max[0], 0.0], [-bounds.min[0], 0.0])
                    });
                }
                let mut hand = Hand::new();
                let drag = hand.add(spec);
                let fling = hand.swipe(drag, 60.0, speed, 250.0);
                let before = hand.at(drag)[0];
                assert!((before - fling.point).abs() < 1e-9);
                let carried = hand.released()[0];
                assert!((carried - speed).abs() < 1e-9, "{name}: {carried}");
                assert!(
                    (hand.drag(drag).velocity()[0] - speed).abs() < 1e-9,
                    "{name}: Tempo im Augenblick des Loslassens"
                );
                hand.world
                    .dispatch(Command::Frame(fling.released + Hand::FRAME));
                let step = hand.at(drag)[0] - before;
                let last = speed * Hand::FRAME;
                assert!(
                    ((step - last) / last).abs() <= 0.05,
                    "{name} {speed}: letzter Schritt {last}, erster Flug {step}"
                );
            }
        }
    }

    #[test]
    fn the_same_throw_lands_alike_at_every_rate() {
        let grid = DragSnap::Grid {
            step: 90.0,
            origin: 0.0,
        };
        for (name, spec) in [
            ("frei", sideways(None)),
            ("über die Grenze", sideways(Some((0.0, 600.0)))),
            (
                "Raster",
                DragSpec {
                    snap: [grid, DragSnap::Free],
                    ..sideways(None)
                },
            ),
        ] {
            let landings: Vec<f64> = [60.0, 120.0, 144.0]
                .into_iter()
                .map(|hz| {
                    let mut hand = Hand::new();
                    let drag = hand.add(spec);
                    let fling = hand.swipe(drag, hz, 1.5, 250.0);
                    let promised = hand.drag(drag).target()[0];
                    hand.flight(drag, fling.released, hz);
                    assert_eq!(hand.at(drag)[0], promised, "{name} {hz}: Endlage vorab");
                    promised
                })
                .collect();
            for landing in &landings {
                assert!(
                    (landing - landings[0]).abs() <= landings[0].abs() * 0.01,
                    "{name}: {landings:?}"
                );
            }
        }
        let mut hand = Hand::new();
        let drag = hand.add(sideways(None));
        hand.swipe(drag, 60.0, 1.5, 250.0);
        let expected = 375.0 + 1500.0 * 0.325;
        assert!((hand.drag(drag).target()[0] - expected).abs() < 1e-6);
    }

    #[test]
    fn a_resting_finger_and_a_cancel_do_not_throw() {
        let mut hand = Hand::new();
        let drag = hand.add(sideways(None));
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 16.0, 40.0, 0.0);
        hand.to(drag, 32.0, 80.0, 0.0);
        hand.signals();
        hand.up(drag, 200.0, 80.0, 0.0);
        assert_eq!(hand.released(), [0.0, 0.0]);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.at(drag), [80.0, 0.0]);
        hand.down(drag, 300.0, 0.0, 0.0);
        hand.to(drag, 316.0, 40.0, 0.0);
        hand.to(drag, 332.0, 80.0, 0.0);
        hand.signals();
        hand.send(DragCommand::Cancel(drag));
        assert_eq!(hand.released(), [0.0, 0.0]);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.at(drag), [160.0, 0.0]);
        hand.down(drag, 400.0, 0.0, 0.0);
        hand.to(drag, 416.0, 40.0, 0.0);
        hand.up(drag, 421.0, 40.0, 0.0);
        assert!(
            hand.released()[0] > 2.0,
            "das Loslassen am selben Ort bremst nicht"
        );
        assert_eq!(
            hand.send(DragCommand::Cancel(drag)),
            Reply::NONE,
            "im Flug wirkungslos"
        );
        assert_eq!(hand.drag(drag).phase(), DragPhase::Flying);
    }

    #[test]
    fn a_throw_past_the_end_springs_back_onto_it() {
        for (rubber, reach) in [
            (Rubber::new(0.5, 60.0).expect("Gummiband"), 60.0),
            (Rubber::HARD, 0.0),
        ] {
            for speed in [3.0, -3.0] {
                let mut hand = Hand::new();
                let drag = hand.add(DragSpec {
                    rubber,
                    ..sideways(Some((-400.0, 400.0)))
                });
                let fling = hand.swipe(drag, 60.0, speed, 100.0);
                let path = hand.flight(drag, fling.released, 60.0);
                let end = 400.0_f64.copysign(speed);
                assert_eq!(hand.at(drag)[0], end);
                let furthest = path.iter().map(|at| at.abs()).fold(0.0, f64::max);
                assert!(furthest <= 400.0 + reach, "{furthest}");
                assert_eq!(furthest > 400.5, reach > 0.0, "{furthest}");
                assert!(path.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 80.0));
            }
        }
        let mut hand = Hand::new();
        let drag = hand.add(sideways(Some((0.0, 100.0))));
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 180.0, 0.0);
        assert_eq!(hand.at(drag)[0], 140.0);
        hand.up(drag, 400.0, 180.0, 0.0);
        let path = hand.flight(drag, 400.0, 60.0);
        assert_eq!(hand.at(drag)[0], 100.0);
        assert!(path.iter().all(|at| (99.5..=140.0).contains(at)));
    }

    #[test]
    fn a_throw_lands_on_the_detent_next_to_its_projection() {
        let points = [0.0, 300.0, 620.0, 1000.0, 1600.0];
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [DragSnap::Points(&points), DragSnap::Free],
            ..sideways(None)
        });
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        assert_eq!(hand.drag(drag).target()[0], 1000.0);
        assert!(hand.signals().contains(&DragSignal::Snapped([1000.0, 0.0])));
        hand.flight(drag, fling.released, 60.0);
        assert_eq!(hand.at(drag)[0], 1000.0);
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [DragSnap::Points(&points), DragSnap::Free],
            ..sideways(None)
        });
        let fling = hand.swipe(drag, 60.0, 0.08, 100.0);
        assert_eq!(
            hand.drag(drag).target()[0],
            0.0,
            "kleiner Stoß kehrt zurück"
        );
        hand.flight(drag, fling.released, 60.0);
        assert_eq!(hand.at(drag)[0], 0.0);
    }

    #[test]
    fn a_grab_in_flight_does_not_jump() {
        for (high, frames) in [(5000.0, 5), (450.0, 14)] {
            let mut hand = Hand::new();
            let drag = hand.add(sideways(Some((0.0, high))));
            let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
            for frame in 1..=frames {
                hand.world.dispatch(Command::Frame(
                    fling.released + f64::from(frame) * Hand::FRAME,
                ));
            }
            let caught = hand.at(drag)[0];
            assert_eq!(hand.drag(drag).phase(), DragPhase::Flying);
            assert_eq!(caught > high + 0.5, high == 450.0, "{caught}");
            let time = fling.released + 500.0;
            hand.down(drag, time, 70.0, 0.0);
            assert_eq!(hand.at(drag)[0], caught);
            assert!(!hand.world.needs_frame());
            hand.to(drag, time + 10.0, 66.0, 0.0);
            let rubber = Rubber::new(0.5, 60.0).expect("Gummiband");
            let expected = rubber.stretch(rubber.relax(caught, 0.0, high) - 4.0, 0.0, high);
            assert!((hand.at(drag)[0] - expected).abs() < 1e-9);
        }
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [
                DragSnap::Grid {
                    step: 200.0,
                    origin: 0.0,
                },
                DragSnap::Free,
            ],
            ..sideways(None)
        });
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world
            .dispatch(Command::Frame(fling.released + Hand::FRAME));
        hand.down(drag, fling.released + 20.0, 0.0, 0.0);
        hand.up(drag, fling.released + 60.0, 0.0, 0.0);
        hand.flight(drag, fling.released + 60.0, 60.0);
        assert_eq!(
            hand.at(drag)[0],
            400.0,
            "ein Tippen in der Fahrt landet im Raster"
        );
    }

    #[test]
    fn an_inner_scroller_keeps_the_touch_until_its_edge() {
        let panel = |scroll_top| Layer {
            id: 9,
            bits: Layer::OVERFLOW_Y | Layer::OVERSCROLL_AUTO_Y,
            scroll_width: 300.0,
            scroll_height: 2000.0,
            client_width: 300.0,
            client_height: 500.0,
            scroll_left: 0.0,
            scroll_top,
        };
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec::new([0.0, 0.0]));
        let finger = |time, y| Contact::new(1, time, 0.0, y).touch();
        hand.send(DragCommand::Down(drag, finger(0.0, 0.0)));
        for (time, y) in [(16.0, 20.0), (32.0, 60.0)] {
            let path = [panel(100.0)];
            assert_eq!(
                hand.send(DragCommand::Move(drag, finger(time, y), &path)),
                Reply::NONE
            );
            assert_eq!(hand.drag(drag).phase(), DragPhase::Pressed);
            assert_eq!(hand.at(drag), [0.0, 0.0]);
        }
        let path = [panel(0.0)];
        assert_eq!(
            hand.send(DragCommand::Move(drag, finger(48.0, 90.0), &path)),
            Reply::PREVENT
        );
        assert_eq!(
            hand.at(drag),
            [0.0, 30.0],
            "ab dem letzten Punkt, ohne Sprung"
        );
        let path = [panel(100.0)];
        assert_eq!(
            hand.send(DragCommand::Move(drag, finger(64.0, 100.0), &path)),
            Reply::PREVENT,
            "ein begonnenes Ziehen bleibt"
        );
        hand.send(DragCommand::Cancel(drag));
        hand.down(drag, 100.0, 0.0, 0.0);
        assert_eq!(
            hand.send(DragCommand::Move(
                drag,
                Contact::new(1, 116.0, 0.0, 40.0),
                &path
            )),
            Reply::PREVENT,
            "die Maus gibt nicht ab"
        );
        let many = vec![panel(0.0); DragCommand::PATH_LIMIT + 1];
        let broken = [Layer {
            scroll_top: f64::NAN,
            ..panel(0.0)
        }];
        for path in [&many[..], &broken[..]] {
            assert_eq!(
                hand.send(DragCommand::Move(
                    drag,
                    Contact::new(1, 130.0, 0.0, 50.0),
                    path
                )),
                Reply::REJECTED
            );
        }
    }

    #[test]
    fn edge_scrolling_is_offered_per_second_while_dragging() {
        let edge = DragEdge {
            min: [0.0, 0.0],
            max: [400.0, 800.0],
            zone: 20.0,
            speed: 600.0,
        };
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            edge: Some(edge),
            ..DragSpec::new([0.0, 0.0])
        });
        hand.down(drag, 0.0, 398.0, 400.0);
        assert_eq!(hand.drag(drag).edge_scroll(), [0.0, 0.0], "nur beim Ziehen");
        for (x, y, expected) in [
            (390.0, 400.0, [300.0, 0.0]),
            (900.0, 790.0, [600.0, 300.0]),
            (5.0, 2.0, [-450.0, -540.0]),
            (-70.0, 400.0, [-600.0, 0.0]),
            (200.0, 400.0, [0.0, 0.0]),
        ] {
            hand.to(drag, 10.0, x, y);
            let found = hand.drag(drag).edge_scroll();
            assert!(
                (found[0] - expected[0]).abs() < 1e-9 && (found[1] - expected[1]).abs() < 1e-9,
                "{x} {y}: {found:?}"
            );
            assert_eq!(hand.world.needs_frame(), expected != [0.0, 0.0]);
        }
        hand.to(drag, 20.0, 400.0, 400.0);
        hand.up(drag, 500.0, 400.0, 400.0);
        assert_eq!(hand.drag(drag).edge_scroll(), [0.0, 0.0]);
        let flat = hand.add(DragSpec {
            axis: DragAxis::Horizontal,
            edge: Some(edge),
            ..DragSpec::new([0.0, 0.0])
        });
        hand.down(flat, 600.0, 200.0, 400.0);
        hand.to(flat, 610.0, 400.0, 800.0);
        assert_eq!(hand.drag(flat).edge_scroll(), [600.0, 0.0]);
        for bad in [
            DragEdge { zone: 0.0, ..edge },
            DragEdge {
                zone: f64::NAN,
                ..edge
            },
            DragEdge {
                speed: -1.0,
                ..edge
            },
            DragEdge { speed: 2e6, ..edge },
            DragEdge {
                min: [500.0, 0.0],
                ..edge
            },
        ] {
            let spec = DragSpec {
                edge: Some(bad),
                ..DragSpec::new([0.0, 0.0])
            };
            assert_eq!(
                hand.send(DragCommand::Add(&spec)),
                Reply::REJECTED,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn throw_speed_follows_multiplier_and_limits_like_the_reference() {
        let released = |throw: Throw| {
            let mut hand = Hand::new();
            let drag = hand.add(DragSpec {
                throw,
                ..sideways(Some((0.0, 5000.0)))
            });
            hand.swipe(drag, 60.0, 1.5, 250.0);
            hand.signals()
                .into_iter()
                .find_map(|signal| match signal {
                    DragSignal::Released { velocity } => Some(velocity[0]),
                    _ => None,
                })
                .expect("losgelassen")
        };
        let plain = released(Throw::default());
        assert!((plain - 1.5).abs() < 0.05, "{plain}");
        let doubled = released(Throw {
            multiplier: 2.0,
            ..Throw::default()
        });
        assert!((doubled - 2.0 * plain).abs() < 1e-9, "{doubled}");
        let lifted = released(Throw {
            slowest: 4.0,
            ..Throw::default()
        });
        assert_eq!(lifted, 4.0);
        let capped = released(Throw {
            multiplier: 100.0,
            ..Throw::default()
        });
        assert_eq!(capped, Throw::default().fastest);
        let mut hand = Hand::new();
        for throw in [
            Throw {
                slowest: 30.0,
                ..Throw::default()
            },
            Throw {
                multiplier: -1.0,
                ..Throw::default()
            },
            Throw {
                multiplier: f64::NAN,
                ..Throw::default()
            },
        ] {
            let spec = DragSpec {
                throw,
                ..DragSpec::default()
            };
            assert_eq!(hand.send(DragCommand::Add(&spec)), Reply::REJECTED);
        }
    }

    #[test]
    fn a_drag_modifier_shapes_only_the_reported_position() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            modifier: Some(|value| (value / 10.0).round() * 10.0),
            ..sideways(Some((0.0, 5000.0)))
        });
        hand.swipe(drag, 60.0, 1.37, 250.0);
        let moves: Vec<f64> = hand
            .signals()
            .into_iter()
            .filter_map(|signal| match signal {
                DragSignal::Moved(at) => Some(at[0]),
                _ => None,
            })
            .collect();
        assert!(!moves.is_empty());
        assert!(moves.iter().all(|value| value % 10.0 == 0.0), "{moves:?}");
        assert!(hand.at(drag)[0] % 10.0 != 0.0, "{:?}", hand.at(drag));
    }

    #[test]
    fn set_under_a_stretched_rubber_and_in_view_report_true_places() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 50.0, 50.0);
        hand.to(drag, 16.0, 100.0, 50.0);
        hand.to(drag, 32.0, 200.0, 50.0);
        assert!(hand.at(drag)[0] > 100.0, "{:?}", hand.at(drag));
        hand.send(DragCommand::Set(drag, [Some(100.0), None]));
        assert_eq!(hand.at(drag)[0], 100.0);
        hand.send(DragCommand::Set(drag, [Some(-500.0), None]));
        assert_eq!(hand.at(drag)[0], 0.0);

        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            axis: DragAxis::Horizontal,
            ..sideways(Some((0.0, 5000.0)))
        });
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(Command::Frame(fling.released + 16.0));
        hand.signals();
        let x = hand.at(drag)[0];
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([x - 10.0, -1e4], [x + 10.0, 1e4]),
        ));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.signals(), [DragSignal::Settled(hand.at(drag))]);

        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [
                DragSnap::Grid {
                    step: 100.0,
                    origin: 0.0,
                },
                DragSnap::Free,
            ],
            ..sideways(None)
        });
        hand.signals();
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([20.0, -1e4], [60.0, 1e4]),
        ));
        hand.flight(drag, 0.0, 60.0);
        assert_eq!(hand.at(drag)[0], 20.0);
        assert_eq!(hand.drag(drag).snapped()[0], 0.0, "nächster Rasterpunkt");
    }

    #[test]
    fn reset_and_in_view_never_leave_a_drag_outside_its_bounds() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        let moved = DragBounds::new([200.0, 300.0], [250.0, 400.0]);
        hand.send(DragCommand::Bounds(drag, Some(moved)));
        hand.flight(drag, 0.0, 60.0);
        hand.send(DragCommand::Reset(drag));
        assert_eq!(
            hand.at(drag),
            [200.0, 300.0],
            "Start in die neuen Grenzen geholt"
        );

        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 16.0, 150.0, 0.0);
        hand.to(drag, 32.0, 300.0, 0.0);
        hand.up(drag, 48.0, 300.0, 0.0);
        hand.world.dispatch(Command::Frame(64.0));
        assert!(hand.at(drag)[0] > 100.0, "{:?}", hand.at(drag));
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([1000.0, 1000.0], [2000.0, 2000.0]),
        ));
        assert!(hand.at(drag)[0] <= 100.0, "{:?}", hand.at(drag));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
    }

    #[test]
    fn drag_commands_keep_signals_bounds_and_speed_honest() {
        let mut hand = Hand::new();
        let drag = hand.add(sideways(Some((0.0, 5000.0))));
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(Command::Frame(fling.released + 16.0));
        let before = hand.at(drag);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Flying);
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([-1e4, -1e4], [1e4, 1e4]),
        ));
        assert_eq!(hand.at(drag), before, "kein Sprung aufs Flugziel");
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);

        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(Command::Frame(fling.released + 16.0));
        hand.signals();
        hand.send(DragCommand::Set(drag, [Some(300.0), None]));
        assert_eq!(
            hand.signals(),
            [
                DragSignal::Moved([300.0, 0.0]),
                DragSignal::Settled([300.0, 0.0])
            ]
        );

        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(Command::Frame(fling.released + 16.0));
        hand.signals();
        hand.send(DragCommand::Reset(drag));
        let signals = hand.signals();
        assert_eq!(signals.last(), Some(&DragSignal::Settled([0.0, 0.0])));
        assert_eq!(
            signals
                .iter()
                .filter(|signal| matches!(signal, DragSignal::Settled(_)))
                .count(),
            1,
            "{signals:?}"
        );

        hand.send(DragCommand::Set(drag, [Some(9000.0), None]));
        assert_eq!(hand.at(drag)[0], 5000.0, "in die Grenzen geklemmt");

        let mut hand = Hand::new();
        let drag = hand.add(sideways(Some((0.0, 5000.0))));
        hand.down(drag, 0.0, 0.0, 0.0);
        for step in 1..=10 {
            let time = f64::from(step) * 16.0;
            hand.to(drag, time, 3.0 * f64::from(step), 0.0);
        }
        hand.send(DragCommand::Set(drag, [Some(500.0), None]));
        hand.to(drag, 176.0, 33.0, 0.0);
        hand.signals();
        hand.up(drag, 192.0, 36.0, 0.0);
        let thrown = hand
            .signals()
            .into_iter()
            .find_map(|signal| match signal {
                DragSignal::Released { velocity } => Some(velocity[0]),
                _ => None,
            })
            .expect("losgelassen");
        assert!(
            thrown.abs() < 0.5,
            "Setzen zählt nicht als Schwung: {thrown}"
        );

        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [
                DragSnap::Grid {
                    step: 100.0,
                    origin: 0.0,
                },
                DragSnap::Free,
            ],
            ..sideways(None)
        });
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([30.0, -1e4], [170.0, 1e4]),
        ));
        assert_eq!(
            hand.drag(drag).target()[0],
            100.0,
            "Rasterpunkt in der Sicht"
        );
    }

    #[test]
    fn set_stop_reset_and_in_view_place_a_drag_on_command() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.signals();
        hand.send(DragCommand::Set(drag, [Some(70.0), None]));
        assert_eq!(hand.at(drag), [70.0, 20.0]);
        assert_eq!(hand.signals(), [DragSignal::Moved([70.0, 20.0])]);
        assert_eq!(
            hand.send(DragCommand::Set(drag, [Some(f64::NAN), None])),
            Reply::REJECTED
        );
        hand.send(DragCommand::Reset(drag));
        assert_eq!(hand.at(drag), [10.0, 20.0]);
        let view = DragBounds::new([50.0, 0.0], [80.0, 200.0]);
        hand.send(DragCommand::InView(drag, view));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Flying);
        assert_eq!(hand.drag(drag).target(), [50.0, 20.0]);
        hand.flight(drag, 0.0, 60.0);
        assert_eq!(hand.at(drag), [50.0, 20.0]);
        hand.send(DragCommand::InView(drag, view));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle, "schon sichtbar");
        hand.send(DragCommand::InView(
            drag,
            DragBounds::new([90.0, 0.0], [95.0, 200.0]),
        ));
        hand.world.dispatch(Command::Frame(2000.0));
        hand.world.dispatch(Command::Frame(2016.0));
        let midway = hand.at(drag);
        hand.signals();
        hand.send(DragCommand::Stop(drag));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.signals(), [DragSignal::Settled(midway)]);
        hand.world.dispatch(Command::Frame(2100.0));
        assert_eq!(hand.at(drag), midway, "angehalten bleibt stehen");
        hand.send(DragCommand::Stop(drag));
        assert!(hand.signals().is_empty(), "zweites Stop meldet nichts");
    }

    #[test]
    fn flights_survive_gaps_new_bounds_pause_and_disable() {
        let spec = DragSpec {
            group: 2,
            ..sideways(Some((0.0, 5000.0)))
        };
        let mut hand = Hand::new();
        let drag = hand.add(spec);
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        let start = fling.released;
        hand.world.dispatch(Command::Frame(start + 1e9));
        let leap = hand.at(drag)[0] - fling.point;
        assert!(
            leap > 0.0 && leap <= 1.5 * 34.0,
            "eine Lücke zählt höchstens 34 ms: {leap}"
        );
        let held = hand.at(drag);
        hand.world.dispatch(Command::Frame(0.0));
        assert_eq!(hand.at(drag), held, "rückwärts laufende Zeit bewegt nichts");
        assert_eq!(
            hand.world.dispatch(Command::Frame(f64::NAN)),
            Reply::REJECTED
        );
        hand.world.dispatch(GroupCommand::Pause(2));
        assert!(!hand.world.needs_frame());
        hand.world.dispatch(Command::Frame(500.0));
        assert_eq!(hand.at(drag), held);
        assert_eq!(hand.down(drag, 500.0, 0.0, 0.0), Reply::REJECTED);
        hand.world.dispatch(GroupCommand::Resume(2));
        hand.world.dispatch(Command::Frame(9000.0));
        assert_eq!(hand.at(drag), held, "nach der Pause kein Sprung");
        hand.world.dispatch(Command::Frame(9016.0));
        assert!(hand.at(drag)[0] > held[0]);
        let speed = hand.drag(drag).velocity()[0];
        let narrow = DragBounds::new([0.0, 0.0], [600.0, 0.0]);
        hand.send(DragCommand::Bounds(drag, Some(narrow)));
        assert!((hand.drag(drag).velocity()[0] - speed).abs() < 1e-9);
        assert_eq!(hand.drag(drag).target()[0], 600.0);
        hand.flight(drag, 9016.0, 60.0);
        assert_eq!(hand.at(drag)[0], 600.0);
        let mut hand = Hand::new();
        let drag = hand.add(spec);
        let fling = hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(Command::Frame(fling.released + 16.0));
        let held = hand.at(drag);
        hand.signals();
        hand.send(DragCommand::Enable(drag, false));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.signals(), [DragSignal::Settled(held)]);
        assert!(!hand.world.needs_frame());
        hand.send(DragCommand::Enable(drag, true));
        hand.swipe(drag, 60.0, 1.5, 250.0);
        hand.world.dispatch(GroupCommand::Revert(2));
        assert!(hand.signals().contains(&DragSignal::Moved([0.0, 0.0])));
        assert!(!hand.world.needs_frame());
    }

    #[test]
    fn new_bounds_in_flight_never_exceed_the_fastest_throw() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            throw: Throw {
                fastest: 0.0,
                decay: Decay::Exponential(1e12),
                ..Throw::default()
            },
            ..sideways(Some((0.0, 100.0)))
        });
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 220.0, 0.0);
        hand.up(drag, 500.0, 220.0, 0.0);
        hand.world.dispatch(Command::Frame(516.0));
        assert!(hand.drag(drag).velocity()[0] < 0.0);
        let moved = DragBounds::new([0.0, 0.0], [90.0, 0.0]);
        hand.send(DragCommand::Bounds(drag, Some(moved)));
        let path = hand.flight(drag, 516.0, 60.0);
        assert_eq!(hand.at(drag)[0], 90.0);
        assert!(
            path.iter().all(|at| (89.0..=160.0).contains(at)),
            "{path:?}"
        );
    }

    #[test]
    fn unusable_throws_are_rejected() {
        let mut hand = Hand::new();
        for throw in [
            Throw {
                fastest: -1.0,
                ..Throw::default()
            },
            Throw {
                fastest: f64::NAN,
                ..Throw::default()
            },
            Throw {
                fastest: Throw::FASTEST + 1.0,
                ..Throw::default()
            },
            Throw {
                decay: Decay::Exponential(0.0),
                ..Throw::default()
            },
            Throw {
                decay: Decay::Exponential(1e12),
                ..Throw::default()
            },
            Throw {
                decay: Decay::Brake(1e-300),
                ..Throw::default()
            },
        ] {
            let spec = DragSpec {
                throw,
                ..DragSpec::new([0.0, 0.0])
            };
            assert_eq!(
                hand.send(DragCommand::Add(&spec)),
                Reply::REJECTED,
                "{throw:?}"
            );
        }
        let drag = hand.add(DragSpec {
            throw: Throw {
                fastest: 0.0,
                ..Throw::default()
            },
            ..sideways(None)
        });
        hand.swipe(drag, 60.0, 1.5, 250.0);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        let drag = hand.add(sideways(None));
        hand.signals();
        hand.swipe(drag, 60.0, 500.0, 100.0);
        assert_eq!(hand.released(), [20.0, 0.0], "höchstes Tempo");
    }

    #[test]
    fn a_drag_starts_only_beyond_its_slop() {
        for (kind, slop) in [(ContactKind::Mouse, 3.0), (ContactKind::Touch, 7.0)] {
            let mut hand = Hand::new();
            let drag = hand.add(DragSpec::new([0.0, 0.0]));
            let contact = |time, x| Contact {
                kind,
                ..Contact::new(1, time, x, 0.0)
            };
            hand.send(DragCommand::Down(drag, contact(0.0, 50.0)));
            assert_eq!(hand.drag(drag).phase(), DragPhase::Pressed);
            assert_eq!(
                hand.send(DragCommand::Move(drag, contact(1.0, 50.0 + slop), &[])),
                Reply::NONE
            );
            assert_eq!(hand.at(drag), [0.0, 0.0]);
            assert_eq!(
                hand.send(DragCommand::Move(drag, contact(2.0, 50.5 + slop), &[])),
                Reply::PREVENT
            );
            assert_eq!(hand.drag(drag).phase(), DragPhase::Dragging);
            assert_eq!(hand.at(drag), [slop + 0.5, 0.0]);
            hand.send(DragCommand::Move(drag, contact(3.0, 51.0), &[]));
            assert_eq!(hand.at(drag), [1.0, 0.0], "einmal gezogen bleibt gezogen");
        }
    }

    #[test]
    fn a_tap_reports_and_moves_nothing() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [DragSnap::Points(&[0.0, 100.0]), DragSnap::Free],
            ..DragSpec::new([30.0, 0.0])
        });
        hand.down(drag, 0.0, 5.0, 5.0);
        hand.up(drag, 50.0, 6.0, 5.0);
        assert_eq!(
            hand.signals(),
            [
                DragSignal::Grabbed,
                DragSignal::Released {
                    velocity: [0.0, 0.0]
                },
                DragSignal::Settled([30.0, 0.0])
            ]
        );
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
    }

    #[test]
    fn axis_locks_hold_the_other_axis() {
        for (axis, to, expected) in [
            (DragAxis::Horizontal, [40.0, 90.0], [40.0, 0.0]),
            (DragAxis::Vertical, [40.0, 90.0], [0.0, 90.0]),
            (DragAxis::Both, [40.0, 90.0], [40.0, 90.0]),
            (DragAxis::Dominant, [40.0, 90.0], [0.0, 90.0]),
            (DragAxis::Dominant, [-60.0, 20.0], [-60.0, 0.0]),
        ] {
            let mut hand = Hand::new();
            let drag = hand.add(DragSpec {
                axis,
                ..DragSpec::new([0.0, 0.0])
            });
            hand.down(drag, 0.0, 0.0, 0.0);
            hand.to(drag, 10.0, to[0], to[1]);
            assert_eq!(hand.at(drag), expected, "{axis:?}");
        }
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            axis: DragAxis::Horizontal,
            ..DragSpec::new([0.0, 0.0])
        });
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 0.0, 500.0);
        assert_eq!(
            hand.drag(drag).phase(),
            DragPhase::Pressed,
            "die gesperrte Achse startet kein Ziehen"
        );
    }

    #[test]
    fn rubber_holds_the_bounds_and_release_returns() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 150.0, -40.0);
        assert_eq!(hand.at(drag), [130.0, -10.0]);
        hand.to(drag, 20.0, 9000.0, -9000.0);
        assert_eq!(hand.at(drag), [140.0, -40.0]);
        assert_eq!(hand.drag(drag).progress(), [1.0, 0.0]);
        hand.up(drag, 500.0, 9000.0, -9000.0);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Flying);
        assert!(hand.world.needs_frame());
        hand.rest(drag, 500.0);
        assert!(!hand.world.needs_frame());
        assert_eq!(hand.at(drag), [100.0, 0.0]);
        assert_eq!(
            hand.signals().last(),
            Some(&DragSignal::Settled([100.0, 0.0]))
        );
    }

    #[test]
    fn progress_runs_between_the_bounds_and_equal_bounds_give_zero() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        assert_eq!(hand.drag(drag).progress(), [0.1, 0.1]);
        let flat = DragBounds::new([5.0, 0.0], [5.0, 10.0]);
        hand.send(DragCommand::Bounds(drag, Some(flat)));
        assert_eq!(hand.at(drag), [5.0, 10.0]);
        assert_eq!(hand.drag(drag).progress(), [0.0, 1.0]);
        hand.send(DragCommand::Bounds(drag, None));
        assert_eq!(hand.drag(drag).progress(), [0.0, 0.0]);
    }

    #[test]
    fn new_bounds_apply_to_a_running_drag_at_once() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 60.0, 0.0);
        assert_eq!(hand.at(drag), [70.0, 20.0]);
        let narrow = DragBounds::new([0.0, 0.0], [50.0, 200.0]);
        hand.send(DragCommand::Bounds(drag, Some(narrow)));
        assert_eq!(hand.at(drag), [60.0, 20.0]);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Dragging);
    }

    #[test]
    fn bounds_changed_under_a_still_finger_hold_on_release() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        let far = DragBounds::new([50.0, 60.0], [90.0, 90.0]);
        hand.send(DragCommand::Bounds(drag, Some(far)));
        hand.up(drag, 5.0, 0.0, 0.0);
        assert_eq!(hand.at(drag), [50.0, 60.0]);
    }

    #[test]
    fn rails_are_announced_while_dragging_and_taken_on_release() {
        let points = [300.0, 0.0, 100.0];
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            snap: [
                DragSnap::Points(&points),
                DragSnap::Grid {
                    step: 50.0,
                    origin: 10.0,
                },
            ],
            ..DragSpec::new([0.0, 10.0])
        });
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 40.0, 10.0);
        assert_eq!(hand.at(drag), [40.0, 20.0]);
        assert_eq!(hand.drag(drag).snapped(), [0.0, 10.0]);
        hand.signals();
        hand.to(drag, 20.0, 220.0, 70.0);
        assert!(hand.signals().contains(&DragSignal::Snapped([300.0, 60.0])));
        hand.to(drag, 30.0, 190.0, 70.0);
        hand.up(drag, 500.0, 190.0, 70.0);
        hand.rest(drag, 500.0);
        assert_eq!(hand.at(drag), [100.0, 60.0]);
        let tight = hand.add(DragSpec {
            bounds: Some(DragBounds::new([0.0, 0.0], [70.0, 0.0])),
            snap: [DragSnap::Points(&points), DragSnap::Free],
            ..DragSpec::new([0.0, 0.0])
        });
        hand.down(tight, 1000.0, 0.0, 0.0);
        hand.to(tight, 1010.0, 60.0, 0.0);
        hand.up(tight, 1500.0, 60.0, 0.0);
        hand.rest(tight, 1500.0);
        assert_eq!(hand.at(tight), [70.0, 0.0], "Punkt außerhalb klemmt");
    }

    #[test]
    fn new_bounds_at_rest_land_on_a_rail_and_announce_it() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec {
            bounds: Some(DragBounds::new([0.0, 0.0], [300.0, 0.0])),
            snap: [
                DragSnap::Grid {
                    step: 100.0,
                    origin: 0.0,
                },
                DragSnap::Free,
            ],
            ..DragSpec::new([200.0, 0.0])
        });
        hand.signals();
        let narrow = DragBounds::new([0.0, 0.0], [140.0, 0.0]);
        hand.send(DragCommand::Bounds(drag, Some(narrow)));
        hand.rest(drag, 1000.0);
        assert_eq!(hand.at(drag), [100.0, 0.0]);
        assert_eq!(hand.drag(drag).snapped(), [100.0, 0.0]);
        let signals = hand.signals();
        assert!(
            signals.contains(&DragSignal::Snapped([100.0, 0.0])),
            "{signals:?}"
        );
        assert_eq!(signals.last(), Some(&DragSignal::Settled([100.0, 0.0])));
        hand.send(DragCommand::Bounds(drag, Some(narrow)));
        assert!(hand.signals().is_empty());
    }

    #[test]
    fn disabling_a_held_drag_releases_it_like_a_cancel() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 16.0, 30.0, 0.0);
        hand.signals();
        hand.send(DragCommand::Enable(drag, false));
        let signals = hand.signals();
        assert_eq!(
            signals
                .iter()
                .filter(|signal| matches!(signal, DragSignal::Released { .. }))
                .count(),
            1,
            "{signals:?}"
        );
        assert!(signals.contains(&DragSignal::Released {
            velocity: [0.0, 0.0]
        }));
        hand.send(DragCommand::Enable(drag, true));
        hand.down(drag, 100.0, 0.0, 0.0);
        hand.up(drag, 110.0, 0.0, 0.0);
        hand.signals();
        hand.send(DragCommand::Enable(drag, false));
        assert!(
            !hand
                .signals()
                .iter()
                .any(|signal| matches!(signal, DragSignal::Released { .. })),
            "ohne Griff kein zweites Loslassen"
        );
    }

    #[test]
    fn disable_ends_every_phase_and_blocks_input() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 500.0, 0.0);
        hand.send(DragCommand::Enable(drag, false));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.at(drag), [100.0, 20.0]);
        assert_eq!(hand.to(drag, 20.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(hand.down(drag, 30.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(hand.at(drag), [100.0, 20.0]);
        hand.send(DragCommand::Enable(drag, true));
        assert_eq!(hand.down(drag, 40.0, 0.0, 0.0), Reply::NONE);
    }

    #[test]
    fn wrong_pointers_orders_and_times_are_rejected() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec::new([0.0, 0.0]));
        assert_eq!(hand.to(drag, 0.0, 1.0, 1.0), Reply::REJECTED);
        assert_eq!(hand.up(drag, 0.0, 1.0, 1.0), Reply::REJECTED);
        assert_eq!(hand.send(DragCommand::Cancel(drag)), Reply::NONE);
        assert_eq!(hand.down(drag, 100.0, 0.0, 0.0), Reply::NONE);
        assert_eq!(hand.down(drag, 101.0, 0.0, 0.0), Reply::REJECTED);
        let second = Contact::new(2, 102.0, 50.0, 0.0);
        for command in [
            DragCommand::Down(drag, second),
            DragCommand::Move(drag, second, &[]),
            DragCommand::Up(drag, second),
        ] {
            assert_eq!(hand.send(command), Reply::REJECTED);
        }
        assert_eq!(hand.to(drag, 99.0, 50.0, 0.0), Reply::REJECTED);
        assert_eq!(hand.at(drag), [0.0, 0.0]);
        assert_eq!(hand.drag(drag).phase(), DragPhase::Pressed);
        assert_eq!(hand.to(drag, 110.0, 50.0, 0.0), Reply::PREVENT);
    }

    #[test]
    fn broken_input_is_rejected_and_the_next_command_works() {
        let mut hand = Hand::new();
        let drag = hand.add(DragSpec::new([0.0, 0.0]));
        hand.down(drag, 0.0, 0.0, 0.0);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e13, -1e13] {
            assert_eq!(hand.to(drag, 1.0, bad, 0.0), Reply::REJECTED);
            assert_eq!(hand.to(drag, 1.0, 0.0, bad), Reply::REJECTED);
            assert_eq!(hand.to(drag, bad, 0.0, 0.0), Reply::REJECTED);
            assert_eq!(
                hand.send(DragCommand::Add(&DragSpec::new([bad, 0.0]))),
                Reply::REJECTED
            );
            let bounds = Some(DragBounds::new([0.0, 0.0], [bad, 1.0]));
            assert_eq!(
                hand.send(DragCommand::Bounds(drag, bounds)),
                Reply::REJECTED
            );
        }
        let reversed = Some(DragBounds::new([2.0, 0.0], [1.0, 1.0]));
        assert_eq!(
            hand.send(DragCommand::Bounds(drag, reversed)),
            Reply::REJECTED
        );
        let many = vec![1.0; DragSnap::LIMIT + 1];
        for snap in [
            DragSnap::Points(&[]),
            DragSnap::Points(&many),
            DragSnap::Points(&[f64::NAN]),
            DragSnap::Grid {
                step: 0.0,
                origin: 0.0,
            },
            DragSnap::Grid {
                step: -5.0,
                origin: 0.0,
            },
            DragSnap::Grid {
                step: 5.0,
                origin: f64::NAN,
            },
        ] {
            let spec = DragSpec {
                snap: [snap, DragSnap::Free],
                ..DragSpec::new([0.0, 0.0])
            };
            assert_eq!(
                hand.send(DragCommand::Add(&spec)),
                Reply::REJECTED,
                "{snap:?}"
            );
        }
        let full = &many[..DragSnap::LIMIT];
        hand.add(DragSpec {
            snap: [DragSnap::Points(full), DragSnap::Free],
            ..DragSpec::new([0.0, 0.0])
        });
        assert_eq!(hand.to(drag, 2.0, 10.0, 0.0), Reply::PREVENT);
        assert_eq!(hand.at(drag), [10.0, 0.0]);
    }

    #[test]
    fn handles_limits_and_removal() {
        let mut hand = Hand::new();
        let first = hand.add(DragSpec::new([0.0, 0.0]));
        let rest: Vec<Handle> = (1..Drags::LIMIT)
            .map(|_| hand.add(DragSpec::new([0.0, 0.0])))
            .collect();
        assert_eq!(
            hand.send(DragCommand::Add(&DragSpec::new([0.0, 0.0]))),
            Reply::REJECTED
        );
        assert_eq!(hand.send(DragCommand::Remove(first)), Reply::NONE);
        for command in [
            DragCommand::Remove(first),
            DragCommand::Cancel(first),
            DragCommand::Enable(first, true),
            DragCommand::Bounds(first, None),
            DragCommand::Down(first, Contact::new(1, 0.0, 0.0, 0.0)),
        ] {
            assert_eq!(hand.send(command), Reply::UNKNOWN);
        }
        let again = hand.add(DragSpec::new([0.0, 0.0]));
        assert_ne!(again, first);
        assert!(hand.world.drag(first).is_none());
        for drag in rest.into_iter().chain([again]) {
            assert_eq!(hand.send(DragCommand::Remove(drag)), Reply::NONE);
        }
    }

    #[test]
    fn groups_pause_revert_and_remove_drags() {
        let mut hand = Hand::new();
        let spec = DragSpec {
            group: 4,
            ..Hand::boxed()
        };
        let drag = hand.add(spec);
        let other = hand.add(Hand::boxed());
        hand.down(drag, 0.0, 0.0, 0.0);
        hand.to(drag, 10.0, 30.0, 0.0);
        hand.world.dispatch(GroupCommand::Pause(4));
        assert_eq!(hand.drag(drag).phase(), DragPhase::Idle);
        assert_eq!(hand.down(drag, 20.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(hand.down(other, 20.0, 0.0, 0.0), Reply::NONE);
        hand.world.dispatch(GroupCommand::Resume(4));
        assert_eq!(hand.down(drag, 30.0, 0.0, 0.0), Reply::NONE);
        hand.signals();
        hand.world.dispatch(GroupCommand::Revert(4));
        assert!(hand.signals().contains(&DragSignal::Moved([10.0, 20.0])));
        assert!(hand.world.drag(drag).is_none());
        assert!(hand.world.drag(other).is_some());
        let again = hand.add(spec);
        hand.world.dispatch(GroupCommand::Remove(4));
        assert!(hand.world.drag(again).is_none());
        hand.world.dispatch(Command::Frame(0.0));
    }

    struct Eye {
        world: World,
        id: Handle,
    }

    impl Eye {
        fn new(spec: RecognizerSpec) -> Self {
            let mut world = World::new(
                Options::default(),
                Dimensions::new(800.0, 1000.0, 800.0, 5000.0),
                0.0,
            )
            .expect("Welt");
            let id = world
                .dispatch(RecognizerCommand::Add(spec))
                .handle()
                .expect("Erkenner");
            Self { world, id }
        }

        fn signals(&mut self) -> Vec<RecognizerSignal> {
            self.world
                .drain()
                .filter_map(Event::recognizer)
                .map(|event| event.signal)
                .collect()
        }

        fn down(&mut self, pointer: u32, time: f64, x: f64, y: f64) -> Reply {
            let contact = Contact::new(pointer, time, x, y).touch();
            self.world
                .dispatch(RecognizerCommand::Down(self.id, contact))
        }

        fn to(&mut self, pointer: u32, time: f64, x: f64, y: f64) -> Reply {
            let contact = Contact::new(pointer, time, x, y).touch();
            self.world
                .dispatch(RecognizerCommand::Move(self.id, contact))
        }

        fn up(&mut self, pointer: u32, time: f64, x: f64, y: f64) -> Reply {
            let contact = Contact::new(pointer, time, x, y).touch();
            self.world.dispatch(RecognizerCommand::Up(self.id, contact))
        }

        fn tap(&mut self, time: f64, x: f64, y: f64) -> Vec<RecognizerSignal> {
            self.down(1, time, x, y);
            self.up(1, time + 60.0, x, y);
            self.signals()
        }
    }

    #[test]
    fn taps_pair_up_only_close_in_time_and_place() {
        use RecognizerSignal::{DoubleTap, Tap};
        let mut eye = Eye::new(RecognizerSpec::default());
        assert_eq!(eye.tap(0.0, 10.0, 10.0), [Tap([10.0, 10.0])]);
        assert_eq!(eye.tap(300.0, 20.0, 15.0), [DoubleTap([20.0, 15.0])]);
        assert_eq!(
            eye.tap(400.0, 20.0, 15.0),
            [Tap([20.0, 15.0])],
            "kein Dreifach"
        );
        assert_eq!(eye.tap(900.0, 20.0, 15.0), [Tap([20.0, 15.0])], "zu spät");
        assert_eq!(eye.tap(1000.0, 90.0, 15.0), [Tap([90.0, 15.0])], "zu weit");
        eye.down(1, 1100.0, 90.0, 15.0);
        eye.to(1, 1110.0, 95.0, 18.0);
        eye.up(1, 1120.0, 90.0, 15.0);
        assert_eq!(eye.signals(), [DoubleTap([90.0, 15.0])], "Zittern im Spiel");
    }

    #[test]
    fn a_still_finger_presses_long_once() {
        let mut eye = Eye::new(RecognizerSpec::default());
        eye.down(1, 1000.0, 5.0, 5.0);
        assert!(eye.world.needs_frame());
        eye.world.dispatch(Command::Frame(1499.0));
        assert!(eye.signals().is_empty());
        eye.world.dispatch(Command::Frame(1500.0));
        assert_eq!(eye.signals(), [RecognizerSignal::LongPress([5.0, 5.0])]);
        assert!(!eye.world.needs_frame());
        eye.world.dispatch(Command::Frame(2500.0));
        eye.up(1, 2600.0, 5.0, 5.0);
        assert!(
            eye.signals().is_empty(),
            "kein Tippen nach dem langen Druck"
        );
        eye.down(1, 3000.0, 5.0, 5.0);
        eye.up(1, 3700.0, 5.0, 5.0);
        assert_eq!(
            eye.signals(),
            [RecognizerSignal::LongPress([5.0, 5.0])],
            "auch ohne Bild"
        );
        eye.down(1, 4000.0, 5.0, 5.0);
        eye.to(1, 4100.0, 40.0, 5.0);
        assert!(!eye.world.needs_frame());
        eye.world.dispatch(Command::Frame(5000.0));
        eye.up(1, 5001.0, 40.0, 5.0);
        assert!(eye.signals().is_empty());
    }

    #[test]
    fn a_swipe_needs_distance_and_speed() {
        for (dx, dy, heading) in [
            (80.0, 10.0, Heading::Right),
            (-80.0, 10.0, Heading::Left),
            (10.0, 80.0, Heading::Down),
            (10.0, -80.0, Heading::Up),
        ] {
            let mut eye = Eye::new(RecognizerSpec::default());
            eye.down(1, 0.0, 200.0, 200.0);
            eye.to(1, 40.0, 200.0 + dx / 2.0, 200.0 + dy / 2.0);
            eye.up(1, 80.0, 200.0 + dx, 200.0 + dy);
            match eye.signals()[..] {
                [
                    RecognizerSignal::Swipe {
                        heading: found,
                        velocity,
                    },
                ] => {
                    assert_eq!(found, heading);
                    assert!((velocity[0] - dx / 80.0).abs() < 1e-9, "{velocity:?}");
                }
                ref other => panic!("{other:?}"),
            }
        }
        for (end, x) in [(2000.0, 280.0), (80.0, 230.0), (600.0, 280.0)] {
            let mut eye = Eye::new(RecognizerSpec::default());
            eye.down(1, 0.0, 200.0, 200.0);
            eye.to(1, 40.0, (200.0 + x) / 2.0, 200.0);
            eye.to(1, 60.0, x, 200.0);
            eye.up(1, end, x, 200.0);
            assert!(eye.signals().is_empty(), "{end} {x}");
        }
        let mut eye = Eye::new(RecognizerSpec::default());
        eye.down(1, 0.0, 200.0, 200.0);
        for step in 1..=20 {
            let time = f64::from(step) * 40.0;
            eye.to(1, time, 200.0 + time * 0.1, 200.0);
        }
        eye.up(1, 800.0, 280.0, 200.0);
        assert!(eye.signals().is_empty(), "gleichmäßig, aber zu langsam");
        let mut eye = Eye::new(RecognizerSpec::default());
        eye.down(1, 0.0, 200.0, 200.0);
        eye.to(1, 40.0, 400.0, 200.0);
        eye.to(1, 80.0, 300.0, 200.0);
        eye.to(1, 120.0, 260.0, 200.0);
        eye.up(1, 130.0, 255.0, 200.0);
        assert!(eye.signals().is_empty(), "zurückgezogen ist kein Wischen");
    }

    #[test]
    fn two_fingers_zoom_and_turn_and_never_tap() {
        let mut eye = Eye::new(RecognizerSpec::default());
        eye.down(1, 0.0, 100.0, 100.0);
        assert_eq!(eye.down(2, 10.0, 200.0, 100.0), Reply::NONE);
        assert_eq!(eye.down(3, 11.0, 0.0, 0.0), Reply::REJECTED);
        assert!(!eye.world.needs_frame());
        assert_eq!(eye.to(2, 20.0, 300.0, 100.0), Reply::PREVENT);
        assert_eq!(
            eye.signals(),
            [RecognizerSignal::Pinch {
                scale: 2.0,
                center: [200.0, 100.0]
            }]
        );
        eye.to(2, 30.0, 100.0, 300.0);
        match eye.signals()[..] {
            [RecognizerSignal::Turn { degrees, .. }] => assert!((degrees - 90.0).abs() < 1e-9),
            ref other => panic!("{other:?}"),
        }
        let mut turned = 90.0;
        for (step, (x, y)) in [
            (-100.0, 100.0),
            (100.0, -100.0),
            (300.0, 100.0),
            (100.0, 300.0),
        ]
        .into_iter()
        .enumerate()
        {
            eye.to(2, 40.0 + step as f64, x, y);
            turned += 90.0;
            let found = eye.world.recognizer(eye.id).and_then(Recognizer::degrees);
            assert!((found.expect("Paar") - turned).abs() < 1e-9, "{found:?}");
        }
        eye.to(2, 50.0, 101.0, 101.0);
        assert!(
            eye.world.recognizer(eye.id).and_then(Recognizer::scale) == Some(2.0),
            "zu nah beieinander ändert nichts"
        );
        eye.signals();
        eye.up(2, 60.0, 100.0, 300.0);
        eye.to(1, 70.0, 400.0, 100.0);
        eye.up(1, 80.0, 400.0, 100.0);
        assert!(
            eye.signals()
                .iter()
                .all(|signal| matches!(signal, RecognizerSignal::Pinch { .. })),
            "nach zwei Fingern weder Tippen noch Wischen"
        );
        assert_eq!(
            eye.tap(100.0, 1.0, 1.0),
            [RecognizerSignal::Tap([1.0, 1.0])]
        );
    }

    #[test]
    fn recognizers_reject_nonsense_and_obey_their_group() {
        let mut eye = Eye::new(RecognizerSpec {
            group: 4,
            ..RecognizerSpec::default()
        });
        let spec = RecognizerSpec::default();
        for bad in [
            RecognizerSpec {
                press_ms: 0.0,
                ..spec
            },
            RecognizerSpec {
                press_ms: f64::NAN,
                ..spec
            },
            RecognizerSpec {
                double_ms: -1.0,
                ..spec
            },
            RecognizerSpec {
                swipe_distance: 0.0,
                ..spec
            },
            RecognizerSpec {
                swipe_speed: f64::INFINITY,
                ..spec
            },
        ] {
            assert_eq!(
                eye.world.dispatch(RecognizerCommand::Add(bad)),
                Reply::REJECTED,
                "{bad:?}"
            );
        }
        assert_eq!(eye.to(1, 0.0, 0.0, 0.0), Reply::NONE, "Schweben ohne Druck");
        assert_eq!(eye.up(1, 0.0, 0.0, 0.0), Reply::REJECTED);
        eye.down(1, 100.0, 0.0, 0.0);
        assert_eq!(eye.down(1, 101.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(eye.to(2, 101.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(eye.to(1, 99.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(eye.to(1, 101.0, f64::NAN, 0.0), Reply::REJECTED);
        eye.world.dispatch(GroupCommand::Pause(4));
        assert!(!eye.world.needs_frame());
        assert_eq!(eye.down(1, 200.0, 0.0, 0.0), Reply::REJECTED);
        eye.world.dispatch(GroupCommand::Resume(4));
        eye.down(1, 300.0, 0.0, 0.0);
        eye.world.dispatch(RecognizerCommand::Cancel(eye.id));
        eye.world.dispatch(Command::Frame(2000.0));
        assert!(eye.signals().is_empty());
        eye.world.dispatch(GroupCommand::Remove(4));
        assert!(eye.world.recognizer(eye.id).is_none());
        assert_eq!(eye.down(1, 3000.0, 0.0, 0.0), Reply::UNKNOWN);
        let made = (0..Recognizers::LIMIT + 5)
            .filter(|_| eye.world.dispatch(RecognizerCommand::Add(spec)) != Reply::REJECTED)
            .count();
        assert_eq!(made, Recognizers::LIMIT);
    }

    #[test]
    fn an_early_stamped_release_still_lets_go() {
        let mut hand = Hand::new();
        let drag = hand.add(Hand::boxed());
        hand.down(drag, 100.0, 0.0, 0.0);
        hand.to(drag, 200.0, 30.0, 0.0);
        assert_ne!(hand.up(drag, 199.0, 30.0, 0.0), Reply::REJECTED);
        assert_ne!(hand.drag(drag).phase(), DragPhase::Dragging);
        hand.rest(drag, 200.0);
        assert_ne!(hand.down(drag, 5000.0, 0.0, 0.0), Reply::REJECTED);
        let mut eye = Eye::new(RecognizerSpec::default());
        eye.down(1, 100.0, 0.0, 0.0);
        eye.to(1, 200.0, 0.0, 0.0);
        assert_ne!(eye.up(1, 199.0, 0.0, 0.0), Reply::REJECTED);
        assert_eq!(
            eye.world.recognizer(eye.id).map(Recognizer::fingers),
            Some(0)
        );
        assert_ne!(eye.down(1, 300.0, 0.0, 0.0), Reply::REJECTED);
    }

    #[test]
    fn slow_edge_scrolling_still_arrives() {
        for (hz, depth) in [(60.0, 4.0), (120.0, 4.0), (120.0, 10.0), (144.0, 1.0)] {
            let mut hand = Hand::new();
            let drag = hand.add(DragSpec {
                edge: Some(DragEdge {
                    min: [0.0, 0.0],
                    max: [400.0, 800.0],
                    zone: 100.0,
                    speed: 600.0,
                }),
                ..DragSpec::new([0.0, 0.0])
            });
            hand.down(drag, 0.0, 200.0, 400.0);
            hand.to(drag, 10.0, 200.0, 700.0 + depth);
            let speed = hand.drag(drag).edge_scroll()[1];
            let mut now = 10.0;
            hand.world.dispatch(Command::Frame(now));
            for _ in 0..(hz as usize) {
                now += 1000.0 / hz;
                hand.world.dispatch(Command::Frame(now));
            }
            let moved = hand.world.root().animated();
            assert!(
                (moved - speed).abs() <= 1.0,
                "{hz} Hz, {speed} px/s: {moved} px nach einer Sekunde"
            );
        }
    }
}
