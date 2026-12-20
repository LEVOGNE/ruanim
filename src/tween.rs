//! Time-driven motion: clips, timelines, staggers and followers.
//! Builds on the foundation and is the only source of motion over time.

use crate::base::{
    Animate, Cue, Detents, Easing, Handle, Invalid, Json, Lanes, Maths, Motion, Random, Reply,
    Shape, Slots, Spill, Throttle, Ticks,
};
use std::ops::Range;

/// Element from which a stagger measures distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    /// Distance counts from the first element.
    First,
    /// Distance counts from the last element.
    Last,
    /// Distance counts from the middle element, `(total - 1) / 2`.
    Center,
    /// Distance counts from this (possibly fractional) element index.
    Index(f64),
    /// Distance counts from a grid point given as 0..1 fractions of columns and rows.
    Point(f64, f64),
    /// Each element gets a pseudo-random distance derived from this seed.
    Random(u32),
}

/// Single axis along which a grid stagger measures signed distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Course {
    /// Distance follows the column axis only.
    Columns,
    /// Distance follows the row axis only.
    Rows,
}

/// Per-element value spread, such as a delay in milliseconds growing with distance from an origin.
#[derive(Clone, Copy, Debug)]
pub struct Stagger {
    /// Value added per unit of distance (the start value when `until` is set).
    pub step: f64,
    /// End value of a range spread over the full reach; `None` means a fixed step.
    pub until: Option<f64>,
    /// Element from which distance is measured.
    pub origin: Origin,
    /// Inverts the spread so far elements get the smallest values.
    pub reversed: bool,
    /// Easing applied to the distance as a 0..1 fraction of the reach.
    pub easing: Option<Easing>,
    /// Grid size as `(columns, rows)`; both must be above zero.
    pub grid: Option<(u32, u32)>,
    /// Restricts grid distance to one axis.
    pub course: Option<Course>,
    /// Constant offset added to every value.
    pub start: f64,
    /// Random amplitude `[at origin, at far end]` blended over the distance.
    pub jitter: Option<[f64; 2]>,
    /// Seed of the jitter random sequence.
    pub seed: u32,
    /// Function applied to each final value.
    pub modifier: Option<fn(f64) -> f64>,
}

impl Stagger {
    /// Creates a stagger adding `step` per unit of distance, with all other options at defaults.
    pub const fn step(step: f64) -> Self {
        Self {
            step,
            until: None,
            origin: Origin::First,
            reversed: false,
            easing: None,
            grid: None,
            course: None,
            start: 0.0,
            jitter: None,
            seed: 0,
            modifier: None,
        }
    }

    /// Creates a stagger spreading values from `from` (nearest element) to `to` (farthest element).
    pub const fn range(from: f64, to: f64) -> Self {
        let mut stagger = Self::step(from);
        stagger.until = Some(to);
        stagger
    }

    /// Sets the origin of the distance measurement.
    pub const fn from(mut self, origin: Origin) -> Self {
        self.origin = origin;
        self
    }

    /// Inverts the spread so far elements get the smallest values.
    pub const fn reversed(mut self) -> Self {
        self.reversed = true;
        self
    }

    /// Eases the distance as a fraction of the reach.
    pub const fn eased(mut self, easing: Easing) -> Self {
        self.easing = Some(easing);
        self
    }

    /// Lays the elements out on a grid of `columns` by `rows`.
    pub const fn grid(mut self, columns: u32, rows: u32) -> Self {
        self.grid = Some((columns, rows));
        self
    }

    /// Measures grid distance along one axis only.
    pub const fn along(mut self, course: Course) -> Self {
        self.course = Some(course);
        self
    }

    /// Adds a constant offset to every value.
    pub const fn starting(mut self, start: f64) -> Self {
        self.start = start;
        self
    }

    /// Adds seeded random jitter, scaled from `start` at the origin to `end` at the far end.
    pub const fn jittered(mut self, start: f64, end: f64) -> Self {
        self.jitter = Some([start, end]);
        self
    }

    /// Sets the seed of the jitter sequence.
    pub const fn seeded(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// Sets a function applied to each final value.
    pub const fn modified(mut self, modifier: fn(f64) -> f64) -> Self {
        self.modifier = Some(modifier);
        self
    }

    fn finite(&self) -> bool {
        let origin = match self.origin {
            Origin::Index(index) => index.is_finite(),
            Origin::Point(x, y) => x.is_finite() && y.is_finite(),
            Origin::First | Origin::Last | Origin::Center | Origin::Random(_) => true,
        };
        origin
            && self.step.is_finite()
            && self.start.is_finite()
            && self.until.is_none_or(f64::is_finite)
            && self
                .jitter
                .is_none_or(|jitter| jitter.iter().all(|value| value.is_finite()))
            && self.easing.is_none_or(Easing::standalone)
            && self
                .grid
                .is_none_or(|(columns, rows)| columns > 0 && rows > 0)
    }

    fn anchor(&self, total: f64) -> f64 {
        match self.origin {
            Origin::Index(index) => index,
            Origin::Center => (total - 1.0) / 2.0,
            Origin::Last => total - 1.0,
            Origin::First | Origin::Point(..) | Origin::Random(_) => 0.0,
        }
    }

    fn distance(&self, index: usize, total: usize) -> f64 {
        if let Origin::Random(seed) = self.origin {
            let seed = f64::from(seed) * 65_537.0 + index as f64;
            return Random::seeded(seed).unit() * total.saturating_sub(1) as f64;
        }
        let index = index as f64;
        let from = self.anchor(total as f64);
        let Some((columns, rows)) = self.grid else {
            return (from - index).abs();
        };
        let (columns, rows) = (f64::from(columns), f64::from(rows));
        let (x, y) = match self.origin {
            Origin::Point(x, y) => (x * (columns - 1.0), y * (rows - 1.0)),
            Origin::Center => ((columns - 1.0) / 2.0, (rows - 1.0) / 2.0),
            Origin::First | Origin::Last | Origin::Index(_) | Origin::Random(_) => {
                (from % columns, (from / columns).floor() % rows)
            }
        };
        let dx = x - index % columns;
        let dy = y - (index / columns).floor() % rows;
        match self.course {
            Some(Course::Columns) => -dx,
            Some(Course::Rows) => -dy,
            None => Maths::root(dx * dx + dy * dy),
        }
    }

    /// Largest distance over `total` elements; 0 when `total` is 0.
    pub fn reach(&self, total: usize) -> f64 {
        if total == 0 {
            return 0.0;
        }
        let mut reach = self.distance(0, total);
        for index in 1..total {
            let distance = self.distance(index, total);
            if distance > reach {
                reach = distance;
            }
        }
        reach
    }

    /// Value for element `index` of `total`, given the `reach` from `Stagger::reach`.
    pub fn at(&self, index: usize, total: usize, reach: f64) -> f64 {
        let shake = if self.jitter.is_some() {
            self.shake(index.min(total.saturating_sub(1)))
        } else {
            0.0
        };
        self.place(index, total, reach, shake)
    }

    fn place(&self, index: usize, total: usize, reach: f64, shake: f64) -> f64 {
        let mut value = self.distance(index.min(total.saturating_sub(1)), total);
        if let Some(easing) = self.easing
            && reach != 0.0
        {
            value = easing.apply(value / reach) * reach;
        }
        if self.reversed {
            value = if self.course.is_some() {
                -value
            } else {
                (reach - value).abs()
            };
        }
        let (spacing, offset) = match self.until {
            Some(until) => ((until - self.step) / reach, self.start + self.step),
            None => (self.step, self.start),
        };
        let step = spacing * Maths::fixed(value, 2);
        let step = if Maths::truthy(step) && step.is_finite() {
            step
        } else {
            0.0
        };
        let mut output = offset + step;
        if let Some([from, to]) = self.jitter {
            let progress = if reach != 0.0 { value / reach } else { 0.0 };
            output += shake * (from + (to - from) * progress);
        }
        let output = Maths::fixed(output, 7);
        Maths::shaped(output, self.modifier)
    }

    fn shakes(&self, total: usize) -> Vec<f64> {
        if self.jitter.is_none() {
            return Vec::new();
        }
        let mut random = Random::seeded(f64::from(self.seed));
        (0..total).map(|_| random.draw(-1.0, 1.0, 4)).collect()
    }

    fn shake(&self, index: usize) -> f64 {
        let mut random = Random::seeded(f64::from(self.seed));
        for _ in 0..index {
            random.draw(-1.0, 1.0, 4);
        }
        random.draw(-1.0, 1.0, 4)
    }
}

#[derive(Clone, Debug, Default)]
struct Spread {
    reach: f64,
    shakes: Vec<f64>,
}

/// Either one fixed number for every target or a stagger giving each target its own.
#[derive(Clone, Copy, Debug)]
pub enum Each {
    /// The same value for every target.
    Fixed(f64),
    /// A value per target computed by the stagger.
    Stagger(Stagger),
}

impl Each {
    fn finite(&self) -> bool {
        match self {
            Each::Fixed(value) => value.is_finite(),
            Each::Stagger(stagger) => stagger.finite(),
        }
    }

    fn spread(&self, total: usize) -> Spread {
        match self {
            Each::Fixed(_) => Spread::default(),
            Each::Stagger(stagger) => Spread {
                reach: stagger.reach(total),
                shakes: stagger.shakes(total),
            },
        }
    }

    fn at(&self, index: usize, total: usize, spread: &Spread) -> f64 {
        match self {
            Each::Fixed(value) => *value,
            Each::Stagger(stagger) => {
                let shake = spread
                    .shakes
                    .get(index.min(total.saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.0);
                stagger.place(index, total, spread.reach, shake)
            }
        }
    }
}

impl From<f64> for Each {
    fn from(value: f64) -> Self {
        Each::Fixed(value)
    }
}

impl From<Stagger> for Each {
    fn from(stagger: Stagger) -> Self {
        Each::Stagger(stagger)
    }
}

/// Target or start value of a key, absolute or relative to the current value.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    /// Absolute value.
    Value(Each),
    /// The value the lane holds when the key starts.
    Current,
    /// Current value plus the amount.
    Add(Each),
    /// Current value minus the amount.
    Sub(Each),
    /// Current value times the amount.
    Mul(Each),
}

impl Goal {
    fn each(&self) -> Option<&Each> {
        match self {
            Goal::Value(each) | Goal::Add(each) | Goal::Sub(each) | Goal::Mul(each) => Some(each),
            Goal::Current => None,
        }
    }

    fn finite(&self) -> bool {
        self.each().is_none_or(Each::finite)
    }

    fn spread(&self, total: usize) -> Spread {
        self.each()
            .map_or_else(Spread::default, |each| each.spread(total))
    }

    fn amount(&self, index: usize, total: usize, spread: &Spread) -> f64 {
        self.each()
            .map_or(0.0, |each| each.at(index, total, spread))
    }

    fn resolve(&self, base: f64, amount: f64) -> f64 {
        match self {
            Goal::Value(_) => amount,
            Goal::Current => base,
            Goal::Add(_) => base + amount,
            Goal::Sub(_) => base - amount,
            Goal::Mul(_) => base * amount,
        }
    }
}

impl From<f64> for Goal {
    fn from(value: f64) -> Self {
        Goal::Value(Each::Fixed(value))
    }
}

impl From<Stagger> for Goal {
    fn from(stagger: Stagger) -> Self {
        Goal::Value(Each::Stagger(stagger))
    }
}

/// One segment of a track: moves a value toward a goal.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    /// Value reached at the end of the key.
    pub to: Goal,
    /// Explicit start value; `None` starts from the previous value.
    pub from: Option<Goal>,
    /// Duration in milliseconds; `None` uses the track duration.
    pub duration: Option<Each>,
    /// Delay before the key in milliseconds; `None` means none.
    pub delay: Option<Each>,
    /// Easing of this key; `None` uses the track easing.
    pub easing: Option<Easing>,
}

impl Key {
    /// Creates a key moving to `goal`.
    pub fn to(goal: impl Into<Goal>) -> Self {
        Self {
            to: goal.into(),
            from: None,
            duration: None,
            delay: None,
            easing: None,
        }
    }

    /// Creates a key moving from `from` to `to`.
    pub fn between(from: impl Into<Goal>, to: impl Into<Goal>) -> Self {
        Self::to(to).from(from)
    }

    /// Sets the explicit start value.
    pub fn from(mut self, goal: impl Into<Goal>) -> Self {
        self.from = Some(goal.into());
        self
    }

    /// Sets the key duration in milliseconds.
    pub fn lasting(mut self, duration: impl Into<Each>) -> Self {
        self.duration = Some(duration.into());
        self
    }

    /// Sets the delay before the key in milliseconds.
    pub fn after(mut self, delay: impl Into<Each>) -> Self {
        self.delay = Some(delay.into());
        self
    }

    /// Sets the easing of this key.
    pub fn eased(mut self, easing: Easing) -> Self {
        self.easing = Some(easing);
        self
    }

    fn finite(&self) -> bool {
        self.to.finite()
            && self.from.is_none_or(|goal| goal.finite())
            && self.duration.is_none_or(|each| each.finite())
            && self.delay.is_none_or(|each| each.finite())
            && self.easing.is_none_or(Easing::standalone)
    }
}

/// Keyframe placed at a percentage of the total duration.
#[derive(Clone, Copy, Debug)]
pub struct Percent {
    /// Position as a percentage of the total duration; negative values are invalid.
    pub at: f64,
    /// Value reached at this position.
    pub to: Goal,
    /// Easing applied to the segment that follows this frame.
    pub easing: Option<Easing>,
}

impl Percent {
    /// Error returned by `Percent::keys` when a frame sits below 0 percent.
    pub const BELOW_ZERO: Invalid = Invalid("percent below zero");

    /// Creates a frame at `at` percent moving to `to`.
    pub fn new(at: f64, to: impl Into<Goal>) -> Self {
        Self {
            at,
            to: to.into(),
            easing: None,
        }
    }

    /// Sets the easing of the segment that follows this frame.
    pub fn eased(mut self, easing: Easing) -> Self {
        self.easing = Some(easing);
        self
    }

    /// Converts frames into keys spread over `total` milliseconds, sorted by position; `Err` if any frame is below 0 percent.
    pub fn keys(total: f64, frames: &[Percent]) -> Result<Vec<Key>, Invalid> {
        if frames.iter().any(|frame| frame.at < 0.0) {
            return Err(Self::BELOW_ZERO);
        }
        let mut sorted = frames.to_vec();
        sorted.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut keys: Vec<Key> = Vec::with_capacity(sorted.len());
        let mut spent = 0.0;
        let mut easing = None;
        for frame in sorted {
            let end = Maths::fixed(frame.at / 100.0 * total, 7);
            let mut key = Key::to(frame.to).lasting(end - spent);
            spent = end;
            if keys.len() == 1 {
                key.from = keys.first().map(|first| first.to);
            }
            key.easing = std::mem::replace(&mut easing, frame.easing);
            keys.push(key);
        }
        if keys
            .first()
            .is_some_and(|key| matches!(key.duration, Some(Each::Fixed(length)) if length == 0.0))
        {
            keys.remove(0);
        }
        Ok(keys)
    }
}

/// How a track combines its value with other tracks writing the same lane channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Composition {
    /// The most recently started track wins the channel; older ones stop writing.
    #[default]
    Replace,
    /// The track adds its change relative to its start value to the present value.
    Blend,
    /// The track always writes, without claiming the channel.
    None,
}

/// Post-processing step applied to a track value before it is written.
#[derive(Clone, Copy, Debug)]
pub enum Modifier<'a> {
    /// Limits the value to `low..=high`.
    Clamp(f64, f64),
    /// Rounds to this many decimals, at most `Modifier::DECIMALS`.
    Round(u8),
    /// Snaps to the nearest multiple of this positive step.
    Grid(f64),
    /// Snaps to the nearest of these points, which must be sorted ascending.
    SnapTo(&'a [f64]),
    /// Wraps the value into the range `low..high`.
    Wrap(f64, f64),
    /// Linearly maps the value from the first range to the second.
    MapRange([f64; 2], [f64; 2]),
}

impl Modifier<'_> {
    /// Maximum number of modifiers on one track.
    pub const LIMIT: usize = 4;
    /// Maximum number of points in a `SnapTo` modifier.
    pub const POINTS: usize = 4096;
    /// Maximum decimals of a `Round` modifier.
    pub const DECIMALS: u8 = 15;

    fn valid(&self) -> bool {
        match self {
            Modifier::Clamp(low, high) => low.is_finite() && high.is_finite() && low <= high,
            Modifier::Round(decimals) => *decimals <= Self::DECIMALS,
            Modifier::Grid(step) => step.is_finite() && *step > 0.0,
            Modifier::SnapTo(points) => {
                !points.is_empty()
                    && points.len() <= Self::POINTS
                    && points.iter().all(|point| point.is_finite())
                    && points.windows(2).all(|pair| pair[0] <= pair[1])
            }
            Modifier::Wrap(low, high) => (high - low).is_finite() && low < high,
            Modifier::MapRange(from, to) => {
                (from[1] - from[0]).is_finite() && from[0] != from[1] && (to[1] - to[0]).is_finite()
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Rule {
    Clamp(f64, f64),
    Round(u8),
    Grid(f64),
    SnapTo(Range<usize>),
    Wrap(f64, f64),
    MapRange([f64; 2], [f64; 2]),
}

impl Rule {
    fn apply(&self, value: f64, points: &[f64]) -> f64 {
        let next = match self {
            Rule::Clamp(low, high) => value.clamp(*low, *high),
            Rule::Round(decimals) => Maths::fixed(value, i32::from(*decimals)),
            Rule::Grid(step) => Maths::snap(value, *step),
            Rule::SnapTo(range) => {
                let points = &points[range.clone()];
                Detents::nearest(points, value).unwrap_or(value)
            }
            Rule::Wrap(low, high) => Maths::wrap(value, *low, *high),
            Rule::MapRange(from, to) => Maths::map_range(value, from[0], from[1], to[0], to[1]),
        };
        if next.is_finite() { next } else { value }
    }
}

/// Description of one animated track: target lanes, keys and timing defaults.
#[derive(Clone, Copy, Debug)]
pub struct TrackSpec<'a> {
    /// Lanes the track writes, one stagger index per lane.
    pub lanes: &'a [Handle],
    /// Channel of each lane that is written.
    pub channel: u8,
    /// Keys played in order.
    pub keys: &'a [Key],
    /// Default key duration in milliseconds.
    pub duration: Each,
    /// Delay before the track starts in milliseconds.
    pub delay: Each,
    /// Default easing of keys that set none.
    pub easing: Easing,
    /// How the track combines with others on the same channel.
    pub composition: Composition,
    /// Modifiers applied to every written value, at most `Modifier::LIMIT`.
    pub modifiers: &'a [Modifier<'a>],
}

impl<'a> TrackSpec<'a> {
    /// Default key duration: 1000 milliseconds.
    pub const DURATION_MS: f64 = 1000.0;
    /// Default easing: quadratic ease-out.
    pub const EASING: Easing = Easing::Power(Shape::Out, 2.0);

    /// Creates a track over `lanes` with `keys`, channel 0, default duration and easing, no delay.
    pub const fn new(lanes: &'a [Handle], keys: &'a [Key]) -> Self {
        Self {
            lanes,
            channel: 0,
            keys,
            duration: Each::Fixed(Self::DURATION_MS),
            delay: Each::Fixed(0.0),
            easing: Self::EASING,
            composition: Composition::Replace,
            modifiers: &[],
        }
    }

    /// Sets the lane channel that is written.
    pub const fn channel(mut self, channel: u8) -> Self {
        self.channel = channel;
        self
    }

    /// Sets the default key duration in milliseconds.
    pub fn lasting(mut self, duration: impl Into<Each>) -> Self {
        self.duration = duration.into();
        self
    }

    /// Sets the start delay in milliseconds.
    pub fn after(mut self, delay: impl Into<Each>) -> Self {
        self.delay = delay.into();
        self
    }

    /// Sets the default easing.
    pub const fn eased(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// Sets how the track combines with others on the same channel.
    pub const fn composed(mut self, composition: Composition) -> Self {
        self.composition = composition;
        self
    }

    /// Sets the modifiers applied to written values.
    pub const fn modified(mut self, modifiers: &'a [Modifier<'a>]) -> Self {
        self.modifiers = modifiers;
        self
    }

    fn finite(&self) -> bool {
        self.modifiers.len() <= Modifier::LIMIT
            && self.modifiers.iter().all(Modifier::valid)
            && self.duration.finite()
            && self.delay.finite()
            && self.easing.standalone()
            && self.keys.iter().all(Key::finite)
    }
}

/// How often a clip repeats after its first run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// Number of extra runs after the first; 0 plays once.
    Times(u32),
    /// Repeats without end.
    Endless,
}

/// Playback settings of a clip.
#[derive(Clone, Copy, Debug)]
pub struct Playback {
    /// Repetition after the first run.
    pub repeat: Repeat,
    /// Pause between repetitions in milliseconds, at least 0.
    pub gap: f64,
    /// Plays every second run backwards.
    pub alternate: bool,
    /// Plays the clip backwards.
    pub reversed: bool,
    /// Speed factor, at least 0; 1 is real time.
    pub speed: f64,
    /// Easing applied to the whole clip progress, if any.
    pub easing: Option<Easing>,
    /// Starts running right after creation instead of waiting.
    pub autoplay: bool,
    /// Minimum length of one run in milliseconds, at least 0.
    pub duration: f64,
    /// Group id used by group commands.
    pub group: u32,
    /// Keeps the clip from writing values and emitting signals.
    pub muted: bool,
    /// Value updates per second; `None` updates on every tick.
    pub frame_rate: Option<f64>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            repeat: Repeat::Times(0),
            gap: 0.0,
            alternate: false,
            reversed: false,
            speed: 1.0,
            easing: None,
            autoplay: true,
            duration: 0.0,
            group: 0,
            muted: false,
            frame_rate: None,
        }
    }
}

impl Playback {
    fn finite(&self) -> bool {
        self.gap.is_finite()
            && self.gap >= 0.0
            && self.speed.is_finite()
            && self.speed >= 0.0
            && self.duration.is_finite()
            && self.duration >= 0.0
            && self.easing.is_none_or(Easing::standalone)
            && self
                .frame_rate
                .is_none_or(|rate| rate.is_finite() && rate > 0.0)
    }
}

/// Description of a clip: its tracks and playback settings.
#[derive(Clone, Copy, Debug)]
pub struct ClipSpec<'a> {
    /// Tracks played in parallel.
    pub tracks: &'a [TrackSpec<'a>],
    /// Playback settings.
    pub playback: Playback,
}

impl ClipSpec<'_> {
    pub(crate) fn finite(&self) -> bool {
        self.playback.finite() && self.tracks.iter().all(TrackSpec::finite)
    }
}

/// Adjustment applied to a base time in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nudge {
    /// Leaves the base unchanged.
    None,
    /// Adds the value to the base.
    Plus(f64),
    /// Subtracts the value from the base.
    Minus(f64),
    /// Multiplies the base by the value.
    Times(f64),
}

impl Nudge {
    fn finite(&self) -> bool {
        match self {
            Nudge::None => true,
            Nudge::Plus(value) | Nudge::Minus(value) | Nudge::Times(value) => value.is_finite(),
        }
    }

    fn apply(&self, base: f64) -> f64 {
        match self {
            Nudge::None => base,
            Nudge::Plus(value) => base + value,
            Nudge::Minus(value) => base - value,
            Nudge::Times(value) => base * value,
        }
    }
}

/// Start time of a piece on a timeline, in milliseconds; must resolve to a finite time of at least 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    /// End of the timeline so far, nudged.
    End(Nudge),
    /// Absolute time.
    At(f64),
    /// Start of the previously added piece, nudged.
    WithPrevious(Nudge),
    /// End of the previously added piece, nudged.
    AfterPrevious(Nudge),
    /// Time of the label with this id, nudged; unknown labels are rejected.
    Label(u32, Nudge),
}

impl Position {
    fn finite(&self) -> bool {
        match self {
            Position::At(time) => time.is_finite(),
            Position::End(nudge)
            | Position::WithPrevious(nudge)
            | Position::AfterPrevious(nudge)
            | Position::Label(_, nudge) => nudge.finite(),
        }
    }
}

/// Content added to a timeline.
#[derive(Clone, Copy, Debug)]
pub enum Piece<'a> {
    /// A clip described by a spec, copied in.
    Spec(&'a ClipSpec<'a>),
    /// An existing open clip, merged in and removed.
    Open(Handle),
    /// An existing clip, open or not, merged in and removed.
    Sync(Handle),
}

#[derive(Clone, Debug)]
struct Part {
    pane: u32,
    lanes: Range<usize>,
    keys: Range<usize>,
    channel: u8,
    duration: Each,
    delay: Each,
    easing: Easing,
    composition: Composition,
    rules: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Pane {
    parent: u32,
    offset: f64,
    playback: Playback,
    depth: u8,
}

#[derive(Clone, Debug)]
struct Script {
    lanes: Vec<Handle>,
    keys: Vec<Key>,
    parts: Vec<Part>,
    panes: Vec<Pane>,
    rules: Vec<Rule>,
    points: Vec<f64>,
    labels: Vec<(u32, f64)>,
    markers: Vec<(u32, u32, f64)>,
    end: f64,
    previous: (f64, f64),
    segments: usize,
    scale: f64,
    asked: Option<f64>,
}

impl Script {
    const PANES: usize = 65_536;
    const DEPTH: u8 = 8;
    const MARKS: usize = 4096;

    fn group(&self) -> u32 {
        self.panes[0].playback.group
    }

    fn open(playback: Playback) -> Script {
        Script {
            lanes: Vec::new(),
            keys: Vec::new(),
            parts: Vec::new(),
            panes: vec![Pane {
                parent: 0,
                offset: 0.0,
                playback,
                depth: 0,
            }],
            rules: Vec::new(),
            points: Vec::new(),
            labels: Vec::new(),
            markers: Vec::new(),
            end: 0.0,
            previous: (0.0, 0.0),
            segments: 0,
            scale: 1.0,
            asked: None,
        }
    }

    fn copy(spec: &ClipSpec<'_>) -> Option<Script> {
        let mut script = Script::open(spec.playback);
        for track in spec.tracks {
            script.segments = script
                .segments
                .checked_add(track.lanes.len().checked_mul(track.keys.len())?)?;
            if script.segments > Track::SEGMENTS
                || track.lanes.is_empty()
                || track.keys.is_empty()
                || track.lanes.len() > Lanes::LIMIT
                || script.parts.len() >= Track::SEGMENTS
            {
                return None;
            }
            let lanes = script.lanes.len()..script.lanes.len() + track.lanes.len();
            let keys = script.keys.len()..script.keys.len() + track.keys.len();
            script.lanes.extend_from_slice(track.lanes);
            script.keys.extend_from_slice(track.keys);
            let rules = script.rules.len()..script.rules.len() + track.modifiers.len();
            for modifier in track.modifiers {
                if !modifier.valid() || track.modifiers.len() > Modifier::LIMIT {
                    return None;
                }
                script.rules.push(match *modifier {
                    Modifier::Clamp(low, high) => Rule::Clamp(low, high),
                    Modifier::Round(decimals) => Rule::Round(decimals),
                    Modifier::Grid(step) => Rule::Grid(step),
                    Modifier::SnapTo(points) => {
                        let start = script.points.len();
                        script.points.extend_from_slice(points);
                        Rule::SnapTo(start..script.points.len())
                    }
                    Modifier::Wrap(low, high) => Rule::Wrap(low, high),
                    Modifier::MapRange(from, to) => Rule::MapRange(from, to),
                });
            }
            script.parts.push(Part {
                pane: 0,
                lanes,
                keys,
                channel: track.channel,
                duration: track.duration,
                delay: track.delay,
                easing: track.easing,
                composition: track.composition,
                rules,
            });
        }
        Some(script)
    }

    fn place(&self, position: Position) -> Result<f64, Reply> {
        let (base, nudge) = match position {
            Position::End(nudge) => (self.end, nudge),
            Position::At(time) => (time, Nudge::None),
            Position::WithPrevious(nudge) => (self.previous.0, nudge),
            Position::AfterPrevious(nudge) => (self.previous.1, nudge),
            Position::Label(id, nudge) => {
                match self.labels.iter().find(|(label, _)| *label == id) {
                    Some((_, at)) => (*at, nudge),
                    None => return Err(Reply::UNKNOWN),
                }
            }
        };
        let at = nudge.apply(base);
        if at.is_finite() && at >= 0.0 && Ticks::from_ms(at).is_some() {
            Ok(at)
        } else {
            Err(Reply::REJECTED)
        }
    }

    fn mark(list: &mut Vec<(u32, f64)>, id: u32, at: f64) -> Reply {
        if let Some(entry) = list.iter_mut().find(|(other, _)| *other == id) {
            entry.1 = at;
            return Reply::NONE;
        }
        if list.len() >= Self::MARKS {
            return Reply::REJECTED;
        }
        list.push((id, at));
        Reply::NONE
    }

    fn length(&self, lanes: &Lanes) -> Option<f64> {
        let track = self.bake(lanes, None)?;
        let root = track.windows.first()?.timing;
        if root.count == 0 {
            return None;
        }
        Some(Ticks::from_nanos(track.delay.checked_add(root.span()?)?).ms())
    }

    fn graft(&mut self, child: &Script, offset: f64, length: f64) -> Option<()> {
        let base = self.panes.len();
        let segments = self.segments.checked_add(child.segments)?;
        let depth = child.panes.iter().map(|pane| pane.depth).max().unwrap_or(0);
        if base + child.panes.len() > Self::PANES
            || segments > Track::SEGMENTS
            || depth >= Self::DEPTH
            || self.markers.len() + child.markers.len() > Self::MARKS
        {
            return None;
        }
        let (lanes, keys) = (self.lanes.len(), self.keys.len());
        let (rules, points) = (self.rules.len(), self.points.len());
        for (index, pane) in child.panes.iter().enumerate() {
            self.panes.push(Pane {
                parent: if index == 0 {
                    0
                } else {
                    pane.parent + base as u32
                },
                offset: if index == 0 { offset } else { pane.offset },
                playback: pane.playback,
                depth: pane.depth + 1,
            });
        }
        for part in &child.parts {
            let mut part = part.clone();
            part.pane += base as u32;
            part.lanes = part.lanes.start + lanes..part.lanes.end + lanes;
            part.keys = part.keys.start + keys..part.keys.end + keys;
            part.rules = part.rules.start + rules..part.rules.end + rules;
            self.parts.push(part);
        }
        self.rules.extend(child.rules.iter().map(|rule| match rule {
            Rule::SnapTo(range) => Rule::SnapTo(range.start + points..range.end + points),
            other => other.clone(),
        }));
        self.points.extend_from_slice(&child.points);
        self.lanes.extend_from_slice(&child.lanes);
        self.keys.extend_from_slice(&child.keys);
        self.markers.extend(
            child
                .markers
                .iter()
                .map(|(id, pane, at)| (*id, pane + base as u32, *at)),
        );
        self.segments = segments;
        self.previous = (offset, offset + length);
        self.end = self.end.max(offset + length);
        Some(())
    }

    fn ticks(&self, ms: f64) -> Option<i64> {
        Ticks::from_ms(ms * self.scale)
            .map(Ticks::nanos)
            .filter(|nanos| *nanos >= 0)
    }

    fn drafts(&self, lanes: &Lanes) -> Option<Vec<Draft>> {
        let mut drafts = Vec::with_capacity(self.segments);
        for part in &self.parts {
            let targets = &self.lanes[part.lanes.clone()];
            let keys = &self.keys[part.keys.clone()];
            let total = targets.len();
            let duration_reach = part.duration.spread(total);
            let delay_reach = part.delay.spread(total);
            let mut reaches = Vec::with_capacity(keys.len());
            for key in keys {
                reaches.push([
                    key.to.spread(total),
                    key.from
                        .map_or_else(Spread::default, |goal| goal.spread(total)),
                    key.duration
                        .map_or_else(Spread::default, |each| each.spread(total)),
                    key.delay
                        .map_or_else(Spread::default, |each| each.spread(total)),
                ]);
            }
            for (index, lane) in targets.iter().enumerate() {
                lanes.read(*lane, usize::from(part.channel))?;
                let base = part.duration.at(index, total, &duration_reach);
                self.ticks(base)?;
                let mut end = 0.0;
                for (number, (key, reach)) in keys.iter().zip(&reaches).enumerate() {
                    let easing = key.easing.unwrap_or(part.easing);
                    let delay = match key.delay {
                        Some(each) => each.at(index, total, &reach[3]),
                        None if number == 0 => part.delay.at(index, total, &delay_reach),
                        None => 0.0,
                    };
                    self.ticks(delay)?;
                    let length = match (easing, key.duration) {
                        (Easing::Spring(spring), _) => spring.span() * 1000.0,
                        (_, Some(each)) => each.at(index, total, &reach[2]),
                        (_, None) if keys.len() > 1 => base / keys.len() as f64,
                        (_, None) => base,
                    };
                    self.ticks(length)?;
                    let opening = if number == 0 { delay } else { end + delay };
                    end = opening + length;
                    let start = self.ticks(opening)?;
                    let span = self.ticks(end)?.checked_sub(start)?;
                    if start.checked_add(span)? > Ticks::LIMIT_NS {
                        return None;
                    }
                    drafts.push(Draft {
                        composition: part.composition,
                        rules: (part.rules.start as u32, part.rules.len() as u8),
                        pane: part.pane,
                        lane: *lane,
                        channel: part.channel,
                        start,
                        span,
                        from: key
                            .from
                            .map(|goal| (goal, goal.amount(index, total, &reach[1]))),
                        to: (key.to, key.to.amount(index, total, &reach[0])),
                        easing,
                    });
                }
            }
        }
        Some(drafts)
    }

    fn windows(&self, drafts: &[Draft]) -> Option<Vec<Window>> {
        let count = self.panes.len();
        let mut delay = vec![i64::MAX; count];
        let mut finish = vec![0i64; count];
        for draft in drafts {
            let pane = draft.pane as usize;
            delay[pane] = delay[pane].min(draft.start);
            finish[pane] = finish[pane].max(draft.start + draft.span);
        }
        let mut extent = vec![0i64; count];
        let mut windows = vec![Window::default(); count];
        for index in (0..count).rev() {
            let pane = &self.panes[index];
            let delay = if delay[index] == i64::MAX {
                0
            } else {
                delay[index]
            };
            let minimum = self.ticks(pane.playback.duration)?;
            let iteration = (finish[index] - delay).max(extent[index]).max(minimum);
            let timing = Timing::new(iteration, &pane.playback, self)?;
            let offset = self.ticks(pane.offset)?;
            if index > 0 {
                if timing.count == 0 {
                    return None;
                }
                let end = offset.checked_add(delay)?.checked_add(timing.span()?)?;
                if end > Ticks::LIMIT_NS {
                    return None;
                }
                let parent = pane.parent as usize;
                extent[parent] = extent[parent].max(end);
            }
            windows[index] = Window {
                parent: pane.parent,
                offset,
                delay,
                timing,
                start: 0,
            };
        }
        for index in 1..count {
            let window = windows[index];
            let parent = windows[window.parent as usize].start;
            windows[index].start = parent
                .checked_add(window.offset)?
                .checked_add(window.delay)?;
        }
        Some(windows)
    }

    fn bake(&self, lanes: &Lanes, keep: Option<&Track>) -> Option<Track> {
        let mut drafts = self.drafts(lanes)?;
        let mut windows = self.windows(&drafts)?;
        for draft in &mut drafts {
            draft.start -= windows[draft.pane as usize].delay;
        }
        let shift = windows[0].delay;
        windows[0].delay = 0;
        drafts.sort_by_key(|draft| (draft.pane, draft.lane.raw(), draft.channel, draft.start));
        for pair in drafts.windows(2) {
            let (first, second) = (&pair[0], &pair[1]);
            if (first.pane, first.lane, first.channel) == (second.pane, second.lane, second.channel)
                && second.start < first.start + first.span
            {
                return None;
            }
        }
        drafts.sort_by_key(|draft| {
            (
                draft.lane.raw(),
                draft.channel,
                windows[draft.pane as usize].start + draft.start,
                draft.pane,
            )
        });
        let mut segments = Vec::with_capacity(drafts.len());
        let mut runs = Vec::new();
        let mut strands = Vec::new();
        let mut at = 0;
        while let Some(head) = drafts.get(at) {
            let (lane, channel) = (head.lane, head.channel);
            let origin = match keep.and_then(|track| track.origin(lane, channel)) {
                Some(origin) => origin,
                None => lanes.read(lane, usize::from(channel))?,
            };
            let first_run = runs.len();
            let mut previous = origin;
            let composition = head.composition;
            while let Some(lead) = drafts.get(at) {
                if lead.lane != lane || lead.channel != channel {
                    break;
                }
                if lead.composition != composition {
                    return None;
                }
                let pane = lead.pane;
                let first = segments.len();
                let start = windows[pane as usize].start + lead.start;
                while let Some(draft) = drafts.get(at) {
                    if draft.lane != lane
                        || draft.channel != channel
                        || draft.pane != pane
                        || draft.composition != composition
                    {
                        break;
                    }
                    let from = draft
                        .from
                        .map_or(previous, |(goal, amount)| goal.resolve(previous, amount));
                    let to = draft.to.0.resolve(from, draft.to.1);
                    if !from.is_finite() || !to.is_finite() {
                        return None;
                    }
                    segments.push(Segment {
                        rules: draft.rules,
                        start: draft.start,
                        span: draft.span,
                        from,
                        to,
                        easing: draft.easing,
                    });
                    previous = to;
                    at += 1;
                }
                runs.push(Run {
                    window: pane,
                    first: first as u32,
                    len: (segments.len() - first) as u32,
                    start,
                });
            }
            strands.push(Strand {
                lane,
                channel,
                first: first_run as u32,
                len: (runs.len() - first_run) as u32,
                origin,
                composition,
            });
        }
        let mut markers = Vec::with_capacity(self.markers.len());
        for (id, pane, at) in &self.markers {
            markers.push((*id, *pane, self.ticks(*at)?));
        }
        markers.sort_by_key(|(_, _, at)| *at);
        Some(Track {
            segments,
            runs,
            strands,
            windows,
            markers,
            delay: shift,
            rules: self.rules.clone(),
            points: self.points.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Draft {
    composition: Composition,
    rules: (u32, u8),
    pane: u32,
    lane: Handle,
    channel: u8,
    start: i64,
    span: i64,
    from: Option<(Goal, f64)>,
    to: (Goal, f64),
    easing: Easing,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    start: i64,
    span: i64,
    from: f64,
    to: f64,
    easing: Easing,
    rules: (u32, u8),
}

impl Segment {
    fn value(&self, time: i64) -> f64 {
        let local = time - self.start;
        if local >= self.span {
            return self.to;
        }
        if local <= 0 {
            return self.from;
        }
        let progress = self.easing.apply(local as f64 / self.span as f64);
        let value = self.from + (self.to - self.from) * progress;
        if value.is_finite() {
            value
        } else {
            Maths::lerp(self.from, self.to, progress)
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Run {
    window: u32,
    first: u32,
    len: u32,
    start: i64,
}

#[derive(Clone, Copy, Debug)]
struct Strand {
    lane: Handle,
    channel: u8,
    first: u32,
    len: u32,
    origin: f64,
    composition: Composition,
}

#[derive(Clone, Copy, Debug, Default)]
struct Timing {
    iteration: i64,
    gap: i64,
    count: u64,
    total: i64,
    alternate: bool,
    reversed: bool,
    easing: Option<Easing>,
    speed: f64,
}

impl Timing {
    fn new(iteration: i64, playback: &Playback, script: &Script) -> Option<Timing> {
        let gap = script.ticks(playback.gap)?;
        let count = match playback.repeat {
            Repeat::Times(loops) => u64::from(loops) + 1,
            Repeat::Endless => 0,
        };
        let period = iteration.checked_add(gap)?;
        let total = if count == 0 {
            if period <= 0 {
                return None;
            }
            Ticks::LIMIT_NS
        } else {
            let total = i128::from(period) * i128::from(count) - i128::from(gap);
            if total > i128::from(Ticks::LIMIT_NS) {
                return None;
            }
            total as i64
        };
        Some(Timing {
            iteration,
            gap,
            count,
            total,
            alternate: playback.alternate,
            reversed: playback.reversed,
            easing: playback.easing,
            speed: playback.speed,
        })
    }

    fn finished(&self, current: i64) -> bool {
        self.count != 0 && current >= self.total
    }

    fn span(&self) -> Option<i64> {
        if self.speed == 1.0 || self.total == 0 {
            return Some(self.total);
        }
        let span = (self.total as f64 / self.speed).ceil();
        (span <= Ticks::LIMIT_NS as f64).then_some(span as i64)
    }

    fn repeat(&self) -> Repeat {
        match self.count {
            0 => Repeat::Endless,
            count => Repeat::Times((count - 1) as u32),
        }
    }

    fn sense(&self) -> Sense {
        match (self.reversed, self.alternate) {
            (false, false) => Sense::Normal,
            (true, false) => Sense::Reverse,
            (false, true) => Sense::Alternate,
            (true, true) => Sense::AlternateReverse,
        }
    }

    fn backwards(&self, round: u64) -> bool {
        self.reversed ^ (self.alternate && round % 2 == 1)
    }

    fn sample(&self, current: i64) -> (u64, i64) {
        let period = self.iteration + self.gap;
        let last = self.count.wrapping_sub(1);
        let finished = self.finished(current);
        let round = if finished {
            last
        } else if period > 0 && current > 0 {
            ((current / period) as u64).min(last)
        } else {
            0
        };
        let elapsed = if finished {
            self.iteration
        } else {
            (current - round as i64 * period).clamp(0, self.iteration)
        };
        let mut time = if self.backwards(round) {
            self.iteration - elapsed
        } else {
            elapsed
        };
        time = self.warp(time);
        (round, time)
    }

    fn warp(&self, time: i64) -> i64 {
        match self.easing {
            Some(easing) if time > 0 && time < self.iteration => {
                let iteration = self.iteration as f64;
                let eased = (iteration * easing.apply(time as f64 / iteration)).round();
                (eased as i64).clamp(0, self.iteration)
            }
            _ => time,
        }
    }

    fn edge(&self, round: u64, end: bool) -> i64 {
        if end != self.backwards(round) {
            self.iteration
        } else {
            0
        }
    }

    fn passes(from: i64, to: i64, mark: i64) -> bool {
        (from < mark && mark <= to) || (to <= mark && mark < from)
    }

    fn crosses(&self, before: (u64, i64), after: (u64, i64), rising: bool, mark: i64) -> bool {
        if before.0 == after.0 {
            return Self::passes(before.1, after.1, mark);
        }
        let leave = self.edge(before.0, rising);
        let enter = self.edge(after.0, !rising);
        Self::passes(before.1, leave, mark) || mark == enter || Self::passes(enter, after.1, mark)
    }

    fn hits(&self, before: (u64, i64), after: (u64, i64), step: (bool, bool), mark: i64) -> bool {
        let (rising, entering) = step;
        self.crosses(before, after, rising, mark) || (entering && mark == self.edge(0, false))
    }
}

/// Time window of a clip inside its parent timeline, with its own repeat timing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Window {
    parent: u32,
    offset: i64,
    delay: i64,
    timing: Timing,
    start: i64,
}

impl Window {
    fn position(&self, time: i64) -> i64 {
        let local = time - self.offset - self.delay;
        if self.timing.speed == 1.0 {
            local
        } else {
            (local as f64 * self.timing.speed).round() as i64
        }
    }

    fn map(&self, time: i64) -> i64 {
        self.timing
            .sample(self.position(time).clamp(0, self.timing.total))
            .1
    }

    fn step(&self, from: i64, to: i64) -> (i64, i64, bool) {
        let (from, to) = (self.position(from), self.position(to));
        let total = self.timing.total;
        (
            from.clamp(0, total),
            to.clamp(0, total),
            from <= 0 && to > 0,
        )
    }

    /// Start of the window within its parent timeline, in milliseconds.
    pub fn offset(&self) -> f64 {
        Ticks::from_nanos(self.offset).ms()
    }

    /// Delay before the window's content starts, in milliseconds.
    pub fn delay(&self) -> f64 {
        Ticks::from_nanos(self.delay).ms()
    }

    /// Total duration of the window including repeats, in milliseconds.
    pub fn duration(&self) -> f64 {
        Ticks::from_nanos(self.timing.total).ms()
    }
}

/// Baked, sorted animation data of a clip, ready for sampling.
#[derive(Clone, Debug, Default)]
pub struct Track {
    segments: Vec<Segment>,
    runs: Vec<Run>,
    strands: Vec<Strand>,
    windows: Vec<Window>,
    markers: Vec<(u32, u32, i64)>,
    delay: i64,
    rules: Vec<Rule>,
    points: Vec<f64>,
}

impl Track {
    /// Maximum number of segments in one track: 1,048,576.
    pub const SEGMENTS: usize = 1_048_576;

    fn origin(&self, lane: Handle, channel: u8) -> Option<f64> {
        Some(self.strand(lane, channel)?.origin)
    }

    fn shape(&self, segment: &Segment, time: i64) -> f64 {
        let mut value = segment.value(time);
        let (start, count) = segment.rules;
        for rule in &self.rules[start as usize..start as usize + usize::from(count)] {
            value = rule.apply(value, &self.points);
        }
        value
    }

    fn find(len: usize, cursor: usize, time: i64, start: impl Fn(usize) -> i64) -> usize {
        let fits =
            |at: usize| at < len && start(at) <= time && (at + 1 >= len || start(at + 1) > time);
        for at in [cursor, cursor + 1, cursor.wrapping_sub(1)] {
            if fits(at) {
                return at;
            }
        }
        let (mut low, mut high) = (0, len);
        while low < high {
            let middle = low + (high - low) / 2;
            if start(middle) <= time {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low.saturating_sub(1)
    }

    fn strand(&self, lane: Handle, channel: u8) -> Option<&Strand> {
        let at = self
            .strands
            .binary_search_by_key(&(lane.raw(), channel), |strand| {
                (strand.lane.raw(), strand.channel)
            })
            .ok()?;
        Some(&self.strands[at])
    }

    fn runs(&self, strand: &Strand) -> &[Run] {
        let first = strand.first as usize;
        &self.runs[first..first + strand.len as usize]
    }

    fn clock(&self, window: u32, time: i64) -> i64 {
        match self.windows.get(window as usize) {
            Some(inner) if window > 0 => inner.map(self.clock(inner.parent, time)),
            _ => time,
        }
    }

    fn crossed(&self, window: u32, root: (i64, i64, bool), mark: i64) -> bool {
        const LEVELS: usize = Script::DEPTH as usize + 1;
        let mut path = [0u32; LEVELS];
        let mut depth = 0;
        let mut at = window;
        while at != 0 && depth < LEVELS {
            path[depth] = at;
            depth += 1;
            at = self
                .windows
                .get(at as usize)
                .map_or(0, |inner| inner.parent);
        }
        let mut stack = [(0usize, root); 2 * LEVELS];
        let mut count = 1;
        while count > 0 {
            count -= 1;
            let (level, (from, to, entering)) = stack[count];
            let index = if level == 0 { 0 } else { path[depth - level] };
            let Some(timing) = self.windows.get(index as usize).map(|outer| outer.timing) else {
                continue;
            };
            let rising = to >= from;
            let (before, after) = (timing.sample(from), timing.sample(to));
            if level == depth {
                if timing.hits(before, after, (rising, entering), mark) {
                    return true;
                }
                continue;
            }
            let Some(inner) = self.windows.get(path[depth - level - 1] as usize) else {
                continue;
            };
            let (parts, used) = if before.0 == after.0 {
                ([(before.1, after.1); 2], 1)
            } else {
                (
                    [
                        (before.1, timing.edge(before.0, rising)),
                        (timing.edge(after.0, !rising), after.1),
                    ],
                    2,
                )
            };
            for (start, end) in parts.into_iter().take(used) {
                if count < stack.len() {
                    stack[count] = (level + 1, inner.step(start, end));
                    count += 1;
                }
            }
        }
        false
    }

    fn value(&self, strand: &Strand, time: i64) -> f64 {
        let runs = self.runs(strand);
        let run = &runs[Track::find(runs.len(), 0, time, |index| runs[index].start)];
        let clock = self.clock(run.window, time);
        let start = run.first as usize;
        let segments = &self.segments[start..start + run.len as usize];
        let index = Track::find(segments.len(), 0, clock, |index| segments[index].start);
        self.shape(&segments[index], clock)
    }

    /// All time windows of the track; the first is the clip itself.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// Number of segments.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// True when the track has no segments.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

/// Run state of a clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Created without autoplay and not started yet.
    #[default]
    Waiting,
    /// Time advances.
    Running,
    /// Time is held.
    Paused,
    /// Reached the end while playing forward.
    Done,
}

/// Position and playback state of a clip.
#[derive(Clone, Copy, Debug, Default)]
pub struct Playhead {
    timing: Timing,
    delay: i64,
    speed: f64,
    forward: bool,
    position: i64,
    anchor: i64,
    since: Option<Ticks>,
    stage: Stage,
    began: bool,
    completed: bool,
    round: u64,
    time: i64,
    last: i64,
    muted: bool,
    throttle: Throttle,
}

impl Playhead {
    fn new(track: &Track, playback: &Playback) -> Playhead {
        let mut head = Playhead {
            speed: playback.speed,
            forward: true,
            stage: if playback.autoplay {
                Stage::Running
            } else {
                Stage::Waiting
            },
            muted: playback.muted,
            throttle: Throttle::rate(playback.frame_rate, 1e9),
            ..Playhead::default()
        };
        head.retime(track);
        head.position = -head.delay;
        head.settle();
        head
    }

    fn retime(&mut self, track: &Track) {
        self.timing = track
            .windows
            .first()
            .map(|window| window.timing)
            .unwrap_or_default();
        self.delay = track.delay;
        self.position = self.position.clamp(-self.delay, self.timing.total);
    }

    fn settle(&mut self) {
        let (round, time) = self.sample();
        self.round = round;
        self.time = time;
        self.last = self.current();
        self.hold();
    }

    fn hold(&mut self) {
        self.anchor = self.position;
        self.since = None;
    }

    fn current(&self) -> i64 {
        self.position.clamp(-self.delay, self.timing.total)
    }

    fn finished(&self) -> bool {
        self.timing.finished(self.current())
    }

    fn sample(&self) -> (u64, i64) {
        self.timing.sample(self.current())
    }

    fn advance(&mut self, now: Ticks) -> bool {
        let Some(since) = self.since else {
            self.since = Some(now);
            return false;
        };
        let step = (now.minus(since).nanos() as f64 * self.speed).round();
        let step = step.clamp(0.0, Ticks::LIMIT_NS as f64) as i64;
        let end = self.timing.total;
        if self.forward {
            self.position = self.anchor.saturating_add(step).clamp(-self.delay, end);
            false
        } else {
            self.position = self.anchor.saturating_sub(step).clamp(-self.delay, end);
            if self.position <= 0 {
                self.position = self.anchor.min(0);
                return true;
            }
            false
        }
    }

    /// Playhead position in milliseconds, negative during the start delay.
    pub fn current_time(&self) -> f64 {
        Ticks::from_nanos(self.current()).ms()
    }

    /// Progress over the whole run including repeats, 0..1.
    pub fn progress(&self) -> f64 {
        if self.timing.total <= 0 {
            return if self.finished() { 1.0 } else { 0.0 };
        }
        Maths::ratio(self.current() as f64, self.timing.total as f64)
    }

    /// Progress within the current iteration, 0..1.
    pub fn iteration_progress(&self) -> f64 {
        if self.timing.iteration <= 0 {
            return if self.finished() { 1.0 } else { 0.0 };
        }
        Maths::ratio(self.time as f64, self.timing.iteration as f64)
    }

    /// Index of the current iteration, counting from 0.
    pub fn round(&self) -> u64 {
        self.round
    }

    /// True once the clip has left its start delay.
    pub fn began(&self) -> bool {
        self.began
    }

    /// True once the run has reached its end.
    pub fn completed(&self) -> bool {
        self.completed
    }

    /// Current run state.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// True while time advances forward, false when reversed.
    pub fn forward(&self) -> bool {
        self.forward
    }

    /// Current speed factor.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Total run length in milliseconds; `None` when it repeats endlessly.
    pub fn duration(&self) -> Option<f64> {
        (self.timing.count != 0).then(|| Ticks::from_nanos(self.timing.total).ms())
    }

    /// Start delay in milliseconds.
    pub fn delay(&self) -> f64 {
        Ticks::from_nanos(self.delay).ms()
    }

    /// Length of one iteration in milliseconds.
    pub fn iteration(&self) -> f64 {
        Ticks::from_nanos(self.timing.iteration).ms()
    }
}

/// Notification a clip emits when its state changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipSignal {
    /// The clip left its start delay.
    Began,
    /// A new iteration started; carries its index.
    Looped(u64),
    /// The playhead crossed the marker with this id.
    Marker(u32),
    /// The clip was paused.
    Paused,
    /// The run reached its end.
    Completed,
    /// The clip was cancelled or reverted.
    Cancelled,
}

/// A signal together with the clip that emitted it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipEvent {
    /// Emitting clip.
    pub clip: Handle,
    /// What happened.
    pub signal: ClipSignal,
}

/// Command addressed to the clip store; each has a name of the form `clip.verb`.
#[derive(Clone, Copy, Debug)]
pub enum ClipCommand<'a> {
    /// Creates a sealed clip from a spec.
    Create(&'a ClipSpec<'a>),
    /// Creates an empty open clip that pieces can be added to.
    Open(Playback),
    /// Adds a piece to an open clip at a position.
    Add(Handle, Piece<'a>, Position),
    /// Defines a label with this id at a position of an open clip.
    Label(Handle, u32, Position),
    /// Defines a marker with this id at a position of an open clip; crossing it emits a signal.
    Marker(Handle, u32, Position),
    /// Finishes authoring an open clip and makes it playable.
    Seal(Handle),
    /// Starts playing forward, restarting if the clip has finished.
    Play(Handle),
    /// Holds the clip at its current time.
    Pause(Handle),
    /// Continues a paused or waiting clip.
    Resume(Handle),
    /// Rewinds to the start and plays.
    Restart(Handle),
    /// Flips the playing direction.
    Reverse(Handle),
    /// Jumps to a time in milliseconds, clamped to the run.
    Seek(Handle, f64),
    /// Sets the speed factor, which must not be negative.
    Rate(Handle, f64),
    /// Rescales the clip to a new iteration length in milliseconds, above 0.
    Stretch(Handle, f64),
    /// Rebuilds the clip against current lane values and drops any stretch.
    Refresh(Handle),
    /// Jumps to the end; rejected for endless clips.
    Complete(Handle),
    /// Pauses the clip and emits a cancelled signal.
    Cancel(Handle),
    /// Restores the lanes to their start values and emits a cancelled signal.
    Revert(Handle),
    /// Removes the clip.
    Remove(Handle),
}

impl ClipCommand<'_> {
    /// Command name of the form `clip.verb`.
    pub fn name(&self) -> &'static str {
        match self {
            ClipCommand::Create(_) => "clip.create",
            ClipCommand::Open(_) => "clip.open",
            ClipCommand::Add(..) => "clip.add",
            ClipCommand::Label(..) => "clip.label",
            ClipCommand::Marker(..) => "clip.marker",
            ClipCommand::Seal(_) => "clip.seal",
            ClipCommand::Play(_) => "clip.play",
            ClipCommand::Pause(_) => "clip.pause",
            ClipCommand::Resume(_) => "clip.resume",
            ClipCommand::Restart(_) => "clip.restart",
            ClipCommand::Reverse(_) => "clip.reverse",
            ClipCommand::Seek(..) => "clip.seek",
            ClipCommand::Rate(..) => "clip.rate",
            ClipCommand::Stretch(..) => "clip.stretch",
            ClipCommand::Refresh(_) => "clip.refresh",
            ClipCommand::Complete(_) => "clip.complete",
            ClipCommand::Cancel(_) => "clip.cancel",
            ClipCommand::Revert(_) => "clip.revert",
            ClipCommand::Remove(_) => "clip.remove",
        }
    }

    /// True when every number in the command is finite and valid.
    pub fn finite(&self) -> bool {
        match self {
            ClipCommand::Create(spec) => spec.finite(),
            ClipCommand::Open(playback) => playback.finite(),
            ClipCommand::Add(_, piece, position) => {
                position.finite()
                    && match piece {
                        Piece::Spec(spec) => spec.finite(),
                        Piece::Open(_) | Piece::Sync(_) => true,
                    }
            }
            ClipCommand::Label(_, _, position) | ClipCommand::Marker(_, _, position) => {
                position.finite()
            }
            ClipCommand::Seek(_, value)
            | ClipCommand::Rate(_, value)
            | ClipCommand::Stretch(_, value) => value.is_finite(),
            ClipCommand::Seal(_)
            | ClipCommand::Play(_)
            | ClipCommand::Pause(_)
            | ClipCommand::Resume(_)
            | ClipCommand::Restart(_)
            | ClipCommand::Reverse(_)
            | ClipCommand::Refresh(_)
            | ClipCommand::Complete(_)
            | ClipCommand::Cancel(_)
            | ClipCommand::Revert(_)
            | ClipCommand::Remove(_) => true,
        }
    }

    fn clip(&self) -> Option<Handle> {
        match self {
            ClipCommand::Create(_) | ClipCommand::Open(_) => None,
            ClipCommand::Add(clip, ..)
            | ClipCommand::Label(clip, ..)
            | ClipCommand::Marker(clip, ..)
            | ClipCommand::Seal(clip)
            | ClipCommand::Play(clip)
            | ClipCommand::Pause(clip)
            | ClipCommand::Resume(clip)
            | ClipCommand::Restart(clip)
            | ClipCommand::Reverse(clip)
            | ClipCommand::Seek(clip, _)
            | ClipCommand::Rate(clip, _)
            | ClipCommand::Stretch(clip, _)
            | ClipCommand::Refresh(clip)
            | ClipCommand::Complete(clip)
            | ClipCommand::Cancel(clip)
            | ClipCommand::Revert(clip)
            | ClipCommand::Remove(clip) => Some(*clip),
        }
    }

    fn authoring(&self) -> bool {
        matches!(
            self,
            ClipCommand::Add(..)
                | ClipCommand::Label(..)
                | ClipCommand::Marker(..)
                | ClipCommand::Seal(_)
        )
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Claim {
    epoch: u64,
    rank: u64,
}

#[derive(Debug, Default)]
struct Desk {
    claims: Vec<Claim>,
    epoch: u64,
    ranks: u64,
    outbox: Vec<ClipEvent>,
    period: i64,
    last: Option<Ticks>,
}

impl Desk {
    fn begin(&mut self) {
        self.epoch += 1;
    }

    fn rank(&mut self) -> u64 {
        self.ranks += 1;
        self.ranks
    }

    fn claim(&mut self, lane: Handle, channel: u8, rank: u64) -> bool {
        let at = lane.index() as usize * Lanes::WIDTH + usize::from(channel);
        if at >= self.claims.len() {
            self.claims.resize(at + 1, Claim::default());
        }
        let claim = &mut self.claims[at];
        if claim.epoch == self.epoch && claim.rank > rank {
            return false;
        }
        *claim = Claim {
            epoch: self.epoch,
            rank,
        };
        true
    }
}

/// A playing animation: baked track plus playhead.
#[derive(Debug)]
pub struct Clip {
    id: Handle,
    rank: u64,
    born: u64,
    applied: Vec<f64>,
    open: bool,
    script: Script,
    track: Track,
    head: Playhead,
    cursors: Vec<u32>,
    owners: Vec<u32>,
    local: Vec<i64>,
}

impl Clip {
    fn new(script: Script, open: bool) -> Clip {
        Clip {
            id: Handle::from_raw(0),
            rank: 0,
            born: 0,
            applied: Vec::new(),
            open,
            script,
            track: Track::default(),
            head: Playhead::default(),
            cursors: Vec::new(),
            owners: Vec::new(),
            local: Vec::new(),
        }
    }

    /// Playback state of the clip.
    pub fn playhead(&self) -> &Playhead {
        &self.head
    }

    /// Baked track data of the clip.
    pub fn track(&self) -> &Track {
        &self.track
    }

    fn running(&self) -> bool {
        self.head.stage == Stage::Running
    }

    /// True while the clip is still being authored and not sealed.
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn emit(&self, desk: &mut Desk, signal: ClipSignal) {
        if self.head.muted {
            return;
        }
        desk.outbox.push(ClipEvent {
            clip: self.id,
            signal,
        });
    }

    fn install(&mut self, track: Track) {
        self.cursors.clear();
        self.cursors.resize(track.runs.len(), 0);
        self.owners.clear();
        self.owners.resize(track.strands.len(), 0);
        self.local.clear();
        self.local.resize(track.windows.len(), 0);
        self.applied.clear();
        self.applied.resize(track.strands.len(), 0.0);
        self.track = track;
    }

    fn seal(&mut self, lanes: &mut Lanes, desk: &mut Desk) -> Reply {
        let Some(track) = self.script.bake(lanes, None) else {
            return Reply::REJECTED;
        };
        let playback = self.script.panes[0].playback;
        self.head = Playhead::new(&track, &playback);
        self.install(track);
        self.rank = desk.rank();
        self.born = self.rank;
        self.open = false;
        self.render(lanes, desk);
        Reply::NONE
    }

    fn markers(&self, round: u64, time: i64, entering: bool, desk: &mut Desk) {
        let before = (self.head.round, self.head.time);
        let root = (self.head.last, self.head.current(), entering);
        let step = (root.1 >= root.0, entering);
        for (id, window, mark) in &self.track.markers {
            let hit = if *window == 0 {
                self.head.timing.hits(before, (round, time), step, *mark)
            } else {
                self.track.crossed(*window, root, *mark)
            };
            if hit {
                self.emit(desk, ClipSignal::Marker(*id));
            }
        }
    }

    fn render(&mut self, lanes: &mut Lanes, desk: &mut Desk) {
        let finished = self.head.finished();
        let started = finished || self.head.current() > 0;
        let (round, time) = self.head.sample();
        let entering = started && !self.head.began;
        if entering {
            self.head.began = true;
            self.emit(desk, ClipSignal::Began);
        } else if !started {
            self.head.began = false;
        }
        if started && round != self.head.round {
            self.emit(desk, ClipSignal::Looped(round));
        }
        if !self.track.markers.is_empty() {
            self.markers(round, time, entering, desk);
        }
        self.head.round = round;
        self.head.time = time;
        self.head.last = self.head.current();
        if finished && !self.head.completed {
            self.head.completed = true;
            self.head.stage = Stage::Done;
            self.emit(desk, ClipSignal::Completed);
        } else if finished && self.head.forward && self.head.stage == Stage::Running {
            self.head.stage = Stage::Done;
        } else if !finished {
            self.head.completed = false;
        }
        if !self.head.muted {
            self.draw(time, lanes, desk);
        }
    }

    fn draw(&mut self, time: i64, lanes: &mut Lanes, desk: &mut Desk) {
        let Clip {
            track,
            cursors,
            owners,
            local,
            applied,
            head,
            rank,
            ..
        } = self;
        let rank = if head.began { *rank } else { 0 };
        if let Some(root) = local.first_mut() {
            *root = time;
        }
        for index in 1..track.windows.len() {
            let window = &track.windows[index];
            local[index] = window.map(local[window.parent as usize]);
        }
        for ((strand, owner), share) in track
            .strands
            .iter()
            .zip(owners.iter_mut())
            .zip(applied.iter_mut())
        {
            let first = strand.first as usize;
            let runs = &track.runs[first..first + strand.len as usize];
            let at = Track::find(runs.len(), *owner as usize, time, |index| runs[index].start);
            *owner = at as u32;
            let run = &runs[at];
            let clock = local[run.window as usize];
            let start = run.first as usize;
            let segments = &track.segments[start..start + run.len as usize];
            let cursor = &mut cursors[first + at];
            let index = Track::find(segments.len(), *cursor as usize, clock, |index| {
                segments[index].start
            });
            *cursor = index as u32;
            let value = track.shape(&segments[index], clock);
            let channel = usize::from(strand.channel);
            match strand.composition {
                Composition::None => lanes.put(strand.lane, channel, value),
                Composition::Replace => {
                    if desk.claim(strand.lane, strand.channel, rank) {
                        lanes.put(strand.lane, channel, value);
                    }
                }
                Composition::Blend => {
                    let next = value - strand.origin;
                    if next != *share
                        && let Some(present) = lanes.read(strand.lane, channel)
                    {
                        let sum = present + (next - *share);
                        if sum.is_finite() {
                            lanes.put(strand.lane, channel, sum);
                            *share = next;
                        }
                    }
                }
            }
        }
    }

    fn advance(&mut self, now: Ticks, lanes: &mut Lanes, desk: &mut Desk) {
        let back_home = self
            .head
            .throttle
            .due(now.nanos() as f64, desk.period as f64)
            && self.head.advance(now);
        self.render(lanes, desk);
        if back_home && self.head.stage == Stage::Running {
            self.head.stage = Stage::Done;
            self.emit(desk, ClipSignal::Completed);
        }
    }

    fn withdraw(&mut self, lanes: &mut Lanes) {
        for (strand, share) in self.track.strands.iter().zip(self.applied.iter_mut()) {
            let channel = usize::from(strand.channel);
            if *share != 0.0
                && let Some(present) = lanes.read(strand.lane, channel)
            {
                lanes.put(strand.lane, channel, present - *share);
            }
            *share = 0.0;
        }
    }

    fn rebuild(&mut self, scale: f64, fresh: bool, lanes: &mut Lanes, desk: &mut Desk) -> Reply {
        let previous = self.script.scale;
        self.script.scale = scale;
        self.withdraw(lanes);
        let keep = (!fresh).then_some(&self.track);
        let Some(track) = self.script.bake(lanes, keep) else {
            self.script.scale = previous;
            self.render(lanes, desk);
            return Reply::REJECTED;
        };
        let ratio = scale / previous;
        self.head.position = (self.head.position as f64 * ratio).round() as i64;
        self.head.retime(&track);
        self.head.settle();
        self.install(track);
        self.render(lanes, desk);
        Reply::NONE
    }

    fn restart(&mut self, desk: &mut Desk) {
        self.rank = desk.rank();
        self.applied.fill(0.0);
        self.head.position = -self.head.delay;
        self.head.began = false;
        self.head.completed = false;
        self.head.forward = true;
        self.head.stage = Stage::Running;
        self.head.settle();
    }

    fn author(
        &mut self,
        command: ClipCommand<'_>,
        lanes: &mut Lanes,
        child: Option<&Script>,
    ) -> Reply {
        let script = &mut self.script;
        match command {
            ClipCommand::Add(_, piece, position) => {
                let at = match script.place(position) {
                    Ok(at) => at,
                    Err(reply) => return reply,
                };
                let copy;
                let child = match (piece, child) {
                    (Piece::Spec(spec), _) => match Script::copy(spec) {
                        Some(script) => {
                            copy = script;
                            &copy
                        }
                        None => return Reply::REJECTED,
                    },
                    (Piece::Open(_) | Piece::Sync(_), Some(child)) => child,
                    (Piece::Open(_) | Piece::Sync(_), None) => return Reply::UNKNOWN,
                };
                match child
                    .length(lanes)
                    .and_then(|length| script.graft(child, at, length))
                {
                    Some(()) => Reply::NONE,
                    None => Reply::REJECTED,
                }
            }
            ClipCommand::Label(_, id, position) => match script.place(position) {
                Ok(at) => Script::mark(&mut script.labels, id, at),
                Err(reply) => reply,
            },
            ClipCommand::Marker(_, id, position) => match script.place(position) {
                Ok(_) if script.markers.len() >= Script::MARKS => Reply::REJECTED,
                Ok(at) => {
                    script.markers.push((id, 0, at));
                    Reply::NONE
                }
                Err(reply) => reply,
            },
            _ => Reply::REJECTED,
        }
    }

    fn command(&mut self, command: ClipCommand<'_>, lanes: &mut Lanes, desk: &mut Desk) -> Reply {
        match command {
            ClipCommand::Play(_) => {
                if self.head.stage == Stage::Done || (self.head.finished() && self.head.forward) {
                    self.restart(desk);
                    self.render(lanes, desk);
                } else {
                    self.head.forward = true;
                    if self.head.stage == Stage::Waiting {
                        self.rank = desk.rank();
                    }
                    self.head.stage = Stage::Running;
                    self.head.hold();
                }
                Reply::NONE
            }
            ClipCommand::Pause(_) => {
                if matches!(self.head.stage, Stage::Running | Stage::Waiting) {
                    self.head.stage = Stage::Paused;
                    self.head.hold();
                    self.emit(desk, ClipSignal::Paused);
                }
                Reply::NONE
            }
            ClipCommand::Resume(_) => {
                if matches!(self.head.stage, Stage::Paused | Stage::Waiting) {
                    if self.head.stage == Stage::Waiting {
                        self.rank = desk.rank();
                    }
                    self.head.stage = Stage::Running;
                    self.head.hold();
                }
                Reply::NONE
            }
            ClipCommand::Restart(_) => {
                self.restart(desk);
                self.render(lanes, desk);
                Reply::NONE
            }
            ClipCommand::Reverse(_) => {
                self.head.forward = !self.head.forward;
                if self.head.stage == Stage::Done {
                    self.head.stage = Stage::Running;
                }
                self.head.hold();
                Reply::NONE
            }
            ClipCommand::Seek(_, time) => {
                let Some(time) = Ticks::from_ms(time) else {
                    return Reply::REJECTED;
                };
                self.head.position = time.nanos().clamp(-self.head.delay, self.head.timing.total);
                self.head.hold();
                if self.head.stage == Stage::Done && !self.head.finished() {
                    self.head.stage = Stage::Paused;
                }
                self.render(lanes, desk);
                Reply::NONE
            }
            ClipCommand::Rate(_, speed) => {
                if speed < 0.0 {
                    return Reply::REJECTED;
                }
                self.head.speed = speed;
                self.head.hold();
                Reply::NONE
            }
            ClipCommand::Stretch(_, duration) => {
                if duration <= 0.0
                    || self.head.timing.iteration <= 0
                    || Ticks::from_ms(duration).is_none_or(|ticks| ticks.nanos() < 1)
                {
                    return Reply::REJECTED;
                }
                let basis = self
                    .script
                    .asked
                    .unwrap_or_else(|| Ticks::from_nanos(self.head.timing.iteration).ms());
                let scale = self.script.scale * duration / basis;
                if !scale.is_finite() || scale <= 0.0 {
                    return Reply::REJECTED;
                }
                let reply = self.rebuild(scale, false, lanes, desk);
                if reply == Reply::NONE {
                    self.script.asked = Some(duration);
                }
                reply
            }
            ClipCommand::Refresh(_) => {
                self.script.asked = None;
                self.rebuild(self.script.scale, true, lanes, desk)
            }
            ClipCommand::Complete(_) => {
                if self.head.timing.count == 0 {
                    return Reply::REJECTED;
                }
                self.head.position = self.head.timing.total;
                self.head.forward = true;
                self.head.hold();
                self.render(lanes, desk);
                Reply::NONE
            }
            ClipCommand::Cancel(_) => {
                self.head.stage = Stage::Paused;
                self.head.hold();
                self.emit(desk, ClipSignal::Cancelled);
                Reply::NONE
            }
            ClipCommand::Revert(_) => {
                self.withdraw(lanes);
                for strand in &self.track.strands {
                    if strand.composition != Composition::Blend {
                        lanes.put(strand.lane, usize::from(strand.channel), strand.origin);
                    }
                }
                self.emit(desk, ClipSignal::Cancelled);
                Reply::NONE
            }
            _ => Reply::NONE,
        }
    }
}

/// Command for followers (values chasing a target) and their named states.
#[derive(Clone, Copy, Debug)]
pub enum FollowCommand<'a> {
    /// Creates a follower on a lane channel, or updates the motion and group of the existing one.
    Motion {
        /// Lane the follower writes.
        lane: Handle,
        /// Channel of the lane.
        channel: u8,
        /// How the value moves toward its target.
        motion: Motion,
        /// Group id used by group commands.
        group: u32,
    },
    /// Sets a new target for the follower.
    Set(Handle, f64),
    /// Removes the follower.
    Remove(Handle),
    /// Defines a state with this id as a list of follower targets.
    Define(u32, &'a [(Handle, f64)]),
    /// Sends every follower of the state with this id toward its target.
    Go(u32),
}

impl FollowCommand<'_> {
    /// Command name: `follow.motion`, `follow.set`, `follow.remove`, `state.define` or `state.go`.
    pub fn name(&self) -> &'static str {
        match self {
            FollowCommand::Motion { .. } => "follow.motion",
            FollowCommand::Set(..) => "follow.set",
            FollowCommand::Remove(_) => "follow.remove",
            FollowCommand::Define(..) => "state.define",
            FollowCommand::Go(_) => "state.go",
        }
    }

    /// True when every number in the command is finite and valid.
    pub fn finite(&self) -> bool {
        match self {
            FollowCommand::Motion { motion, .. } => motion.finite(),
            FollowCommand::Set(_, target) => target.is_finite(),
            FollowCommand::Define(_, entries) => {
                entries.iter().all(|(_, target)| target.is_finite())
            }
            FollowCommand::Remove(_) | FollowCommand::Go(_) => true,
        }
    }
}

/// Command applied to every clip and follower of a group id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupCommand {
    /// Pauses the group.
    Pause(u32),
    /// Resumes the group.
    Resume(u32),
    /// Reverts the group to its start values.
    Revert(u32),
    /// Removes the group's members.
    Remove(u32),
}

impl GroupCommand {
    /// Command name: `group.pause`, `group.resume`, `group.revert` or `group.remove`.
    pub fn name(&self) -> &'static str {
        match self {
            GroupCommand::Pause(_) => "group.pause",
            GroupCommand::Resume(_) => "group.resume",
            GroupCommand::Revert(_) => "group.revert",
            GroupCommand::Remove(_) => "group.remove",
        }
    }

    fn group(&self) -> u32 {
        match self {
            GroupCommand::Pause(group)
            | GroupCommand::Resume(group)
            | GroupCommand::Revert(group)
            | GroupCommand::Remove(group) => *group,
        }
    }
}

/// Default settings used to build tracks and playback within one group.
#[derive(Clone, Copy, Debug)]
pub struct Defaults {
    /// Group id given to created playbacks.
    pub group: u32,
    /// Track duration in milliseconds.
    pub duration: f64,
    /// Track delay in milliseconds.
    pub delay: f64,
    /// Track easing.
    pub easing: Easing,
    /// Track composition.
    pub composition: Composition,
    /// Base playback settings; its group is replaced by `Defaults::group`.
    pub playback: Playback,
}

impl Default for Defaults {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Defaults {
    /// Creates the track defaults of `TrackSpec` for the given group.
    pub fn new(group: u32) -> Self {
        Self {
            group,
            duration: TrackSpec::DURATION_MS,
            delay: 0.0,
            easing: TrackSpec::EASING,
            composition: Composition::Replace,
            playback: Playback {
                group,
                ..Playback::default()
            },
        }
    }

    /// Builds a track over `lanes` and `keys` with these duration, delay, easing and composition.
    pub fn track<'a>(&self, lanes: &'a [Handle], keys: &'a [Key]) -> TrackSpec<'a> {
        TrackSpec::new(lanes, keys)
            .lasting(self.duration)
            .after(self.delay)
            .eased(self.easing)
            .composed(self.composition)
    }

    /// Playback settings with the group of these defaults.
    pub fn playback(&self) -> Playback {
        Playback {
            group: self.group,
            ..self.playback
        }
    }
}

/// A lane value that moves toward a target with a given motion.
#[derive(Debug)]
pub struct Follower {
    lane: Handle,
    channel: u8,
    motion: Motion,
    animate: Animate,
    origin: f64,
    since: Option<Ticks>,
    rank: u64,
    group: u32,
    paused: bool,
}

impl Follower {
    /// Current target value.
    pub fn target(&self) -> f64 {
        self.animate.to()
    }

    /// Current velocity in units per second; 0 when not running.
    pub fn velocity(&self) -> f64 {
        self.animate.velocity()
    }

    /// True while the value is moving and the follower is not paused.
    pub fn moving(&self) -> bool {
        self.animate.is_running() && !self.paused
    }

    fn aim(&mut self, target: f64, present: f64, desk: &mut Desk) {
        self.rank = desk.rank();
        if self.animate.is_running() {
            let value = self.animate.value();
            self.animate.retarget(value, target);
        } else {
            self.animate.start(present, target, self.motion);
            self.since = None;
        }
    }

    fn advance(&mut self, now: Ticks, lanes: &mut Lanes, desk: &mut Desk) {
        let Some(since) = self.since.replace(now) else {
            return;
        };
        let seconds = now.minus(since).nanos().max(0) as f64 * 1e-9;
        if let Some(step) = self.animate.advance(seconds)
            && desk.claim(self.lane, self.channel, self.rank)
        {
            lanes.put(self.lane, usize::from(self.channel), step.value);
        }
        if !self.animate.is_running() {
            self.since = None;
        }
    }
}

#[derive(Debug)]
struct Bundle {
    id: u32,
    targets: Vec<(Handle, f64)>,
}

#[derive(Debug)]
struct Followers {
    followers: Slots<Follower>,
    bundles: Vec<Bundle>,
    places: Vec<u32>,
}

impl Followers {
    const LIMIT: usize = 65_536;
    const STATES: usize = 4096;
    const TARGETS: usize = 4096;

    const fn new() -> Self {
        Self {
            followers: Slots::new(Self::LIMIT),
            bundles: Vec::new(),
            places: Vec::new(),
        }
    }

    fn place(lane: Handle, channel: u8) -> usize {
        lane.index() as usize * Lanes::WIDTH + usize::from(channel)
    }

    fn find(&self, lane: Handle, channel: u8) -> Option<usize> {
        let index = self
            .places
            .get(Self::place(lane, channel))?
            .checked_sub(1)? as usize;
        self.followers
            .peek(index)
            .is_some_and(|follower| follower.lane == lane && follower.channel == channel)
            .then_some(index)
    }

    fn release(&mut self, handle: Handle) -> Option<Follower> {
        let follower = self.followers.remove(handle)?;
        let place = Self::place(follower.lane, follower.channel);
        if self.places.get(place) == Some(&(handle.index() + 1)) {
            self.places[place] = 0;
        }
        Some(follower)
    }

    fn dispatch(
        &mut self,
        command: FollowCommand<'_>,
        lanes: &mut Lanes,
        desk: &mut Desk,
    ) -> Reply {
        match command {
            FollowCommand::Motion {
                lane,
                channel,
                motion,
                group,
            } => self.create(lane, channel, motion, group, lanes),
            FollowCommand::Set(handle, target) => self.aim(handle, target, lanes, desk),
            FollowCommand::Remove(handle) => match self.release(handle) {
                Some(_) => Reply::NONE,
                None => Reply::UNKNOWN,
            },
            FollowCommand::Define(id, targets) => self.define(id, targets),
            FollowCommand::Go(id) => {
                let Some(at) = self.bundles.iter().position(|bundle| bundle.id == id) else {
                    return Reply::UNKNOWN;
                };
                for index in 0..self.bundles[at].targets.len() {
                    let (handle, target) = self.bundles[at].targets[index];
                    self.aim(handle, target, lanes, desk);
                }
                Reply::NONE
            }
        }
    }

    fn create(
        &mut self,
        lane: Handle,
        channel: u8,
        motion: Motion,
        group: u32,
        lanes: &Lanes,
    ) -> Reply {
        let Some(present) = lanes.read(lane, usize::from(channel)) else {
            return Reply::UNKNOWN;
        };
        let motion = motion.settled();
        if let Some(index) = self.find(lane, channel) {
            if let Some(follower) = self.followers.at_mut(index) {
                follower.motion = motion;
                follower.group = group;
            }
            return match self.followers.handle(index) {
                Some(handle) => Reply::created(handle.raw()),
                None => Reply::UNKNOWN,
            };
        }
        let follower = Follower {
            lane,
            channel,
            motion,
            animate: Animate::default(),
            origin: present,
            since: None,
            rank: 0,
            group,
            paused: false,
        };
        let Some(handle) = self.followers.insert(follower) else {
            return Reply::REJECTED;
        };
        let place = Self::place(lane, channel);
        if place >= self.places.len() {
            self.places.resize(place + 1, 0);
        }
        self.places[place] = handle.index() + 1;
        Reply::created(handle.raw())
    }

    fn aim(&mut self, handle: Handle, target: f64, lanes: &Lanes, desk: &mut Desk) -> Reply {
        let Some(index) = self.followers.slot(handle) else {
            return Reply::UNKNOWN;
        };
        let Some(follower) = self.followers.at_mut(index) else {
            return Reply::UNKNOWN;
        };
        match lanes.read(follower.lane, usize::from(follower.channel)) {
            Some(present) => {
                follower.aim(target, present, desk);
                Reply::NONE
            }
            None => Reply::UNKNOWN,
        }
    }

    fn define(&mut self, id: u32, targets: &[(Handle, f64)]) -> Reply {
        let at = self.bundles.iter().position(|bundle| bundle.id == id);
        if targets.is_empty() {
            return match at {
                Some(at) => {
                    self.bundles.swap_remove(at);
                    Reply::NONE
                }
                None => Reply::UNKNOWN,
            };
        }
        if targets.len() > Self::TARGETS || (at.is_none() && self.bundles.len() >= Self::STATES) {
            return Reply::REJECTED;
        }
        let targets = targets.to_vec();
        match at {
            Some(at) => self.bundles[at].targets = targets,
            None => self.bundles.push(Bundle { id, targets }),
        }
        Reply::NONE
    }

    fn group(&mut self, command: GroupCommand, lanes: &mut Lanes) {
        for index in 0..self.followers.span() {
            let Some(follower) = self.followers.at_mut(index) else {
                continue;
            };
            if follower.group != command.group() {
                continue;
            }
            match command {
                GroupCommand::Pause(_) => follower.paused = true,
                GroupCommand::Resume(_) => {
                    follower.paused = false;
                    follower.since = None;
                }
                GroupCommand::Revert(_) | GroupCommand::Remove(_) => {
                    if matches!(command, GroupCommand::Revert(_)) {
                        lanes.put(
                            follower.lane,
                            usize::from(follower.channel),
                            follower.origin,
                        );
                    }
                    if let Some(handle) = self.followers.handle(index) {
                        self.release(handle);
                    }
                }
            }
        }
    }

    fn frame(&mut self, now: Ticks, lanes: &mut Lanes, desk: &mut Desk) {
        for index in 0..self.followers.span() {
            if let Some(follower) = self.followers.at_mut(index)
                && follower.moving()
            {
                follower.advance(now, lanes, desk);
            }
        }
    }

    fn running(&self) -> bool {
        (0..self.followers.span())
            .any(|index| self.followers.peek(index).is_some_and(Follower::moving))
    }
}

#[derive(Debug)]
pub(crate) struct Clips {
    clips: Slots<Clip>,
    followers: Followers,
    desk: Desk,
}

impl Clips {
    pub const LIMIT: usize = 65_536;

    pub(crate) const fn new() -> Self {
        Self {
            clips: Slots::new(Self::LIMIT),
            followers: Followers::new(),
            desk: Desk {
                claims: Vec::new(),
                epoch: 0,
                ranks: 0,
                outbox: Vec::new(),
                period: 0,
                last: None,
            },
        }
    }

    pub(crate) fn dispatch(&mut self, command: ClipCommand<'_>, lanes: &mut Lanes) -> Reply {
        self.desk.begin();
        let Some(handle) = command.clip() else {
            return match command {
                ClipCommand::Create(spec) => match Script::copy(spec) {
                    Some(script) => self.insert(Clip::new(script, false), lanes),
                    None => Reply::REJECTED,
                },
                ClipCommand::Open(playback) => {
                    self.insert(Clip::new(Script::open(playback), true), lanes)
                }
                _ => Reply::REJECTED,
            };
        };
        let Some(index) = self.clips.slot(handle) else {
            return Reply::UNKNOWN;
        };
        let open = self.clips.peek(index).is_some_and(Clip::is_open);
        if open != command.authoring() && !matches!(command, ClipCommand::Remove(_)) {
            return Reply::REJECTED;
        }
        if let ClipCommand::Add(_, Piece::Open(child) | Piece::Sync(child), _) = command {
            return self.nest(index, handle, child, command, lanes);
        }
        let Some(clip) = self.clips.at_mut(index) else {
            return Reply::UNKNOWN;
        };
        let reply = match command {
            ClipCommand::Seal(_) => clip.seal(lanes, &mut self.desk),
            ClipCommand::Add(..) | ClipCommand::Label(..) | ClipCommand::Marker(..) => {
                clip.author(command, lanes, None)
            }
            _ => clip.command(command, lanes, &mut self.desk),
        };
        if matches!(command, ClipCommand::Revert(_) | ClipCommand::Remove(_)) {
            self.clips.remove(handle);
        }
        reply
    }

    pub(crate) fn follow(&mut self, command: FollowCommand<'_>, lanes: &mut Lanes) -> Reply {
        self.desk.begin();
        self.followers.dispatch(command, lanes, &mut self.desk)
    }

    pub(crate) fn group(&mut self, command: GroupCommand, lanes: &mut Lanes) -> Reply {
        let group = command.group();
        if group == 0 {
            return Reply::REJECTED;
        }
        self.followers.group(command, lanes);
        let mut members: Vec<(u64, Handle)> = (0..self.clips.span())
            .filter_map(|index| {
                let clip = self
                    .clips
                    .peek(index)
                    .filter(|clip| clip.script.group() == group)?;
                Some((clip.born, self.clips.handle(index)?))
            })
            .collect();
        if matches!(command, GroupCommand::Revert(_)) {
            members.sort_unstable_by_key(|member| std::cmp::Reverse(member.0));
        }
        for (_, handle) in members {
            let order = match command {
                GroupCommand::Pause(_) => ClipCommand::Pause(handle),
                GroupCommand::Resume(_) => ClipCommand::Resume(handle),
                GroupCommand::Revert(_) if self.clips.get(handle).is_some_and(Clip::is_open) => {
                    ClipCommand::Remove(handle)
                }
                GroupCommand::Revert(_) => ClipCommand::Revert(handle),
                GroupCommand::Remove(_) => ClipCommand::Remove(handle),
            };
            self.dispatch(order, lanes);
        }
        Reply::NONE
    }

    pub(crate) fn follower(&self, handle: Handle) -> Option<&Follower> {
        self.followers.followers.get(handle)
    }

    pub(crate) fn scrub(&mut self, handle: Handle, progress: f64, lanes: &mut Lanes) {
        let Some(clip) = self.clips.get(handle) else {
            return;
        };
        let head = clip.playhead();
        let length = head.duration().unwrap_or_else(|| head.iteration());
        let time = length * progress;
        if Ticks::from_ms(time).is_none() {
            return;
        }
        if clip.running() {
            self.dispatch(ClipCommand::Pause(handle), lanes);
        }
        self.dispatch(ClipCommand::Seek(handle, time), lanes);
    }

    pub(crate) fn cue(&mut self, handle: Handle, cue: Cue, lanes: &mut Lanes) {
        let command = match cue {
            Cue::None => return,
            Cue::Play => ClipCommand::Play(handle),
            Cue::Pause => ClipCommand::Pause(handle),
            Cue::Resume => ClipCommand::Resume(handle),
            Cue::Restart => ClipCommand::Restart(handle),
            Cue::Reverse => ClipCommand::Reverse(handle),
            Cue::Complete => ClipCommand::Complete(handle),
            Cue::Revert => ClipCommand::Revert(handle),
        };
        self.dispatch(command, lanes);
    }

    fn nest(
        &mut self,
        index: usize,
        handle: Handle,
        child: Handle,
        command: ClipCommand<'_>,
        lanes: &mut Lanes,
    ) -> Reply {
        if child == handle {
            return Reply::REJECTED;
        }
        let Some(inner) = self.clips.get(child) else {
            return Reply::UNKNOWN;
        };
        let syncing = matches!(command, ClipCommand::Add(_, Piece::Sync(_), _));
        if !inner.open && !syncing {
            return Reply::REJECTED;
        }
        let script = inner.script.clone();
        let Some(clip) = self.clips.at_mut(index) else {
            return Reply::UNKNOWN;
        };
        let reply = clip.author(command, lanes, Some(&script));
        if reply.is_none() {
            if let Some(inner) = self
                .clips
                .slot(child)
                .and_then(|slot| self.clips.at_mut(slot))
            {
                inner.withdraw(lanes);
            }
            self.clips.remove(child);
        }
        reply
    }

    fn insert(&mut self, clip: Clip, lanes: &mut Lanes) -> Reply {
        let open = clip.open;
        let Some(handle) = self.clips.insert(clip) else {
            return Reply::REJECTED;
        };
        let Some(clip) = self.clips.at_mut(handle.index() as usize) else {
            return Reply::UNKNOWN;
        };
        clip.id = handle;
        if !open && !clip.seal(lanes, &mut self.desk).is_none() {
            self.clips.remove(handle);
            return Reply::REJECTED;
        }
        Reply::created(handle.raw())
    }

    pub(crate) fn frame(&mut self, now: Ticks, lanes: &mut Lanes) {
        self.desk.begin();
        self.desk.period = self.desk.last.map_or(0, |last| now.minus(last).nanos());
        self.desk.last = Some(now);
        self.followers.frame(now, lanes, &mut self.desk);
        for index in 0..self.clips.span() {
            if let Some(clip) = self.clips.at_mut(index)
                && clip.head.stage == Stage::Running
            {
                clip.advance(now, lanes, &mut self.desk);
            }
        }
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&Clip> {
        self.clips.get(handle)
    }

    pub(crate) fn running(&self) -> bool {
        self.followers.running()
            || (0..self.clips.span()).any(|index| {
                self.clips
                    .peek(index)
                    .is_some_and(|clip| clip.head.stage == Stage::Running && clip.head.speed > 0.0)
            })
    }

    pub(crate) fn capacity(&self) -> usize {
        self.desk.outbox.capacity()
    }

    pub(crate) fn drain(&mut self) -> std::vec::Drain<'_, ClipEvent> {
        self.desk.outbox.drain(..)
    }

    pub(crate) fn spill(&mut self, spill: &mut Spill) {
        spill.trim(&mut self.desk.outbox);
    }
}

/// Sample point of a baked curve.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Position within one iteration, 0..1.
    pub offset: f64,
    /// Value at this position.
    pub value: f64,
    /// Easing used from this sample to the next.
    pub easing: Easing,
}

/// Direction of play of a baked clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// Every iteration plays forward.
    Normal,
    /// Every iteration plays backward.
    Reverse,
    /// Iterations alternate, starting forward.
    Alternate,
    /// Iterations alternate, starting backward.
    AlternateReverse,
}

#[derive(Clone, Copy, Debug)]
struct Knot {
    time: i64,
    value: f64,
    easing: Easing,
    open: Option<(Option<usize>, f64)>,
}

/// Sampled approximation of one lane channel of a sealed clip, with its timing.
#[derive(Debug)]
pub struct Bake {
    samples: Vec<Sample>,
    duration: f64,
    delay: f64,
    gap: f64,
    repeat: Repeat,
    heading: Sense,
    composition: Composition,
    origin: f64,
    error: f64,
}

impl Bake {
    /// Maximum number of samples: 4096.
    pub const LIMIT: usize = 4096;
    /// Maximum number of probe points when measuring the error between two samples.
    pub const PROBES: i64 = 128;
    const SPREAD: f64 = 0.618_033_988_749_894_9;

    /// Bakes a lane channel of `clip` into at most `limit` samples (2 to `Bake::LIMIT`) aiming at deviation within `tolerance`; `None` for open clips, invalid arguments, zero speed, unknown lane or non-finite values.
    pub fn of(
        clip: &Clip,
        lane: Handle,
        channel: u8,
        tolerance: f64,
        limit: usize,
    ) -> Option<Bake> {
        let usable = tolerance.is_finite() && tolerance > 0.0;
        if clip.open || !usable || !(2..=Self::LIMIT).contains(&limit) {
            return None;
        }
        let track = &clip.track;
        let strand = track.strand(lane, channel)?;
        let timing = track.windows.first()?.timing;
        let speed = clip.head.speed;
        if speed <= 0.0 {
            return None;
        }
        let (duration, delay, gap) = (
            Self::real(timing.iteration, speed)?,
            Self::real(track.delay, speed)?,
            Self::real(timing.gap, speed)?,
        );
        let mut knots = Self::skeleton(track, strand, &timing, limit)?;
        for at in 0..knots.len().saturating_sub(1) {
            if let Some((source, _)) = knots[at].open {
                let error =
                    Self::measure(track, strand, &timing, source, &knots[at], &knots[at + 1])?;
                knots[at].open = Some((source, error));
            }
        }
        let error = Self::refine(&mut knots, track, strand, &timing, tolerance, limit)?;
        let whole = timing.iteration;
        let last = knots.len() - 1;
        let samples = knots
            .iter()
            .enumerate()
            .map(|(index, knot)| Sample {
                offset: if whole > 0 {
                    knot.time as f64 / whole as f64
                } else if index == last {
                    1.0
                } else {
                    0.0
                },
                value: knot.value,
                easing: knot.easing,
            })
            .collect();
        Some(Bake {
            samples,
            duration,
            delay,
            gap,
            repeat: timing.repeat(),
            heading: timing.sense(),
            composition: strand.composition,
            origin: strand.origin,
            error,
        })
    }

    fn real(nanos: i64, speed: f64) -> Option<f64> {
        let ms = Ticks::from_nanos(nanos).ms() / speed;
        ms.is_finite().then_some(ms)
    }

    fn read(
        track: &Track,
        strand: &Strand,
        timing: &Timing,
        source: Option<usize>,
        time: i64,
    ) -> Option<f64> {
        let value = match source {
            Some(index) => track.shape(&track.segments[index], time),
            None => track.value(strand, timing.warp(time)),
        };
        value.is_finite().then_some(value)
    }

    fn push(knots: &mut Vec<Knot>, knot: Knot) {
        match knots.last_mut() {
            Some(last) if last.time == knot.time && last.value == knot.value => *last = knot,
            _ => knots.push(knot),
        }
    }

    fn still(time: i64, value: f64) -> Knot {
        Knot {
            time,
            value,
            easing: Easing::Linear,
            open: None,
        }
    }

    fn skeleton(
        track: &Track,
        strand: &Strand,
        timing: &Timing,
        limit: usize,
    ) -> Option<Vec<Knot>> {
        let whole = timing.iteration;
        if whole <= 0 {
            let value = Self::read(track, strand, timing, None, 0)?;
            return Some(vec![Self::still(0, value); 2]);
        }
        let runs = track.runs(strand);
        let plain = timing.easing.is_none() && runs.iter().all(|run| run.window == 0);
        let mut knots = Vec::new();
        if !plain {
            for time in [0, whole] {
                let value = Self::read(track, strand, timing, None, time)?;
                knots.push(Self::still(time, value));
            }
            knots[0].open = Some((None, 0.0));
            return Some(knots);
        }
        for run in runs {
            let first = run.first as usize;
            for index in first..first + run.len as usize {
                let segment = &track.segments[index];
                let end = segment.start + segment.span;
                let from = Self::read(track, strand, timing, Some(index), segment.start)?;
                let to = Self::read(track, strand, timing, Some(index), end)?;
                let reached = knots.last().map(|knot: &Knot| (knot.time, knot.value));
                match reached {
                    None if segment.start > 0 => Self::push(&mut knots, Self::still(0, from)),
                    Some((time, value)) if time < segment.start => {
                        Self::push(&mut knots, Self::still(segment.start, value));
                    }
                    _ => {}
                }
                let direct = segment.rules.1 == 0
                    && matches!(
                        segment.easing,
                        Easing::Linear | Easing::Bezier(_) | Easing::Steps(..)
                    );
                let mut enter = Self::still(segment.start, from);
                if segment.span > 0 {
                    if direct {
                        enter.easing = segment.easing;
                    } else {
                        enter.open = Some((Some(index), 0.0));
                    }
                }
                Self::push(&mut knots, enter);
                Self::push(&mut knots, Self::still(end, to));
                if knots.len() > limit {
                    return None;
                }
            }
        }
        let (time, value) = knots.last().map(|knot| (knot.time, knot.value))?;
        if time < whole || knots.len() < 2 {
            Self::push(&mut knots, Self::still(whole, value));
            if knots.len() < 2 {
                knots.push(Self::still(whole, value));
            }
        }
        (knots.len() <= limit).then_some(knots)
    }

    fn measure(
        track: &Track,
        strand: &Strand,
        timing: &Timing,
        source: Option<usize>,
        left: &Knot,
        right: &Knot,
    ) -> Option<f64> {
        let width = right.time - left.time;
        let inner = width - 1;
        let mut worst = 0.0f64;
        for number in 0..inner.clamp(0, Self::PROBES) {
            let time = if inner <= Self::PROBES {
                left.time + 1 + number
            } else {
                let share = ((number + 1) as f64 * Self::SPREAD).fract();
                left.time + 1 + ((share * inner as f64) as i64).min(inner - 1)
            };
            let chord = Maths::lerp(
                left.value,
                right.value,
                (time - left.time) as f64 / width as f64,
            );
            let off = (Self::read(track, strand, timing, source, time)? - chord).abs();
            worst = worst.max(off.min(f64::MAX));
        }
        Some(worst)
    }

    fn leap(
        track: &Track,
        strand: &Strand,
        timing: &Timing,
        source: Option<usize>,
        left: &Knot,
        right: &Knot,
        tolerance: f64,
    ) -> Option<Option<[i64; 2]>> {
        let (mut low, mut high) = ((left.time, left.value), (right.time, right.value));
        while high.0 - low.0 > 1 {
            let time = low.0 + (high.0 - low.0) / 2;
            let value = Self::read(track, strand, timing, source, time)?;
            if (value - low.1).abs() > (high.1 - value).abs() {
                high = (time, value);
            } else {
                low = (time, value);
            }
        }
        Some(((high.1 - low.1).abs() > tolerance).then_some([low.0, high.0]))
    }

    fn refine(
        knots: &mut Vec<Knot>,
        track: &Track,
        strand: &Strand,
        timing: &Timing,
        tolerance: f64,
        limit: usize,
    ) -> Option<f64> {
        loop {
            let mut worst: Option<(usize, Option<usize>, f64)> = None;
            for (at, knot) in knots.iter().enumerate() {
                if let Some((source, error)) = knot.open
                    && worst.is_none_or(|(_, _, most)| error > most)
                {
                    worst = Some((at, source, error));
                }
            }
            let Some((at, source, error)) = worst else {
                return Some(0.0);
            };
            if error <= tolerance || knots.len() >= limit {
                return Some(error);
            }
            let (left, right) = (knots[at], knots[at + 1]);
            let inside = |time: &i64| left.time < *time && *time < right.time;
            let middle = left.time + (right.time - left.time) / 2;
            let mut cuts: Vec<i64> =
                match Self::leap(track, strand, timing, source, &left, &right, tolerance)? {
                    Some(edges) => edges.into_iter().filter(inside).collect(),
                    None => vec![middle],
                };
            if cuts.is_empty() || knots.len() + cuts.len() > limit {
                cuts = vec![middle];
            }
            let mut fresh = Vec::with_capacity(cuts.len());
            for time in cuts {
                let value = Self::read(track, strand, timing, source, time)?;
                fresh.push(Knot {
                    time,
                    value,
                    easing: Easing::Linear,
                    open: Some((source, 0.0)),
                });
            }
            let count = fresh.len();
            knots.splice(at + 1..at + 1, fresh);
            for index in at..=at + count {
                let error = Self::measure(
                    track,
                    strand,
                    timing,
                    source,
                    &knots[index],
                    &knots[index + 1],
                )?;
                knots[index].open = Some((source, error));
            }
        }
    }

    /// Samples in time order.
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    /// Length of one iteration in milliseconds, scaled by the clip speed.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Start delay in milliseconds, scaled by the clip speed.
    pub fn delay(&self) -> f64 {
        self.delay
    }

    /// Pause between repetitions in milliseconds, scaled by the clip speed.
    pub fn gap(&self) -> f64 {
        self.gap
    }

    /// Repetition after the first run.
    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    /// Direction of play.
    pub fn heading(&self) -> Sense {
        self.heading
    }

    /// Composition of the baked track.
    pub fn composition(&self) -> Composition {
        self.composition
    }

    /// Value the lane held when the clip was sealed.
    pub fn origin(&self) -> f64 {
        self.origin
    }

    /// Largest measured deviation of the samples from the clip, in value units.
    pub fn error(&self) -> f64 {
        self.error
    }
}

/// Output format of an [`Export`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// CSS `@property` and `@keyframes` rules with the easing as `linear()` where one iteration runs forward, else explicit keyframe stops.
    Css,
    /// Web Animations JSON: per strand a keyframe list and the options for `Element.animate`.
    Waapi,
    /// Tab separated table: the offset and one column of values per strand.
    Table,
}

impl ExportFormat {
    /// Reads `css`, `waapi` or `table`; [`Invalid`] for any other text.
    pub fn parse(text: &str) -> Result<ExportFormat, Invalid> {
        match text {
            "css" => Ok(ExportFormat::Css),
            "waapi" => Ok(ExportFormat::Waapi),
            "table" => Ok(ExportFormat::Table),
            _ => Err(Invalid("export format")),
        }
    }
}

/// A sealed clip sampled at evenly spaced points of one iteration, ready to be written as CSS, Web Animations JSON or a table.
///
/// Every value comes from the same path playback uses (window clock, run, segment, rules, playback easing), so it equals the value a played clip writes at that time.
#[derive(Debug)]
pub struct Export {
    clip: Handle,
    samples: usize,
    strands: Vec<(Handle, u8)>,
    values: Vec<Vec<f64>>,
    duration: f64,
    delay: f64,
    repeat: Repeat,
    heading: Sense,
}

impl Export {
    /// Maximum number of intervals, which is one less than the number of sample points: 4096.
    pub const LIMIT: usize = 4096;
    /// Maximum number of sampled values over all strands: 1,048,576.
    pub const CELLS: usize = 1_048_576;
    /// Maximum length of written output in bytes: 4,194,304.
    pub const BYTES: usize = 4_194_304;
    const TOO_LARGE: Invalid = Invalid("export too large");

    /// Samples every strand of `clip` at `intervals` (1 to `Export::LIMIT`) equal steps of one iteration, so at `intervals + 1` points. [`Invalid`] for open clips, a bad count, zero speed, a gap between repeats, non-finite values or more than `Export::CELLS` values.
    pub fn of(clip: &Clip, intervals: usize) -> Result<Export, Invalid> {
        if clip.open {
            return Err(Invalid("export of an open clip"));
        }
        if !(1..=Self::LIMIT).contains(&intervals) {
            return Err(Invalid("export samples"));
        }
        let track = &clip.track;
        let timing = track.windows.first().ok_or(Invalid("export clip"))?.timing;
        let speed = clip.head.speed;
        if speed <= 0.0 || !speed.is_finite() {
            return Err(Invalid("export speed"));
        }
        if timing.count != 1 && timing.gap != 0 {
            return Err(Invalid("export gap between repeats"));
        }
        if track.strands.is_empty() {
            return Err(Invalid("export without strands"));
        }
        let points = intervals + 1;
        if track.strands.len().saturating_mul(points) > Self::CELLS {
            return Err(Self::TOO_LARGE);
        }
        let real = |nanos: i64| Bake::real(nanos, speed).ok_or(Invalid("export time"));
        let (duration, delay) = (real(timing.iteration)?, real(track.delay)?);
        let mut values = Vec::with_capacity(track.strands.len());
        for strand in &track.strands {
            let mut column = Vec::with_capacity(points);
            for point in 0..points {
                let time =
                    (i128::from(timing.iteration) * point as i128 / intervals as i128) as i64;
                let value = track.value(strand, timing.warp(time));
                if !value.is_finite() {
                    return Err(Invalid("export value"));
                }
                column.push(value);
            }
            values.push(column);
        }
        Ok(Export {
            clip: clip.id,
            samples: intervals,
            strands: track
                .strands
                .iter()
                .map(|strand| (strand.lane, strand.channel))
                .collect(),
            values,
            duration,
            delay,
            repeat: timing.repeat(),
            heading: timing.sense(),
        })
    }

    /// Number of equal steps; there is one more sample point.
    pub fn intervals(&self) -> usize {
        self.samples
    }

    /// Number of strands, each one lane channel.
    pub fn strands(&self) -> usize {
        self.strands.len()
    }

    /// Lane and channel of a strand.
    pub fn target(&self, strand: usize) -> Option<(Handle, u8)> {
        self.strands.get(strand).copied()
    }

    /// Sampled values of a strand, one per sample point.
    pub fn values(&self, strand: usize) -> Option<&[f64]> {
        self.values.get(strand).map(Vec::as_slice)
    }

    /// Writes the samples in `format`; [`Invalid`] if the text would pass `Export::BYTES`.
    pub fn write(&self, format: ExportFormat) -> Result<String, Invalid> {
        match format {
            ExportFormat::Css => self.css(),
            ExportFormat::Waapi => self.waapi(),
            ExportFormat::Table => self.table(),
        }
    }

    fn property(&self, strand: usize) -> String {
        let (lane, channel) = self.strands[strand];
        format!("--ruanim-{}-{channel}", lane.raw())
    }

    fn name(&self, strand: usize) -> String {
        let (lane, channel) = self.strands[strand];
        format!("ruanim-{}-{}-{channel}", self.clip.raw(), lane.raw())
    }

    fn percent(&self, point: usize) -> String {
        format!("{}%", point as f64 * 100.0 / self.samples as f64)
    }

    fn iterations(&self) -> Option<u64> {
        match self.repeat {
            Repeat::Endless => None,
            Repeat::Times(extra) => Some(u64::from(extra) + 1),
        }
    }

    fn direction(&self) -> &'static str {
        match self.heading {
            Sense::Normal => "normal",
            Sense::Reverse => "reverse",
            Sense::Alternate => "alternate",
            Sense::AlternateReverse => "alternate-reverse",
        }
    }

    fn full(&self, text: &str) -> Result<(), Invalid> {
        if text.len() > Self::BYTES {
            Err(Self::TOO_LARGE)
        } else {
            Ok(())
        }
    }

    fn css(&self) -> Result<String, Invalid> {
        let mut out = String::new();
        let count = self
            .iterations()
            .map_or_else(|| "infinite".to_owned(), |count| count.to_string());
        for strand in 0..self.strands.len() {
            let column = &self.values[strand];
            let (first, last) = (column[0], column[self.samples]);
            let property = self.property(strand);
            let name = self.name(strand);
            let eased = self.heading == Sense::Normal && first != last;
            out.push_str(&format!(
                "@property {property} {{ syntax: \"<number>\"; inherits: false; initial-value: {first}; }}\n"
            ));
            out.push_str(&format!("@keyframes {name} {{\n"));
            if eased {
                out.push_str(&format!(
                    "  from {{ {property}: {first}; }}\n  to {{ {property}: {last}; }}\n"
                ));
            } else {
                for (point, value) in column.iter().enumerate() {
                    out.push_str(&format!(
                        "  {} {{ {property}: {value}; }}\n",
                        self.percent(point)
                    ));
                }
            }
            out.push_str("}\n");
            let easing = if eased {
                let span = last - first;
                let stops: Vec<String> = column
                    .iter()
                    .map(|value| ((value - first) / span + 0.0).to_string())
                    .collect();
                format!("linear({})", stops.join(", "))
            } else {
                "linear".to_owned()
            };
            out.push_str(&format!(
                ".{name} {{ animation-name: {name}; animation-duration: {}ms; animation-delay: {}ms; animation-iteration-count: {count}; animation-direction: {}; animation-fill-mode: both; animation-timing-function: {easing}; }}\n",
                self.duration,
                self.delay,
                self.direction(),
            ));
            self.full(&out)?;
        }
        Ok(out)
    }

    fn waapi(&self) -> Result<String, Invalid> {
        let object = |fields: Vec<(&str, Json)>| {
            Json::Object(
                fields
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
            )
        };
        let iterations = self.iterations().map_or_else(
            || Json::Text("Infinity".into()),
            |count| Json::Number(count as f64),
        );
        let mut tracks = Vec::with_capacity(self.strands.len());
        let mut size = 0;
        for strand in 0..self.strands.len() {
            let property = self.property(strand);
            let keyframes = self.values[strand]
                .iter()
                .enumerate()
                .map(|(point, value)| {
                    object(vec![
                        ("offset", Json::Number(point as f64 / self.samples as f64)),
                        (property.as_str(), Json::Number(*value)),
                    ])
                })
                .collect();
            let (lane, channel) = self.strands[strand];
            let track = object(vec![
                ("lane", Json::Text(lane.raw().to_string())),
                ("channel", Json::Number(f64::from(channel))),
                ("property", Json::Text(property.clone())),
                ("keyframes", Json::List(keyframes)),
                (
                    "options",
                    object(vec![
                        ("duration", Json::Number(self.duration)),
                        ("delay", Json::Number(self.delay)),
                        ("iterations", iterations.clone()),
                        ("direction", Json::Text(self.direction().into())),
                        ("fill", Json::Text("both".into())),
                        ("easing", Json::Text("linear".into())),
                    ]),
                ),
            ]);
            size += track.written().len();
            if size > Self::BYTES {
                return Err(Self::TOO_LARGE);
            }
            tracks.push(track);
        }
        Ok(object(vec![
            ("clip", Json::Text(self.clip.raw().to_string())),
            ("tracks", Json::List(tracks)),
        ])
        .written())
    }

    fn table(&self) -> Result<String, Invalid> {
        let mut out = String::from("offset");
        for (lane, channel) in &self.strands {
            out.push_str(&format!("\t{}.{channel}", lane.raw()));
        }
        out.push('\n');
        for point in 0..=self.samples {
            out.push_str(&(point as f64 / self.samples as f64).to_string());
            for column in &self.values {
                out.push('\t');
                out.push_str(&column[point].to_string());
            }
            out.push('\n');
            self.full(&out)?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::tests::Reference;
    use crate::base::{Bezier, Jump, Kind, LaneCommand, Spring, Tempo};

    struct Bench {
        lanes: Lanes,
        clips: Clips,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                lanes: Lanes::new(),
                clips: Clips::new(),
            }
        }

        fn lane(&mut self, start: f64) -> Handle {
            let reply = self.lanes.dispatch(LaneCommand::Add {
                target: 0,
                property: 0,
                kind: Kind::Scalar,
                start: [start, 0.0, 0.0, 0.0],
            });
            Handle::from_raw(reply.id().expect("Spur"))
        }

        fn create(&mut self, tracks: &[TrackSpec<'_>], playback: Playback) -> Reply {
            let spec = ClipSpec { tracks, playback };
            self.clips
                .dispatch(ClipCommand::Create(&spec), &mut self.lanes)
        }

        fn clip(&mut self, tracks: &[TrackSpec<'_>], playback: Playback) -> Handle {
            Handle::from_raw(self.create(tracks, playback).id().expect("Clip"))
        }

        fn send(&mut self, command: ClipCommand<'_>) -> Reply {
            self.clips.dispatch(command, &mut self.lanes)
        }

        fn frame(&mut self, ms: f64) {
            let now = Ticks::from_ms(ms).expect("Zeit");
            self.clips.frame(now, &mut self.lanes);
        }

        fn value(&self, lane: Handle) -> f64 {
            self.lanes.read(lane, 0).expect("Wert")
        }

        fn head(&self, clip: Handle) -> Playhead {
            *self.clips.get(clip).expect("Clip").playhead()
        }

        fn signals(&mut self) -> Vec<ClipSignal> {
            self.clips.drain().map(|event| event.signal).collect()
        }
    }

    fn waiting() -> Playback {
        Playback {
            autoplay: false,
            ..Playback::default()
        }
    }

    fn reference(name: &str) -> Vec<(String, f64)> {
        Reference::values(&format!("{name}/"))
    }

    fn lookup(values: &[(String, f64)], key: &str) -> Option<f64> {
        values
            .iter()
            .find(|(other, _)| other == key)
            .map(|(_, value)| *value)
    }

    #[test]
    fn a_muted_clip_keeps_time_but_writes_and_tells_nothing() {
        let mut bench = Bench::new();
        let (loud, quiet) = (bench.lane(0.0), bench.lane(0.0));
        let keys = [Key::to(100.0)];
        let start = |bench: &mut Bench, lane: Handle, muted: bool| {
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys).eased(Easing::Linear)];
            bench.clip(
                &tracks,
                Playback {
                    muted,
                    ..Playback::default()
                },
            )
        };
        let shown = start(&mut bench, loud, false);
        let silent = start(&mut bench, quiet, true);
        bench.signals();
        let mut time = 0.0;
        while bench.head(shown).stage() != Stage::Done {
            bench.frame(time);
            assert_eq!(
                bench.head(silent).current_time(),
                bench.head(shown).current_time()
            );
            assert_eq!(bench.value(quiet), 0.0);
            time += 50.0;
        }
        assert_eq!(bench.head(silent).stage(), Stage::Done);
        assert_eq!(bench.value(loud), 100.0);
        let signals = bench.signals();
        assert_eq!(
            signals
                .iter()
                .filter(|signal| **signal == ClipSignal::Completed)
                .count(),
            1,
            "nur der hörbare Clip meldet"
        );
    }

    #[test]
    fn a_frame_rate_steps_the_values_but_keeps_the_timing() {
        let mut bench = Bench::new();
        let (free, stepped) = (bench.lane(0.0), bench.lane(0.0));
        let keys = [Key::to(1000.0)];
        let start = |bench: &mut Bench, lane: Handle, frame_rate: Option<f64>| {
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys).eased(Easing::Linear)];
            bench.clip(
                &tracks,
                Playback {
                    frame_rate,
                    ..Playback::default()
                },
            )
        };
        let smooth = start(&mut bench, free, None);
        let choppy = start(&mut bench, stepped, Some(10.0));
        let mut changes = (0, 0);
        let mut last = (0.0, 0.0);
        let mut frame = 0.0;
        while bench.head(choppy).stage() != Stage::Done {
            bench.frame(frame * 1000.0 / 60.0);
            let now = (bench.value(free), bench.value(stepped));
            changes.0 += usize::from(now.0 != last.0);
            changes.1 += usize::from(now.1 != last.1);
            last = now;
            frame += 1.0;
            assert!(frame < 200.0, "endet nicht");
        }
        assert_eq!(bench.head(smooth).stage(), Stage::Done);
        assert_eq!(last, (1000.0, 1000.0));
        assert!(changes.0 >= 55, "{changes:?}");
        assert!((9..=12).contains(&changes.1), "{changes:?}");
        assert!(frame <= 62.0, "{frame}");
    }

    #[test]
    fn stagger_jitter_and_modifier_match_the_reference() {
        fn doubled(value: f64) -> f64 {
            value * 2.0 + 1.0
        }
        fn rounded(value: f64) -> f64 {
            value.round()
        }
        let cases: [(Stagger, &[f64]); 6] = [
            (
                Stagger::step(100.0).jittered(20.0, 20.0).seeded(1),
                &[5.084, 106.52, 187.218, 317.72, 390.124],
            ),
            (
                Stagger::step(100.0)
                    .jittered(0.0, 50.0)
                    .seeded(7)
                    .from(Origin::Center),
                &[
                    251.17,
                    194.83,
                    109.2866667,
                    0.0,
                    103.0766667,
                    202.8166667,
                    258.995,
                ],
            ),
            (
                Stagger::range(0.0, 500.0)
                    .jittered(10.0, 0.0)
                    .seeded(3)
                    .eased(Easing::Power(Shape::In, 2.0)),
                &[4.405, 26.27936, 76.22588, 183.85664, 317.67512, 500.0],
            ),
            (
                Stagger::step(50.0)
                    .jittered(5.0, 5.0)
                    .grid(3, 3)
                    .from(Origin::Center),
                &[
                    68.164, 46.368, 67.6915, 52.3925, 4.0305, 48.785, 73.8805, 47.806, 69.487,
                ],
            ),
            (
                Stagger::step(100.0).modified(doubled),
                &[1.0, 201.0, 401.0, 601.0],
            ),
            (
                Stagger::step(100.0)
                    .jittered(30.0, 30.0)
                    .seeded(9)
                    .reversed()
                    .modified(rounded),
                &[382.0, 288.0, 220.0, 128.0, -7.0],
            ),
        ];
        for (number, (stagger, expected)) in cases.iter().enumerate() {
            let total = expected.len();
            let reach = stagger.reach(total);
            for (index, want) in expected.iter().enumerate() {
                let got = stagger.at(index, total, reach);
                assert!(
                    (got - want).abs() < 1e-9,
                    "Fall {number} Index {index}: {got} statt {want}"
                );
            }
        }
    }

    #[test]
    fn stagger_matches_reference() {
        let cases = [
            ("s1", Stagger::step(100.0), 5),
            ("s2", Stagger::step(100.0).from(Origin::Center), 5),
            ("s3", Stagger::step(100.0).from(Origin::Last), 5),
            ("s4", Stagger::step(100.0).from(Origin::Index(2.0)), 5),
            ("s5", Stagger::range(0.0, 500.0), 6),
            ("s6", Stagger::range(0.0, 500.0).from(Origin::Center), 6),
            ("s7", Stagger::step(50.0).grid(3, 3).from(Origin::Center), 9),
            (
                "s8",
                Stagger::step(50.0)
                    .grid(4, 3)
                    .from(Origin::Index(0.0))
                    .along(Course::Columns),
                12,
            ),
            (
                "s9",
                Stagger::step(50.0)
                    .grid(4, 3)
                    .from(Origin::Index(5.0))
                    .along(Course::Rows),
                12,
            ),
            (
                "s10",
                Stagger::step(100.0).eased(Easing::Power(Shape::In, 2.0)),
                5,
            ),
            ("s11", Stagger::step(100.0).reversed(), 5),
            (
                "s12",
                Stagger::step(100.0)
                    .starting(300.0)
                    .from(Origin::Center)
                    .eased(Easing::Sine(Shape::Out)),
                7,
            ),
            (
                "s13",
                Stagger::step(50.0).grid(3, 2).from(Origin::Point(1.0, 0.0)),
                6,
            ),
            (
                "s14",
                Stagger::step(30.0)
                    .grid(5, 4)
                    .from(Origin::Center)
                    .reversed()
                    .eased(Easing::Power(Shape::InOut, 2.0)),
                20,
            ),
            (
                "s15",
                Stagger::step(10.0)
                    .grid(3, 3)
                    .from(Origin::Last)
                    .along(Course::Columns)
                    .reversed(),
                9,
            ),
        ];
        let mut checked = 0;
        for (name, stagger, total) in cases {
            let values = reference(name);
            assert_eq!(values.len(), total, "{name}");
            let reach = stagger.reach(total);
            for index in 0..total {
                let expected = lookup(&values, &index.to_string()).expect("Referenzwert");
                let actual = stagger.at(index, total, reach);
                assert!(
                    (actual - expected).abs() <= Reference::TOLERANCE,
                    "{name}/{index}: {actual} statt {expected}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 117);
        assert_eq!(Stagger::range(0.0, 10.0).at(0, 1, 0.0), 0.0);
        assert_eq!(Stagger::step(5.0).at(9, 3, 2.0), 10.0);
    }

    #[derive(Clone, Copy)]
    struct Case {
        name: &'static str,
        targets: usize,
        seeks: &'static [f64],
    }

    fn case(bench: &mut Bench, name: &str, lanes: &[Handle]) -> Handle {
        let linear = Easing::Linear;
        match name {
            "a1" => bench.clip(&[TrackSpec::new(lanes, &[Key::to(100.0)])], waiting()),
            "a2" => bench.clip(
                &[TrackSpec::new(
                    lanes,
                    &[Key::between(0.0, 50.0), Key::to(20.0), Key::to(100.0)],
                )
                .lasting(900.0)
                .eased(linear)],
                waiting(),
            ),
            "a3" => {
                let x = [
                    Key::to(50.0)
                        .lasting(200.0)
                        .eased(Easing::Power(Shape::In, 2.0)),
                    Key::to(-30.0).lasting(300.0).after(100.0),
                    Key::between(10.0, 80.0)
                        .lasting(400.0)
                        .eased(Easing::Bounce(Shape::Out)),
                ];
                let y = [Key::between(10.0, 20.0)];
                bench.clip(
                    &[
                        TrackSpec::new(&lanes[..1], &x).lasting(500.0).after(250.0),
                        TrackSpec::new(&lanes[1..], &y).lasting(500.0).after(250.0),
                    ],
                    waiting(),
                )
            }
            "a4" => bench.clip(
                &[TrackSpec::new(lanes, &[Key::to(100.0)])
                    .lasting(500.0)
                    .after(100.0)
                    .eased(Easing::Sine(Shape::InOut))],
                Playback {
                    repeat: Repeat::Times(2),
                    gap: 200.0,
                    alternate: true,
                    ..waiting()
                },
            ),
            "a5" => bench.clip(
                &[TrackSpec::new(lanes, &[Key::between(0.0, 100.0)])
                    .lasting(400.0)
                    .eased(linear)],
                Playback {
                    reversed: true,
                    ..waiting()
                },
            ),
            "a6" => bench.clip(
                &[TrackSpec::new(lanes, &[Key::between(0.0, 100.0)]).eased(linear)],
                Playback {
                    repeat: Repeat::Times(1),
                    easing: Some(Easing::Power(Shape::InOut, 2.0)),
                    ..waiting()
                },
            ),
            "a7" => bench.clip(
                &[TrackSpec::new(lanes, &[Key::to(100.0)])
                    .lasting(300.0)
                    .after(Stagger::step(100.0).from(Origin::Center))
                    .eased(Easing::Power(Shape::Out, 3.0))],
                waiting(),
            ),
            "a8" => bench.clip(
                &[TrackSpec::new(lanes, &[Key::between(0.0, 10.0)])
                    .lasting(100.0)
                    .eased(linear)],
                Playback {
                    repeat: Repeat::Endless,
                    alternate: true,
                    ..waiting()
                },
            ),
            _ => bench.clip(
                &[
                    TrackSpec::new(lanes, &[Key::to(Stagger::range(10.0, 50.0))])
                        .lasting(Stagger::step(100.0).starting(200.0))
                        .eased(linear),
                ],
                waiting(),
            ),
        }
    }

    const NANOSECOND_SLACK: f64 = 1e-6;

    fn compare(values: &[(String, f64)], name: &str, step: &str, actual: &[(&str, f64)]) {
        compare_within(values, name, step, actual, Reference::TOLERANCE);
    }

    fn compare_within(
        values: &[(String, f64)],
        name: &str,
        step: &str,
        actual: &[(&str, f64)],
        tolerance: f64,
    ) {
        for (field, value) in actual {
            let key = if field.is_empty() {
                step.to_owned()
            } else {
                format!("{step}/{field}")
            };
            let expected = lookup(values, &key).unwrap_or_else(|| panic!("{name}/{key} fehlt"));
            assert!(
                (value - expected).abs() <= tolerance * expected.abs().max(1.0),
                "{name}/{key}: {value} statt {expected}"
            );
        }
    }

    #[test]
    fn clips_match_reference() {
        let cases = [
            Case {
                name: "a1",
                targets: 1,
                seeks: &[0.0, 100.0, 250.0, 500.0, 999.0, 1000.0, 1200.0, 500.0, 0.0],
            },
            Case {
                name: "a2",
                targets: 1,
                seeks: &[
                    0.0, 150.0, 300.0, 450.0, 600.0, 750.0, 899.0, 900.0, 450.0, 0.0,
                ],
            },
            Case {
                name: "a3",
                targets: 2,
                seeks: &[
                    0.0, 100.0, 200.0, 250.0, 300.0, 500.0, 600.0, 700.0, 800.0, 1000.0, 1100.0,
                    1300.0, 700.0, 150.0, 0.0,
                ],
            },
            Case {
                name: "a4",
                targets: 1,
                seeks: &[
                    -100.0, 0.0, 50.0, 100.0, 350.0, 500.0, 550.0, 650.0, 700.0, 800.0, 1000.0,
                    1150.0, 1300.0, 1400.0, 1700.0, 1900.0, 2000.0, 1000.0, 400.0, 0.0,
                ],
            },
            Case {
                name: "a5",
                targets: 1,
                seeks: &[0.0, 100.0, 200.0, 400.0, 300.0],
            },
            Case {
                name: "a6",
                targets: 1,
                seeks: &[0.0, 250.0, 500.0, 750.0, 1000.0, 1250.0, 1500.0, 2000.0],
            },
            Case {
                name: "a7",
                targets: 4,
                seeks: &[
                    0.0, 50.0, 100.0, 150.0, 200.0, 300.0, 400.0, 500.0, 250.0, 0.0,
                ],
            },
            Case {
                name: "a8",
                targets: 1,
                seeks: &[0.0, 50.0, 150.0, 250.0, 1050.0, 1075.0],
            },
            Case {
                name: "a9",
                targets: 3,
                seeks: &[0.0, 100.0, 200.0, 300.0, 400.0],
            },
        ];
        let mut checked = 0;
        for Case {
            name,
            targets,
            seeks,
        } in cases
        {
            let values = reference(name);
            let mut bench = Bench::new();
            let starts: Vec<f64> = (0..targets)
                .map(|index| match (name, index) {
                    ("a3", 0) => 5.0,
                    _ => 0.0,
                })
                .collect();
            let lanes: Vec<Handle> = starts.iter().map(|start| bench.lane(*start)).collect();
            let clip = case(&mut bench, name, &lanes);
            let head = bench.head(clip);
            if let Some(duration) = head.duration() {
                compare(&values, name, "duration", &[("", duration)]);
            }
            compare(&values, name, "delay", &[("", head.delay())]);
            let fields = |bench: &Bench| {
                let head = bench.head(clip);
                let mut fields: Vec<(String, f64)> = lanes
                    .iter()
                    .enumerate()
                    .map(|(index, lane)| {
                        let field = match (name, index) {
                            ("a3", 1) => "t0.y".to_owned(),
                            (_, index) => format!("t{index}.x"),
                        };
                        (field, bench.value(*lane))
                    })
                    .collect();
                fields.push(("currentTime".into(), head.current_time()));
                fields.push(("iterationProgress".into(), head.iteration_progress()));
                fields.push(("currentIteration".into(), head.round() as f64));
                fields.push(("began".into(), f64::from(u8::from(head.began()))));
                fields.push(("completed".into(), f64::from(u8::from(head.completed()))));
                if head.duration().is_some() {
                    fields.push(("progress".into(), head.progress()));
                }
                fields
            };
            let mut steps = vec![("init".to_owned(), None)];
            steps.extend(
                seeks
                    .iter()
                    .enumerate()
                    .map(|(index, time)| (index.to_string(), Some(*time))),
            );
            for (step, seek) in steps {
                if let Some(time) = seek {
                    assert_eq!(bench.send(ClipCommand::Seek(clip, time)), Reply::NONE);
                }
                let fields = fields(&bench);
                let fields: Vec<(&str, f64)> = fields
                    .iter()
                    .map(|(key, value)| (key.as_str(), *value))
                    .collect();
                compare(&values, name, &step, &fields);
                checked += fields.len();
            }
            let signals = bench.signals();
            let count = |wanted: fn(&ClipSignal) -> bool| {
                signals.iter().filter(|signal| wanted(signal)).count() as f64
            };
            compare(
                &values,
                name,
                "signal.begin",
                &[("", count(|signal| *signal == ClipSignal::Began))],
            );
            compare(
                &values,
                name,
                "signal.loops",
                &[("", count(|signal| matches!(signal, ClipSignal::Looped(_))))],
            );
            compare(
                &values,
                name,
                "signal.complete",
                &[("", count(|signal| *signal == ClipSignal::Completed))],
            );
        }
        assert!(checked > 600, "{checked}");
    }

    fn line(bench: &mut Bench, keys: &[Key], playback: Playback) -> (Handle, Handle) {
        let lane = bench.lane(0.0);
        let clip = bench.clip(
            &[TrackSpec::new(&[lane], keys)
                .lasting(1000.0)
                .eased(Easing::Linear)],
            playback,
        );
        (lane, clip)
    }

    #[test]
    fn seeking_home_from_a_later_round_does_not_loop() {
        let mut bench = Bench::new();
        let (_, clip) = line(
            &mut bench,
            &[Key::to(100.0)],
            Playback {
                repeat: Repeat::Times(3),
                ..waiting()
            },
        );
        bench.send(ClipCommand::Seek(clip, 2500.0));
        assert_eq!(bench.signals(), [ClipSignal::Began, ClipSignal::Looped(2)]);
        bench.send(ClipCommand::Seek(clip, 0.0));
        assert_eq!(bench.signals(), []);
        assert_eq!(bench.head(clip).round(), 0);
        bench.send(ClipCommand::Seek(clip, 1500.0));
        assert_eq!(bench.signals(), [ClipSignal::Began, ClipSignal::Looped(1)]);
    }

    #[test]
    fn empty_clip_ends_at_once_and_a_timer_counts() {
        let mut bench = Bench::new();
        let empty = bench.clip(&[], Playback::default());
        assert_eq!(bench.signals(), [ClipSignal::Began, ClipSignal::Completed]);
        let head = bench.head(empty);
        assert_eq!(
            (head.stage(), head.progress(), head.iteration_progress()),
            (Stage::Done, 1.0, 1.0)
        );
        let timer = bench.clip(
            &[],
            Playback {
                duration: 500.0,
                ..Playback::default()
            },
        );
        assert!(
            bench
                .clips
                .get(timer)
                .expect("Zeitgeber")
                .track()
                .is_empty()
        );
        bench.frame(1000.0);
        bench.frame(1499.0);
        assert_eq!(bench.signals(), [ClipSignal::Began]);
        bench.frame(1500.0);
        assert_eq!(bench.signals(), [ClipSignal::Completed]);
        assert_eq!(bench.head(timer).stage(), Stage::Done);
    }

    #[test]
    fn a_huge_step_costs_one_frame() {
        let mut bench = Bench::new();
        let (lane, clip) = line(
            &mut bench,
            &[Key::between(0.0, 10.0)],
            Playback {
                repeat: Repeat::Endless,
                alternate: true,
                ..Playback::default()
            },
        );
        bench.frame(0.0);
        bench.frame(9e9 + 250.0);
        let head = bench.head(clip);
        assert_eq!(head.round(), 9_000_000);
        assert_eq!(bench.value(lane), 2.5);
        assert_eq!(head.stage(), Stage::Running);
        assert_eq!(head.duration(), None);
    }

    #[test]
    fn a_finished_clip_rests_after_cancel_and_resume() {
        let mut bench = Bench::new();
        let (lane, clip) = line(&mut bench, &[Key::to(100.0)], Playback::default());
        bench.frame(0.0);
        bench.frame(1200.0);
        assert_eq!(bench.head(clip).stage(), Stage::Done);
        bench.signals();
        bench.send(ClipCommand::Cancel(clip));
        bench.send(ClipCommand::Resume(clip));
        bench.frame(1300.0);
        bench.frame(1400.0);
        assert_eq!(bench.head(clip).stage(), Stage::Done);
        assert!(!bench.clips.running());
        assert_eq!(bench.value(lane), 100.0);
        assert_eq!(bench.signals(), [ClipSignal::Cancelled]);
        bench.send(ClipCommand::Reverse(clip));
        bench.frame(1500.0);
        bench.frame(2000.0);
        assert_eq!(bench.value(lane), 50.0);
    }

    #[test]
    fn a_stopped_rate_needs_no_frames_and_resumes_in_place() {
        let mut bench = Bench::new();
        let (lane, clip) = line(&mut bench, &[Key::to(100.0)], Playback::default());
        bench.frame(0.0);
        bench.frame(300.0);
        assert_eq!(bench.value(lane), 30.0);
        bench.send(ClipCommand::Rate(clip, 0.0));
        bench.frame(400.0);
        assert!(!bench.clips.running());
        assert_eq!(bench.value(lane), 30.0);
        bench.send(ClipCommand::Rate(clip, 1.0));
        assert!(bench.clips.running());
        bench.frame(5000.0);
        assert_eq!(bench.value(lane), 30.0);
        bench.frame(5100.0);
        assert_eq!(bench.value(lane), 40.0);
    }

    #[test]
    fn reverse_runs_back_to_the_start() {
        let mut bench = Bench::new();
        let (lane, clip) = line(&mut bench, &[Key::to(100.0)], Playback::default());
        bench.frame(0.0);
        bench.frame(600.0);
        assert_eq!(bench.value(lane), 60.0);
        bench.send(ClipCommand::Reverse(clip));
        bench.frame(650.0);
        bench.frame(750.0);
        assert_eq!(bench.value(lane), 50.0);
        bench.frame(1400.0);
        assert_eq!(bench.value(lane), 0.0);
        assert_eq!(bench.head(clip).stage(), Stage::Done);
        assert_eq!(bench.signals(), [ClipSignal::Began, ClipSignal::Completed]);
        bench.send(ClipCommand::Play(clip));
        assert!(bench.head(clip).forward());
        bench.frame(1500.0);
        bench.frame(1600.0);
        assert_eq!(bench.value(lane), 10.0);
    }

    #[test]
    fn the_end_is_the_stored_value() {
        let mut bench = Bench::new();
        let third = 1.0 / 3.0;
        let lane = bench.lane(0.1);
        let clip = bench.clip(
            &[
                TrackSpec::new(&[lane], &[Key::to(third), Key::to(0.7).after(100.0)])
                    .eased(Easing::Back(Shape::InOut, 9.0)),
            ],
            waiting(),
        );
        for time in [500.0, 520.0, 599.0] {
            bench.send(ClipCommand::Seek(clip, time));
            assert_eq!(bench.value(lane).to_bits(), third.to_bits(), "{time}");
        }
        bench.send(ClipCommand::Seek(clip, 1100.0));
        assert_eq!(bench.value(lane).to_bits(), 0.7f64.to_bits());
        bench.send(ClipCommand::Seek(clip, 0.0));
        assert_eq!(bench.value(lane).to_bits(), 0.1f64.to_bits());
    }

    #[test]
    fn tracks_build_on_each_other_in_time_order() {
        let early = [Key::to(Goal::Add(10.0.into())).lasting(100.0)];
        let late = [Key::to(Goal::Mul(3.0.into())).lasting(100.0).after(200.0)];
        let mut results = Vec::new();
        for flipped in [false, true] {
            let mut bench = Bench::new();
            let lane = bench.lane(2.0);
            let first = TrackSpec::new(std::slice::from_ref(&lane), &early).eased(Easing::Linear);
            let second = TrackSpec::new(std::slice::from_ref(&lane), &late).eased(Easing::Linear);
            let tracks = if flipped {
                [second, first]
            } else {
                [first, second]
            };
            let clip = bench.clip(&tracks, waiting());
            let mut seen = Vec::new();
            for time in [0.0, 50.0, 100.0, 150.0, 250.0, 300.0] {
                bench.send(ClipCommand::Seek(clip, time));
                seen.push(bench.value(lane));
            }
            results.push(seen);
        }
        assert_eq!(results[0], [2.0, 7.0, 12.0, 12.0, 24.0, 36.0]);
        assert_eq!(results[0], results[1]);
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let long = [Key::to(1.0).lasting(250.0)];
        let overlap = [
            TrackSpec::new(std::slice::from_ref(&lane), &long),
            TrackSpec::new(std::slice::from_ref(&lane), &late),
        ];
        assert_eq!(bench.create(&overlap, waiting()), Reply::REJECTED);
    }

    #[test]
    fn a_spring_key_has_a_finite_length() {
        let spring = Spring::default();
        let mut bench = Bench::new();
        let (lane, clip) = line(
            &mut bench,
            &[
                Key::to(100.0).eased(Easing::Spring(spring)),
                Key::to(0.0).lasting(100.0),
            ],
            waiting(),
        );
        let span = Ticks::from_ms(spring.span() * 1000.0).expect("Dauer").ms();
        assert!(span.is_finite() && span > 0.0);
        assert_eq!(bench.head(clip).iteration(), span + 100.0);
        bench.send(ClipCommand::Seek(clip, span + 50.0));
        assert_eq!(bench.value(lane), 50.0);
    }

    #[test]
    fn bad_specs_are_rejected() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let lanes = [lane];
        let key = [Key::to(1.0)];
        let plain = TrackSpec::new(&lanes, &key);
        for track in [plain.lasting(-1.0), plain.after(-5.0), plain.channel(1)] {
            assert_eq!(bench.create(&[track], waiting()), Reply::REJECTED);
        }
        let gone = [Handle::from_raw(99)];
        assert_eq!(
            bench.create(&[TrackSpec::new(&gone, &key)], waiting()),
            Reply::REJECTED
        );
        let endless = Playback {
            repeat: Repeat::Endless,
            ..waiting()
        };
        assert_eq!(bench.create(&[], endless), Reply::REJECTED);
        assert_eq!(
            bench.create(&[plain.lasting(0.0)], endless),
            Reply::REJECTED
        );
        assert_eq!(
            bench.create(&[plain.lasting(Ticks::LIMIT_NS as f64)], waiting()),
            Reply::REJECTED
        );
        let some = [Key::to(1.0)];
        assert_eq!(
            bench.create(&[TrackSpec::new(&[], &some)], waiting()),
            Reply::REJECTED
        );
        assert_eq!(
            bench.create(&[TrackSpec::new(&[lane], &[])], waiting()),
            Reply::REJECTED
        );
        let many = vec![Key::to(1.0).lasting(0.0); Track::SEGMENTS / 2 + 1];
        let empty_heavy = vec![TrackSpec::new(&[], &many); 4];
        assert_eq!(bench.create(&empty_heavy, waiting()), Reply::REJECTED);
        let pair = [lane, lane];
        assert_eq!(
            bench.create(&[TrackSpec::new(&pair, &many)], waiting()),
            Reply::REJECTED
        );
        let nan = [Key::to(f64::NAN)];
        let stops = Easing::Stops(Handle::from_raw(1));
        for spec in [
            ClipSpec {
                tracks: &[TrackSpec::new(&lanes, &nan)],
                playback: waiting(),
            },
            ClipSpec {
                tracks: &[plain.eased(stops)],
                playback: waiting(),
            },
            ClipSpec {
                tracks: &[plain.lasting(Stagger::step(f64::INFINITY))],
                playback: waiting(),
            },
            ClipSpec {
                tracks: &[plain.after(Stagger::step(1.0).grid(0, 3))],
                playback: waiting(),
            },
            ClipSpec {
                tracks: &[],
                playback: Playback {
                    speed: -1.0,
                    ..waiting()
                },
            },
            ClipSpec {
                tracks: &[],
                playback: Playback {
                    gap: f64::NAN,
                    ..waiting()
                },
            },
        ] {
            assert!(!ClipCommand::Create(&spec).finite());
        }
        assert_eq!(
            bench
                .clips
                .get(Handle::from_raw(0))
                .map(Clip::track)
                .map(Track::len),
            None
        );
    }

    #[test]
    fn controls_drive_the_playhead() {
        let mut bench = Bench::new();
        let (lane, clip) = line(&mut bench, &[Key::to(100.0)], Playback::default());
        bench.frame(0.0);
        bench.frame(100.0);
        bench.send(ClipCommand::Pause(clip));
        bench.frame(400.0);
        assert_eq!(bench.value(lane), 10.0);
        bench.send(ClipCommand::Resume(clip));
        bench.frame(500.0);
        bench.frame(600.0);
        assert_eq!(bench.value(lane), 20.0);
        bench.send(ClipCommand::Rate(clip, 2.0));
        assert_eq!(bench.send(ClipCommand::Rate(clip, -1.0)), Reply::REJECTED);
        bench.frame(700.0);
        bench.frame(800.0);
        assert_eq!(bench.value(lane), 40.0);
        bench.send(ClipCommand::Cancel(clip));
        bench.frame(900.0);
        assert_eq!(bench.value(lane), 40.0);
        assert_eq!(
            bench.signals(),
            [ClipSignal::Began, ClipSignal::Paused, ClipSignal::Cancelled]
        );
        bench.send(ClipCommand::Complete(clip));
        assert_eq!(bench.value(lane), 100.0);
        assert_eq!(bench.signals(), [ClipSignal::Completed]);
        bench.send(ClipCommand::Restart(clip));
        assert_eq!(bench.value(lane), 0.0);
        assert_eq!(bench.head(clip).stage(), Stage::Running);
        bench.send(ClipCommand::Seek(clip, 500.0));
        assert_eq!(bench.send(ClipCommand::Revert(clip)), Reply::NONE);
        assert_eq!(bench.value(lane), 0.0);
        assert_eq!(bench.send(ClipCommand::Play(clip)), Reply::UNKNOWN);
        let (_, endless) = line(
            &mut bench,
            &[Key::to(1.0)],
            Playback {
                repeat: Repeat::Endless,
                ..Playback::default()
            },
        );
        assert_eq!(bench.send(ClipCommand::Complete(endless)), Reply::REJECTED);
        assert_eq!(bench.send(ClipCommand::Remove(endless)), Reply::NONE);
        assert_eq!(bench.send(ClipCommand::Remove(endless)), Reply::UNKNOWN);
        assert!(!bench.clips.running());
    }

    #[test]
    fn stretch_and_refresh_bake_again() {
        let mut bench = Bench::new();
        let (lane, clip) = line(&mut bench, &[Key::to(100.0)], waiting());
        bench.send(ClipCommand::Seek(clip, 500.0));
        assert_eq!(bench.send(ClipCommand::Stretch(clip, 2000.0)), Reply::NONE);
        assert_eq!(bench.head(clip).iteration(), 2000.0);
        assert_eq!(bench.value(lane), 50.0);
        bench.send(ClipCommand::Seek(clip, 500.0));
        assert_eq!(bench.value(lane), 25.0);
        assert_eq!(bench.send(ClipCommand::Stretch(clip, 0.0)), Reply::REJECTED);
        bench.send(ClipCommand::Seek(clip, 0.0));
        bench
            .lanes
            .dispatch(LaneCommand::Set(lane, [60.0, 0.0, 0.0, 0.0]));
        assert_eq!(bench.send(ClipCommand::Refresh(clip)), Reply::NONE);
        assert_eq!(bench.value(lane), 60.0);
        bench.send(ClipCommand::Seek(clip, 1000.0));
        assert_eq!(bench.value(lane), 80.0);
        bench.send(ClipCommand::Revert(clip));
        assert_eq!(bench.value(lane), 60.0);
    }

    #[test]
    fn signals_keep_their_capacity_over_ten_thousand_frames() {
        let mut bench = Bench::new();
        let (lane, _) = line(
            &mut bench,
            &[Key::between(0.0, 1.0).lasting(40.0)],
            Playback {
                repeat: Repeat::Endless,
                alternate: true,
                ..Playback::default()
            },
        );
        let mut settled = 0;
        let mut loops = 0;
        for frame in 0..10_000 {
            bench.frame(f64::from(frame) * 1000.0 / 60.0);
            loops += bench.signals().len();
            if frame == 100 {
                settled = bench.clips.capacity();
            }
        }
        assert!(loops > 4000, "{loops}");
        assert_eq!(bench.clips.capacity(), settled);
        assert!(bench.value(lane).is_finite());
    }

    fn child<'a>(
        lanes: &'a [Handle],
        keys: &'a [Key],
        duration: f64,
        easing: Easing,
    ) -> [TrackSpec<'a>; 1] {
        [TrackSpec::new(lanes, keys).lasting(duration).eased(easing)]
    }

    fn add(bench: &mut Bench, timeline: Handle, tracks: &[TrackSpec<'_>], at: Position) -> Reply {
        let spec = ClipSpec {
            tracks,
            playback: Playback::default(),
        };
        bench.send(ClipCommand::Add(timeline, Piece::Spec(&spec), at))
    }

    fn open(bench: &mut Bench, playback: Playback) -> Handle {
        Handle::from_raw(
            bench
                .send(ClipCommand::Open(playback))
                .id()
                .expect("Timeline"),
        )
    }

    #[test]
    fn timelines_match_reference() {
        const MITTE: u32 = 1;
        let cases: [(&str, usize, &[f64]); 3] = [
            (
                "t1",
                8,
                &[
                    0.0, 100.0, 250.0, 400.0, 500.0, 550.0, 650.0, 700.0, 900.0, 1200.0, 1500.0,
                    1700.0, 1800.0, 3250.0, 3300.0, 1000.0, 300.0, 0.0,
                ],
            ),
            (
                "t2",
                2,
                &[
                    0.0, 100.0, 300.0, 500.0, 600.0, 700.0, 900.0, 1100.0, 1200.0, 800.0, 400.0,
                    0.0,
                ],
            ),
            (
                "t3",
                2,
                &[0.0, 100.0, 300.0, 450.0, 600.0, 700.0, 350.0, 0.0],
            ),
        ];
        let linear = Easing::Linear;
        let mut checked = 0;
        for (name, count, seeks) in cases {
            let values = reference(name);
            let mut bench = Bench::new();
            let lanes: Vec<Handle> = (0..count).map(|_| bench.lane(0.0)).collect();
            let one = |index: usize| std::slice::from_ref(&lanes[index]);
            let timeline = match name {
                "t1" => {
                    let tl = open(&mut bench, waiting());
                    let to = |x: f64| [Key::to(x)];
                    let between = |a: f64, b: f64| [Key::between(a, b)];
                    let steps: [(usize, [Key; 1], f64, f64, Position); 8] = [
                        (0, to(100.0), 500.0, 0.0, Position::End(Nudge::None)),
                        (
                            1,
                            between(0.0, 50.0),
                            500.0,
                            0.0,
                            Position::WithPrevious(Nudge::None),
                        ),
                        (2, to(200.0), 300.0, 0.0, Position::End(Nudge::Minus(100.0))),
                        (
                            3,
                            to(-50.0),
                            500.0,
                            0.0,
                            Position::Label(MITTE, Nudge::Plus(50.0)),
                        ),
                        (
                            4,
                            to(10.0),
                            500.0,
                            100.0,
                            Position::WithPrevious(Nudge::None),
                        ),
                        (5, to(30.0), 500.0, 0.0, Position::At(1200.0)),
                        (
                            6,
                            between(5.0, 15.0),
                            200.0,
                            0.0,
                            Position::AfterPrevious(Nudge::Minus(100.0)),
                        ),
                        (
                            7,
                            to(7.0),
                            100.0,
                            0.0,
                            Position::WithPrevious(Nudge::Times(2.0)),
                        ),
                    ];
                    for (index, keys, duration, delay, at) in steps {
                        let tracks = [TrackSpec::new(one(index), &keys)
                            .lasting(duration)
                            .after(delay)
                            .eased(linear)];
                        assert_eq!(add(&mut bench, tl, &tracks, at), Reply::NONE, "c{index}");
                        if index == 0 {
                            assert_eq!(
                                bench.send(ClipCommand::Label(
                                    tl,
                                    MITTE,
                                    Position::End(Nudge::None)
                                )),
                                Reply::NONE
                            );
                        }
                    }
                    tl
                }
                "t2" => {
                    let tl = open(
                        &mut bench,
                        Playback {
                            repeat: Repeat::Times(1),
                            alternate: true,
                            ..waiting()
                        },
                    );
                    let keys = [Key::between(0.0, 100.0)];
                    let ease = Easing::Power(Shape::InOut, 2.0);
                    add(
                        &mut bench,
                        tl,
                        &child(one(0), &keys, 400.0, ease),
                        Position::End(Nudge::None),
                    );
                    add(
                        &mut bench,
                        tl,
                        &child(one(1), &keys, 400.0, ease),
                        Position::End(Nudge::Minus(200.0)),
                    );
                    tl
                }
                _ => {
                    let tl = open(
                        &mut bench,
                        Playback {
                            easing: Some(Easing::Power(Shape::Out, 2.0)),
                            ..waiting()
                        },
                    );
                    let first = [Key::to(100.0)];
                    add(
                        &mut bench,
                        tl,
                        &child(one(0), &first, 300.0, linear),
                        Position::End(Nudge::None),
                    );
                    let second = [Key::between(50.0, 0.0)];
                    let tracks = [TrackSpec::new(one(1), &second)
                        .lasting(300.0)
                        .after(100.0)
                        .eased(Easing::Back(Shape::Out, Easing::OVERSHOOT))];
                    add(&mut bench, tl, &tracks, Position::End(Nudge::Plus(0.0)));
                    tl
                }
            };
            assert_eq!(bench.send(ClipCommand::Seal(timeline)), Reply::NONE);
            let clip = bench.clips.get(timeline).expect("Timeline");
            compare(
                &values,
                name,
                "duration",
                &[("", clip.playhead().duration().expect("endlich"))],
            );
            for (index, window) in clip.track().windows().iter().skip(1).enumerate() {
                let fields = [
                    ("offset", window.offset()),
                    ("delay", window.delay()),
                    ("duration", window.duration()),
                ];
                for (field, value) in fields {
                    compare(&values, name, &format!("c{index}.{field}"), &[("", value)]);
                }
            }
            let mut steps = vec![("init".to_owned(), None)];
            steps.extend(
                seeks
                    .iter()
                    .enumerate()
                    .map(|(index, time)| (index.to_string(), Some(*time))),
            );
            for (step, seek) in steps {
                if let Some(time) = seek {
                    assert_eq!(bench.send(ClipCommand::Seek(timeline, time)), Reply::NONE);
                }
                let head = bench.head(timeline);
                let mut fields: Vec<(String, f64)> = lanes
                    .iter()
                    .enumerate()
                    .map(|(index, lane)| (format!("c{index}.x"), bench.value(*lane)))
                    .collect();
                fields.push(("currentTime".into(), head.current_time()));
                fields.push(("currentIteration".into(), head.round() as f64));
                fields.push(("progress".into(), head.progress()));
                fields.push(("iterationProgress".into(), head.iteration_progress()));
                fields.push(("began".into(), f64::from(u8::from(head.began()))));
                fields.push(("completed".into(), f64::from(u8::from(head.completed()))));
                let fields: Vec<(&str, f64)> = fields
                    .iter()
                    .map(|(key, value)| (key.as_str(), *value))
                    .collect();
                let tolerance = if name == "t3" {
                    NANOSECOND_SLACK
                } else {
                    Reference::TOLERANCE
                };
                compare_within(&values, name, &step, &fields, tolerance);
                checked += fields.len();
            }
            let signals = bench.signals();
            let count = |wanted: fn(&ClipSignal) -> bool| {
                signals.iter().filter(|signal| wanted(signal)).count() as f64
            };
            compare(
                &values,
                name,
                "signal.begin",
                &[("", count(|signal| *signal == ClipSignal::Began))],
            );
            compare(
                &values,
                name,
                "signal.loops",
                &[("", count(|signal| matches!(signal, ClipSignal::Looped(_))))],
            );
            compare(
                &values,
                name,
                "signal.complete",
                &[("", count(|signal| *signal == ClipSignal::Completed))],
            );
        }
        assert!(checked > 250, "{checked}");
    }

    #[test]
    fn authoring_rules_hold() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(10.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 100.0, Easing::Linear);
        let tl = open(&mut bench, waiting());
        assert_eq!(
            add(&mut bench, tl, &tracks, Position::Label(9, Nudge::None)),
            Reply::UNKNOWN,
            "fehlendes Label"
        );
        assert_eq!(
            add(&mut bench, tl, &tracks, Position::End(Nudge::Minus(5.0))),
            Reply::REJECTED
        );
        assert_eq!(
            bench.send(ClipCommand::Play(tl)),
            Reply::REJECTED,
            "offen spielt nicht"
        );
        assert_eq!(bench.send(ClipCommand::Seek(tl, 1.0)), Reply::REJECTED);
        let endless = ClipSpec {
            tracks: &tracks,
            playback: Playback {
                repeat: Repeat::Endless,
                ..Playback::default()
            },
        };
        assert_eq!(
            bench.send(ClipCommand::Add(
                tl,
                Piece::Spec(&endless),
                Position::End(Nudge::None)
            )),
            Reply::REJECTED,
            "endloses Kind"
        );
        assert_eq!(
            add(&mut bench, tl, &tracks, Position::End(Nudge::None)),
            Reply::NONE
        );
        assert_eq!(bench.send(ClipCommand::Seal(tl)), Reply::NONE);
        assert_eq!(
            add(&mut bench, tl, &tracks, Position::End(Nudge::None)),
            Reply::REJECTED,
            "versiegelt"
        );
        assert_eq!(bench.send(ClipCommand::Seal(tl)), Reply::REJECTED);
        let plain = bench.clip(&tracks, waiting());
        assert_eq!(
            bench.send(ClipCommand::Label(plain, 1, Position::At(0.0))),
            Reply::REJECTED
        );
        let empty = open(&mut bench, Playback::default());
        assert_eq!(bench.send(ClipCommand::Seal(empty)), Reply::NONE);
        assert_eq!(
            bench.head(empty).stage(),
            Stage::Done,
            "leere Timeline ist sofort fertig"
        );
        assert!(!ClipCommand::Add(tl, Piece::Spec(&endless), Position::At(f64::NAN)).finite());
        assert!(!ClipCommand::Label(tl, 1, Position::End(Nudge::Times(f64::INFINITY))).finite());
    }

    #[test]
    fn jittered_delays_in_a_clip_equal_the_stagger_values() {
        let mut bench = Bench::new();
        let lanes: Vec<Handle> = (0..40).map(|_| bench.lane(0.0)).collect();
        let stagger = Stagger::step(10.0).jittered(0.0, 30.0).seeded(11);
        let keys = [Key::to(1000.0)];
        let tracks = [TrackSpec::new(&lanes, &keys)
            .lasting(1000.0)
            .eased(Easing::Linear)
            .after(stagger)];
        let clip = bench.clip(&tracks, waiting());
        bench.send(ClipCommand::Seek(clip, 600.0));
        let reach = stagger.reach(lanes.len());
        for (index, lane) in lanes.iter().enumerate() {
            let delay = stagger.at(index, lanes.len(), reach);
            let want = 600.0 - delay;
            assert!(
                (bench.value(*lane) - want).abs() < 1e-6,
                "{index}: {} {want}",
                bench.value(*lane)
            );
        }
    }

    #[test]
    fn percent_keyframes_match_the_reference() {
        let quad = Easing::Power(Shape::In, 2.0);
        let cases: [(&[Percent], [f64; 8]); 3] = [
            (
                &[
                    Percent::new(0.0, 0.0),
                    Percent::new(25.0, 100.0).eased(quad),
                    Percent::new(75.0, -50.0).eased(Easing::Linear),
                    Percent::new(100.0, 20.0),
                ],
                [0.0, 64.0, 100.0, 86.5, 62.5, -50.0, -8.0, 20.0],
            ),
            (
                &[
                    Percent::new(50.0, 100.0).eased(Easing::Linear),
                    Percent::new(100.0, 0.0),
                ],
                [5.0, 39.2, 76.25, 96.2, 100.0, 50.0, 20.0, 0.0],
            ),
            (
                &[
                    Percent::new(100.0, 40.0),
                    Percent::new(30.0, 10.0).eased(Easing::Linear),
                ],
                [
                    5.0,
                    7.777777778,
                    9.861111111,
                    14.285714286,
                    18.571428571,
                    29.285714286,
                    35.714285714,
                    40.0,
                ],
            ),
        ];
        for (index, (frames, want)) in cases.into_iter().enumerate() {
            let mut bench = Bench::new();
            let lane = bench.lane(5.0);
            let keys = Percent::keys(1000.0, frames);
            assert!(keys.is_ok(), "Fall {index}");
            let keys = keys.unwrap_or_default();
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys)];
            let clip = bench.clip(&tracks, waiting());
            let seen = [0.0, 100.0, 250.0, 400.0, 500.0, 750.0, 900.0, 1000.0].map(|time| {
                bench.send(ClipCommand::Seek(clip, time));
                Maths::fixed(bench.value(lane), 9)
            });
            assert_eq!(seen, want, "Fall {index}");
        }
        assert_eq!(
            Percent::keys(
                1000.0,
                &[Percent::new(-20.0, 1.0), Percent::new(100.0, 2.0)]
            )
            .err(),
            Some(Percent::BELOW_ZERO)
        );
        assert!(
            Percent::keys(1000.0, &[Percent::new(-0.0, 1.0), Percent::new(150.0, 2.0)]).is_ok()
        );
    }

    #[test]
    fn a_finished_clip_syncs_into_a_timeline_and_hands_over_control() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let other = bench.lane(0.0);
        let keys = [Key::to(100.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 200.0, Easing::Linear);
        let played = bench.clip(&tracks, waiting());
        let timeline = open(&mut bench, waiting());
        let lead = child(std::slice::from_ref(&other), &keys, 100.0, Easing::Linear);
        add(&mut bench, timeline, &lead, Position::End(Nudge::None));
        assert_eq!(
            bench.send(ClipCommand::Add(
                timeline,
                Piece::Open(played),
                Position::End(Nudge::None)
            )),
            Reply::REJECTED,
            "Open bleibt bei versiegelten Clips gesperrt"
        );
        assert_eq!(
            bench.send(ClipCommand::Add(
                timeline,
                Piece::Sync(timeline),
                Position::End(Nudge::None)
            )),
            Reply::REJECTED
        );
        assert_eq!(
            bench.send(ClipCommand::Add(
                timeline,
                Piece::Sync(played),
                Position::End(Nudge::None)
            )),
            Reply::NONE
        );
        assert!(bench.clips.get(played).is_none(), "die Timeline übernimmt");
        assert_eq!(bench.send(ClipCommand::Play(played)), Reply::UNKNOWN);
        assert_eq!(bench.send(ClipCommand::Seal(timeline)), Reply::NONE);
        assert_eq!(bench.head(timeline).duration(), Some(300.0));
        let mut seen = Vec::new();
        for time in [50.0, 100.0, 200.0, 300.0] {
            bench.send(ClipCommand::Seek(timeline, time));
            seen.push((bench.value(other), bench.value(lane)));
        }
        assert_eq!(
            seen,
            [(50.0, 0.0), (100.0, 0.0), (100.0, 50.0), (100.0, 100.0)]
        );
    }

    #[test]
    fn nested_timelines_keep_their_windows() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(Goal::Add(10.0.into()))];
        let tracks = child(std::slice::from_ref(&lane), &keys, 100.0, Easing::Linear);
        let inner = open(
            &mut bench,
            Playback {
                repeat: Repeat::Times(1),
                alternate: true,
                ..Playback::default()
            },
        );
        add(&mut bench, inner, &tracks, Position::End(Nudge::None));
        let outer = open(&mut bench, waiting());
        add(&mut bench, outer, &tracks, Position::End(Nudge::None));
        assert_eq!(
            bench.send(ClipCommand::Add(
                outer,
                Piece::Open(inner),
                Position::End(Nudge::Plus(50.0))
            )),
            Reply::NONE
        );
        assert!(
            bench.clips.get(inner).is_none(),
            "das Kind geht in der Eltern-Timeline auf"
        );
        assert_eq!(bench.send(ClipCommand::Seal(outer)), Reply::NONE);
        assert_eq!(bench.head(outer).duration(), Some(350.0));
        let mut seen = Vec::new();
        for time in [0.0, 100.0, 120.0, 150.0, 200.0, 250.0, 300.0, 350.0] {
            bench.send(ClipCommand::Seek(outer, time));
            seen.push(bench.value(lane));
        }
        assert_eq!(seen, [0.0, 10.0, 10.0, 10.0, 15.0, 20.0, 15.0, 10.0]);
        let mut chain = open(&mut bench, Playback::default());
        for _ in 0..Script::DEPTH {
            let parent = open(&mut bench, Playback::default());
            add(&mut bench, chain, &tracks, Position::End(Nudge::None));
            let reply = bench.send(ClipCommand::Add(
                parent,
                Piece::Open(chain),
                Position::End(Nudge::None),
            ));
            if reply != Reply::NONE {
                assert_eq!(reply, Reply::REJECTED, "Tiefe begrenzt");
                return;
            }
            chain = parent;
        }
        panic!("Tiefe unbegrenzt");
    }

    #[test]
    fn markers_fire_in_both_directions() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(1.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 1000.0, Easing::Linear);
        let tl = open(
            &mut bench,
            Playback {
                repeat: Repeat::Times(2),
                alternate: true,
                ..waiting()
            },
        );
        add(&mut bench, tl, &tracks, Position::End(Nudge::None));
        bench.send(ClipCommand::Marker(tl, 7, Position::At(300.0)));
        bench.send(ClipCommand::Seal(tl));
        bench.signals();
        let markers = |bench: &mut Bench, time: f64| {
            bench.send(ClipCommand::Seek(tl, time));
            bench
                .signals()
                .iter()
                .filter(|signal| **signal == ClipSignal::Marker(7))
                .count()
        };
        assert_eq!(markers(&mut bench, 200.0), 0);
        assert_eq!(
            markers(&mut bench, 300.0),
            1,
            "vorwärts genau auf dem Marker"
        );
        assert_eq!(markers(&mut bench, 600.0), 0);
        assert_eq!(markers(&mut bench, 100.0), 1, "rückwärts");
        assert_eq!(
            markers(&mut bench, 1500.0),
            1,
            "erster Durchlauf bis zum Ende"
        );
        assert_eq!(
            markers(&mut bench, 1650.0),
            0,
            "zweiter Durchlauf läuft zurück, Marker erst bei 1700"
        );
        assert_eq!(markers(&mut bench, 1800.0), 1);
        assert_eq!(markers(&mut bench, 2250.0), 0);
        assert_eq!(markers(&mut bench, 2950.0), 1, "dritter Durchlauf vorwärts");
        assert_eq!(
            markers(&mut bench, 0.0),
            1,
            "ein Sprung über mehrere Durchläufe meldet einmal"
        );
    }

    #[test]
    fn later_children_take_over_a_shared_lane() {
        let mut bench = Bench::new();
        let lane = bench.lane(1.0);
        let one = std::slice::from_ref(&lane);
        let tl = open(&mut bench, waiting());
        let first = [Key::to(Goal::Add(4.0.into()))];
        let second = [Key::to(Goal::Mul(2.0.into()))];
        add(
            &mut bench,
            tl,
            &child(one, &first, 100.0, Easing::Linear),
            Position::End(Nudge::None),
        );
        add(
            &mut bench,
            tl,
            &child(one, &second, 100.0, Easing::Linear),
            Position::End(Nudge::Plus(100.0)),
        );
        bench.send(ClipCommand::Seal(tl));
        let mut seen = Vec::new();
        for time in [0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 120.0] {
            bench.send(ClipCommand::Seek(tl, time));
            seen.push(bench.value(lane));
        }
        assert_eq!(seen, [1.0, 3.0, 5.0, 5.0, 5.0, 7.5, 10.0, 5.0]);
        bench.send(ClipCommand::Revert(tl));
        assert_eq!(bench.value(lane), 1.0);
    }

    fn running(
        bench: &mut Bench,
        lane: Handle,
        to: f64,
        duration: f64,
        composition: Composition,
    ) -> Handle {
        let keys = [Key::to(to)];
        let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys)
            .lasting(duration)
            .eased(Easing::Linear)
            .composed(composition)];
        bench.clip(&tracks, Playback::default())
    }

    #[test]
    fn replace_gives_the_lane_to_the_newest_start() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let first = running(&mut bench, lane, 100.0, 1000.0, Composition::Replace);
        let second = running(&mut bench, lane, -100.0, 200.0, Composition::Replace);
        bench.frame(0.0);
        bench.frame(100.0);
        assert_eq!(bench.value(lane), -50.0, "der spätere Start gewinnt");
        bench.frame(300.0);
        assert_eq!(bench.value(lane), -100.0);
        assert_eq!(bench.head(second).stage(), Stage::Done);
        bench.frame(400.0);
        assert_eq!(
            bench.value(lane),
            40.0,
            "ein fertiger Clip gibt die Spur frei"
        );
        bench.send(ClipCommand::Restart(second));
        bench.frame(500.0);
        bench.frame(600.0);
        assert_eq!(bench.value(lane), -50.0, "Neustart schreibt wieder");
        bench.send(ClipCommand::Restart(first));
        bench.frame(610.0);
        bench.frame(650.0);
        assert_eq!(
            bench.value(lane),
            4.0,
            "der Neustart bekommt den neuen Rang"
        );
        bench.send(ClipCommand::Pause(first));
        bench.frame(700.0);
        assert_eq!(bench.value(lane), -100.0, "pausiert beansprucht nichts");
    }

    #[test]
    fn a_waiting_delay_claims_nothing() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        running(&mut bench, lane, 100.0, 1000.0, Composition::Replace);
        let keys = [Key::between(7.0, 9.0)];
        let late = [TrackSpec::new(std::slice::from_ref(&lane), &keys)
            .lasting(100.0)
            .after(500.0)];
        bench.clip(&late, Playback::default());
        bench.frame(0.0);
        bench.frame(200.0);
        assert_eq!(bench.value(lane), 20.0);
    }

    #[test]
    fn blends_add_up_and_leave_nothing_behind() {
        let mut bench = Bench::new();
        let lane = bench.lane(5.0);
        let one = running(&mut bench, lane, 15.0, 100.0, Composition::Blend);
        let two = running(&mut bench, lane, 25.0, 200.0, Composition::Blend);
        bench.frame(0.0);
        bench.frame(50.0);
        assert_eq!(bench.value(lane), 5.0 + 5.0 + 5.0);
        bench.frame(300.0);
        assert_eq!(bench.value(lane), 35.0);
        bench.send(ClipCommand::Seek(one, 0.0));
        assert_eq!(
            bench.value(lane),
            25.0,
            "Zurückspringen nimmt nur den eigenen Anteil"
        );
        bench.send(ClipCommand::Seek(one, 100.0));
        assert_eq!(bench.value(lane), 35.0);
        bench.send(ClipCommand::Revert(two));
        assert_eq!(bench.value(lane), 15.0);
        bench.send(ClipCommand::Remove(one));
        assert_eq!(
            bench.value(lane),
            15.0,
            "entfernen behält den Anteil im Grundwert"
        );
        let mut clips = Vec::new();
        for _ in 0..1000 {
            let base = bench.value(lane);
            clips.push(running(
                &mut bench,
                lane,
                base + 1.0,
                10.0,
                Composition::Blend,
            ));
            bench.send(ClipCommand::Complete(*clips.last().expect("Clip")));
        }
        assert_eq!(bench.value(lane), 1015.0);
        let settled = bench.clips.desk.claims.capacity();
        for clip in clips {
            bench.send(ClipCommand::Remove(clip));
        }
        assert_eq!(bench.clips.clips.len(), 0);
        assert_eq!(bench.clips.desk.claims.capacity(), settled);
        assert_eq!(bench.value(lane), 1015.0);
    }

    #[test]
    fn blend_survives_stretch_and_restart() {
        let mut bench = Bench::new();
        let lane = bench.lane(10.0);
        let clip = running(&mut bench, lane, 30.0, 100.0, Composition::Blend);
        bench.send(ClipCommand::Seek(clip, 50.0));
        assert_eq!(bench.value(lane), 20.0);
        assert_eq!(bench.send(ClipCommand::Stretch(clip, 200.0)), Reply::NONE);
        assert_eq!(bench.value(lane), 20.0);
        bench.send(ClipCommand::Complete(clip));
        assert_eq!(bench.value(lane), 30.0);
        bench.send(ClipCommand::Restart(clip));
        assert_eq!(bench.value(lane), 30.0, "neuer Lauf legt auf den Stand auf");
        bench.send(ClipCommand::Complete(clip));
        assert_eq!(bench.value(lane), 50.0);
    }

    #[test]
    fn none_writes_without_a_claim() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        running(&mut bench, lane, 100.0, 100.0, Composition::Replace);
        running(&mut bench, lane, -100.0, 100.0, Composition::None);
        bench.frame(0.0);
        bench.frame(50.0);
        assert_eq!(
            bench.value(lane),
            -50.0,
            "ohne Anspruch schreibt trotz höherem Rang"
        );
    }

    #[test]
    fn one_lane_has_one_composition_per_clip() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let one = std::slice::from_ref(&lane);
        let early = [Key::to(1.0).lasting(10.0)];
        let late = [Key::to(2.0).lasting(10.0).after(20.0)];
        let tracks = [
            TrackSpec::new(one, &early),
            TrackSpec::new(one, &late).composed(Composition::Blend),
        ];
        assert_eq!(bench.create(&tracks, waiting()), Reply::REJECTED);
    }

    #[test]
    fn modifiers_shape_the_output() {
        let points = [0.0, 10.0, 50.0, 100.0];
        let cases: [(&[Modifier<'_>], f64, f64); 8] = [
            (&[Modifier::Clamp(0.0, 30.0)], 47.0, 30.0),
            (&[Modifier::Round(1)], 47.26, 47.3),
            (&[Modifier::Grid(5.0)], 47.0, 45.0),
            (&[Modifier::SnapTo(&points)], 31.0, 50.0),
            (&[Modifier::SnapTo(&points)], 29.0, 10.0),
            (&[Modifier::Wrap(0.0, 360.0)], -30.0, 330.0),
            (
                &[Modifier::MapRange([0.0, 100.0], [10.0, 20.0])],
                50.0,
                15.0,
            ),
            (
                &[Modifier::Grid(7.0), Modifier::Clamp(0.0, 40.0)],
                47.0,
                40.0,
            ),
        ];
        for (modifiers, end, expected) in cases {
            let mut bench = Bench::new();
            let lane = bench.lane(0.0);
            let keys = [Key::to(end)];
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys).modified(modifiers)];
            let clip = bench.clip(&tracks, waiting());
            bench.send(ClipCommand::Complete(clip));
            assert!(
                (bench.value(lane) - expected).abs() < 1e-9,
                "{modifiers:?}: {}",
                bench.value(lane)
            );
        }
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(1.0)];
        let one = std::slice::from_ref(&lane);
        let unsorted = [5.0, 1.0];
        for bad in [
            Modifier::Clamp(3.0, 1.0),
            Modifier::Round(40),
            Modifier::Grid(0.0),
            Modifier::SnapTo(&[]),
            Modifier::SnapTo(&unsorted),
            Modifier::Wrap(1.0, 1.0),
            Modifier::MapRange([1.0, 1.0], [0.0, 1.0]),
            Modifier::Clamp(f64::NAN, 1.0),
        ] {
            let modifiers = [bad];
            let tracks = [TrackSpec::new(one, &keys).modified(&modifiers)];
            assert_eq!(bench.create(&tracks, waiting()), Reply::REJECTED, "{bad:?}");
        }
        let many = [Modifier::Round(1); Modifier::LIMIT + 1];
        assert_eq!(
            bench.create(&[TrackSpec::new(one, &keys).modified(&many)], waiting()),
            Reply::REJECTED
        );
    }

    #[test]
    fn modifiers_survive_a_timeline_graft() {
        let mut bench = Bench::new();
        let first = bench.lane(0.0);
        let second = bench.lane(0.0);
        let low = [0.0, 5.0];
        let high = [0.0, 80.0];
        let keys = [Key::to(100.0)];
        let tl = open(&mut bench, waiting());
        for (lane, points) in [(&first, &low), (&second, &high)] {
            let modifiers = [Modifier::SnapTo(points)];
            let tracks = [TrackSpec::new(std::slice::from_ref(lane), &keys).modified(&modifiers)];
            add(&mut bench, tl, &tracks, Position::At(0.0));
        }
        bench.send(ClipCommand::Seal(tl));
        bench.send(ClipCommand::Complete(tl));
        assert_eq!((bench.value(first), bench.value(second)), (5.0, 80.0));
    }

    #[test]
    fn random_stagger_is_seeded() {
        let a = Stagger::step(10.0).from(Origin::Random(3));
        let b = Stagger::step(10.0).from(Origin::Random(4));
        let list = |stagger: &Stagger| {
            let reach = stagger.reach(8);
            (0..8)
                .map(|index| stagger.at(index, 8, reach))
                .collect::<Vec<_>>()
        };
        assert_eq!(list(&a), list(&a));
        assert_ne!(list(&a), list(&b));
        assert!(list(&a).iter().all(|value| (0.0..=70.0).contains(value)));
        let mut sorted = list(&a);
        sorted.sort_by(f64::total_cmp);
        sorted.dedup();
        assert!(sorted.len() >= 6, "{sorted:?}");
    }

    fn follow(bench: &mut Bench, lane: Handle, motion: Motion, group: u32) -> Handle {
        let reply = bench.clips.follow(
            FollowCommand::Motion {
                lane,
                channel: 0,
                motion,
                group,
            },
            &mut bench.lanes,
        );
        Handle::from_raw(reply.id().expect("Folger"))
    }

    fn aim(bench: &mut Bench, follower: Handle, target: f64) -> Reply {
        bench
            .clips
            .follow(FollowCommand::Set(follower, target), &mut bench.lanes)
    }

    #[test]
    fn a_new_target_keeps_value_and_speed() {
        const STEP: f64 = 0.1;
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let follower = follow(&mut bench, lane, Motion::spring(Spring::default()), 0);
        assert_eq!(aim(&mut bench, follower, 100.0), Reply::NONE);
        let mut time = 0.0;
        let mut seen = Vec::new();
        for _ in 0..3000 {
            bench.frame(time);
            seen.push(bench.value(lane));
            time += STEP;
        }
        let before = (seen[seen.len() - 1] - seen[seen.len() - 2]) / (STEP / 1000.0);
        assert!(before > 50.0, "{before}");
        aim(&mut bench, follower, -100.0);
        assert!(
            (bench.clips.follower(follower).expect("Folger").velocity() - before).abs()
                < before * 0.01
        );
        bench.frame(time);
        let after = (bench.value(lane) - seen[seen.len() - 1]) / (STEP / 1000.0);
        assert!(
            (after - before).abs() < before * 0.01,
            "{before} und {after}"
        );
        for _ in 0..40_000 {
            time += 1.0;
            bench.frame(time);
        }
        assert_eq!(bench.value(lane), -100.0);
        assert!(!bench.clips.running());
        aim(&mut bench, follower, 50.0);
        assert!(bench.clips.running());
    }

    #[test]
    fn followers_share_lanes_by_rank() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        running(&mut bench, lane, 1000.0, 1000.0, Composition::Replace);
        let follower = follow(&mut bench, lane, Motion::timed(0.1, Easing::Linear), 0);
        assert_eq!(
            follow(&mut bench, lane, Motion::timed(0.1, Easing::Linear), 0),
            follower,
            "je Kanal ein Folger"
        );
        bench.frame(0.0);
        bench.frame(10.0);
        aim(&mut bench, follower, -50.0);
        bench.frame(20.0);
        bench.frame(70.0);
        assert!(
            bench.value(lane) < 0.0,
            "das neue Ziel gewinnt: {}",
            bench.value(lane)
        );
        bench.frame(400.0);
        bench.frame(500.0);
        assert!(
            bench.value(lane) > 0.0,
            "ein fertiger Folger gibt die Spur frei"
        );
        assert_eq!(aim(&mut bench, Handle::from_raw(5), 1.0), Reply::UNKNOWN);
        assert_eq!(
            bench
                .clips
                .follow(FollowCommand::Remove(follower), &mut bench.lanes),
            Reply::NONE
        );
        assert_eq!(aim(&mut bench, follower, 1.0), Reply::UNKNOWN);
    }

    #[test]
    fn states_move_their_followers_together() {
        let mut bench = Bench::new();
        let (one, two) = (bench.lane(0.0), bench.lane(0.0));
        let motion = Motion::timed(0.1, Easing::Linear);
        let first = follow(&mut bench, one, motion, 0);
        let second = follow(&mut bench, two, motion, 0);
        const HOVER: u32 = 2;
        let bundle = [(first, 10.0), (second, 20.0)];
        let send = |bench: &mut Bench, command: FollowCommand<'_>| {
            bench.clips.follow(command, &mut bench.lanes)
        };
        assert_eq!(send(&mut bench, FollowCommand::Go(HOVER)), Reply::UNKNOWN);
        assert_eq!(
            send(&mut bench, FollowCommand::Define(HOVER, &bundle)),
            Reply::NONE
        );
        assert_eq!(send(&mut bench, FollowCommand::Go(HOVER)), Reply::NONE);
        bench.frame(0.0);
        bench.frame(200.0);
        assert_eq!((bench.value(one), bench.value(two)), (10.0, 20.0));
        send(&mut bench, FollowCommand::Remove(first));
        send(
            &mut bench,
            FollowCommand::Define(HOVER, &[(first, 1.0), (second, 2.0)]),
        );
        assert_eq!(send(&mut bench, FollowCommand::Go(HOVER)), Reply::NONE);
        bench.frame(300.0);
        bench.frame(500.0);
        assert_eq!(
            (bench.value(one), bench.value(two)),
            (10.0, 2.0),
            "verwaiste Kennung wird übergangen"
        );
        assert_eq!(
            send(&mut bench, FollowCommand::Define(HOVER, &[])),
            Reply::NONE
        );
        assert_eq!(send(&mut bench, FollowCommand::Go(HOVER)), Reply::UNKNOWN);
        assert!(!FollowCommand::Define(1, &[(first, f64::NAN)]).finite());
        assert!(!FollowCommand::Set(first, f64::INFINITY).finite());
    }

    #[test]
    fn groups_act_on_every_member() {
        let mut bench = Bench::new();
        let (a, b, c) = (bench.lane(1.0), bench.lane(2.0), bench.lane(3.0));
        let keys = [Key::to(100.0)];
        let start = |bench: &mut Bench, lane: Handle, group: u32| {
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys).eased(Easing::Linear)];
            bench.clip(
                &tracks,
                Playback {
                    group,
                    ..Playback::default()
                },
            )
        };
        let member = start(&mut bench, a, 5);
        let other = start(&mut bench, b, 6);
        let follower = follow(&mut bench, c, Motion::timed(1.0, Easing::Linear), 5);
        aim(&mut bench, follower, 100.0);
        let open = bench
            .send(ClipCommand::Open(Playback {
                group: 5,
                ..Playback::default()
            }))
            .id()
            .expect("offen");
        let group =
            |bench: &mut Bench, command: GroupCommand| bench.clips.group(command, &mut bench.lanes);
        bench.frame(0.0);
        bench.frame(100.0);
        assert_eq!(group(&mut bench, GroupCommand::Pause(5)), Reply::NONE);
        bench.frame(500.0);
        assert!((bench.value(a) - 10.9).abs() < 1e-9);
        assert!((bench.value(c) - 12.7).abs() < 1e-9, "{}", bench.value(c));
        assert!(bench.value(b) > 40.0);
        group(&mut bench, GroupCommand::Resume(5));
        bench.frame(600.0);
        bench.frame(700.0);
        assert!((bench.value(a) - 20.8).abs() < 1e-9, "{}", bench.value(a));
        assert!((bench.value(c) - 22.4).abs() < 1e-9, "{}", bench.value(c));
        assert_eq!(group(&mut bench, GroupCommand::Revert(5)), Reply::NONE);
        assert_eq!((bench.value(a), bench.value(c)), (1.0, 3.0));
        assert!(bench.clips.get(member).is_none() && bench.clips.follower(follower).is_none());
        assert!(bench.clips.get(Handle::from_raw(open)).is_none());
        assert!(bench.clips.get(other).is_some());
        assert_eq!(group(&mut bench, GroupCommand::Remove(6)), Reply::NONE);
        assert_eq!(bench.clips.clips.len(), 0);
        assert!(bench.value(b) > 40.0, "entfernen lässt den Stand stehen");
        assert_eq!(group(&mut bench, GroupCommand::Remove(0)), Reply::REJECTED);
        assert_eq!(group(&mut bench, GroupCommand::Pause(99)), Reply::NONE);
    }

    #[test]
    fn a_group_revert_restores_the_value_before_its_first_clip() {
        for reuse in [false, true] {
            let mut bench = Bench::new();
            let lane = bench.lane(0.0);
            let start = |bench: &mut Bench, to: f64, group: u32| {
                let keys = [Key::to(to)];
                let tracks =
                    [TrackSpec::new(std::slice::from_ref(&lane), &keys).eased(Easing::Linear)];
                bench.clip(
                    &tracks,
                    Playback {
                        group,
                        ..Playback::default()
                    },
                )
            };
            let filler = reuse.then(|| start(&mut bench, 7.0, 9));
            bench.frame(0.0);
            start(&mut bench, 50.0, 5);
            bench.frame(10.0);
            bench.frame(2000.0);
            assert_eq!(bench.value(lane), 50.0);
            if let Some(filler) = filler {
                bench.send(ClipCommand::Remove(filler));
            }
            start(&mut bench, 100.0, 5);
            bench.frame(2010.0);
            bench.frame(2300.0);
            assert!(bench.value(lane) > 50.0);
            bench.clips.group(GroupCommand::Revert(5), &mut bench.lanes);
            assert_eq!(bench.value(lane), 0.0, "Wiederverwendung {reuse}");
        }
    }

    #[test]
    fn revert_restores_the_creation_value_like_the_reference_even_before_the_start() {
        let make = |bench: &mut Bench, lane: Handle, playback: Playback, delay: f64| {
            let keys = [Key::to(100.0)];
            let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys)
                .lasting(1000.0)
                .after(delay)
                .eased(Easing::Linear)];
            bench.clip(&tracks, playback)
        };
        let host = |bench: &mut Bench, lane: Handle| {
            bench
                .lanes
                .dispatch(LaneCommand::Set(lane, [50.0, 0.0, 0.0, 0.0]));
        };
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let clip = make(&mut bench, lane, waiting(), 0.0);
        bench.frame(0.0);
        bench.frame(16.0);
        host(&mut bench, lane);
        bench.send(ClipCommand::Revert(clip));
        assert_eq!(bench.value(lane), 0.0, "nie gestartet");

        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let clip = make(&mut bench, lane, Playback::default(), 0.0);
        host(&mut bench, lane);
        bench.send(ClipCommand::Revert(clip));
        assert_eq!(bench.value(lane), 0.0, "kein Takt");

        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let clip = make(&mut bench, lane, Playback::default(), 500.0);
        bench.frame(0.0);
        bench.frame(16.0);
        host(&mut bench, lane);
        bench.send(ClipCommand::Revert(clip));
        assert_eq!(bench.value(lane), 0.0, "in der Verzögerung");

        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        make(
            &mut bench,
            lane,
            Playback {
                group: 3,
                ..waiting()
            },
            0.0,
        );
        bench.frame(0.0);
        host(&mut bench, lane);
        bench.clips.group(GroupCommand::Revert(3), &mut bench.lanes);
        assert_eq!(bench.value(lane), 0.0, "Gruppe");
    }

    #[test]
    fn huge_values_never_leave_a_lane_infinite() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::between(-1e308, 1e308)];
        let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &keys)
            .lasting(100.0)
            .eased(Easing::Linear)];
        let clip = bench.clip(&tracks, waiting());
        bench.send(ClipCommand::Seek(clip, 50.0));
        assert_eq!(bench.value(lane), 0.0);
        bench.send(ClipCommand::Seek(clip, 75.0));
        assert_eq!(bench.value(lane), 5e307);
        let overshoot = [Key::between(0.0, f64::MAX)];
        let tracks = [TrackSpec::new(std::slice::from_ref(&lane), &overshoot)
            .lasting(100.0)
            .eased(Easing::Back(Shape::Out, 5.0))];
        let clip = bench.clip(&tracks, waiting());
        for time in 0..=100 {
            bench.send(ClipCommand::Seek(clip, f64::from(time)));
            assert!(bench.value(lane).is_finite(), "{time}");
        }
        assert_eq!(bench.value(lane), f64::MAX);
    }

    struct Replay;

    impl Replay {
        fn read(bake: &Bake, offset: f64) -> f64 {
            let samples = bake.samples();
            let at = samples
                .partition_point(|sample| sample.offset <= offset)
                .saturating_sub(1)
                .min(samples.len() - 2);
            let (left, right) = (samples[at], samples[at + 1]);
            let width = right.offset - left.offset;
            if width <= 0.0 || offset >= right.offset {
                return right.value;
            }
            let share = (offset - left.offset) / width;
            Maths::lerp(left.value, right.value, left.easing.apply(share))
        }

        fn worst(bench: &mut Bench, clip: Handle, lane: Handle, bake: &Bake) -> f64 {
            let head = bench.head(clip);
            let mut most = 0.0f64;
            for number in 0..4000 {
                let offset = (f64::from(number) + 0.37) / 4000.0;
                let time = offset * head.iteration();
                bench.send(ClipCommand::Seek(clip, time));
                let exact = time * 1e6;
                let offset = exact.round() / (head.iteration() * 1e6);
                let off = (bench.value(lane) - Self::read(bake, offset)).abs();
                most = most.max(off);
            }
            most
        }

        fn bake(bench: &Bench, clip: Handle, lane: Handle, tolerance: f64) -> Bake {
            let clip = bench.clips.get(clip).expect("Clip");
            Bake::of(clip, lane, 0, tolerance, Bake::LIMIT).expect("Ausfuhr")
        }
    }

    #[test]
    fn bake_passes_bezier_and_steps_through() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let curve = Bezier::new(0.3, 0.1, 0.2, 1.4).expect("Bezier");
        let keys = [
            Key::between(10.0, 50.0)
                .lasting(200.0)
                .after(100.0)
                .eased(Easing::Bezier(curve)),
            Key::between(70.0, 90.0)
                .lasting(300.0)
                .eased(Easing::Steps(4, Jump::End)),
            Key::to(0.0)
                .lasting(400.0)
                .after(200.0)
                .eased(Easing::Linear),
        ];
        let other = bench.lane(0.0);
        let clip = bench.clip(
            &[
                TrackSpec::new(&[lane], &keys),
                TrackSpec::new(&[other], &[Key::to(1.0)]),
            ],
            Playback {
                repeat: Repeat::Times(2),
                gap: 50.0,
                alternate: true,
                speed: 2.0,
                ..waiting()
            },
        );
        let bake = Replay::bake(&bench, clip, lane, 1e-3);
        let seen: Vec<(f64, f64)> = bake
            .samples()
            .iter()
            .map(|sample| (sample.offset, sample.value))
            .collect();
        let expected = [
            (0.0, 10.0),
            (100.0 / 1200.0, 10.0),
            (300.0 / 1200.0, 50.0),
            (300.0 / 1200.0, 70.0),
            (600.0 / 1200.0, 90.0),
            (800.0 / 1200.0, 90.0),
            (1.0, 0.0),
        ];
        assert_eq!(seen.len(), expected.len(), "{seen:?}");
        for (got, want) in seen.iter().zip(expected) {
            assert!((got.0 - want.0).abs() < 1e-12, "{seen:?}");
            assert_eq!(got.1, want.1, "{seen:?}");
        }
        let easings: Vec<Easing> = bake.samples().iter().map(|sample| sample.easing).collect();
        assert!(matches!(easings[1], Easing::Bezier(found) if found.points() == curve.points()));
        assert!(matches!(easings[3], Easing::Steps(4, Jump::End)));
        assert!(matches!(easings[5], Easing::Linear));
        assert_eq!(bake.error(), 0.0);
        assert_eq!(bake.duration(), 600.0);
        assert_eq!(bake.delay(), 0.0);
        assert_eq!(bake.gap(), 25.0);
        assert_eq!(bake.repeat(), Repeat::Times(2));
        assert_eq!(bake.heading(), Sense::Alternate);
        assert_eq!(bake.composition(), Composition::Replace);
        assert_eq!(bake.origin(), 0.0);
        bench.send(ClipCommand::Rate(clip, 1.0));
        assert!(Replay::worst(&mut bench, clip, lane, &bake) < 1e-4);
    }

    #[test]
    fn bake_reports_delay_and_direction() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let cases = [
            (false, false, Sense::Normal),
            (true, false, Sense::Reverse),
            (false, true, Sense::Alternate),
            (true, true, Sense::AlternateReverse),
        ];
        for (reversed, alternate, heading) in cases {
            let clip = bench.clip(
                &[TrackSpec::new(&[lane], &[Key::to(1.0)]).after(250.0)],
                Playback {
                    repeat: Repeat::Endless,
                    reversed,
                    alternate,
                    ..waiting()
                },
            );
            let bake = Replay::bake(&bench, clip, lane, 1e-4);
            assert_eq!(bake.heading(), heading);
            assert_eq!(bake.repeat(), Repeat::Endless);
            assert_eq!((bake.delay(), bake.duration()), (250.0, 1000.0));
        }
    }

    #[test]
    fn bake_stays_within_its_tolerance() {
        let curves = [
            Easing::Power(Shape::InOut, 3.0),
            Easing::Elastic(Shape::Out, 1.0, 0.3),
            Easing::Bounce(Shape::Out),
            Easing::Back(Shape::InOut, 1.7),
            Easing::Circ(Shape::In),
            Easing::Spring(Spring::default()),
        ];
        for easing in curves {
            let mut bench = Bench::new();
            let lane = bench.lane(0.0);
            let clip = bench.clip(
                &[TrackSpec::new(&[lane], &[Key::to(500.0)]).eased(easing)],
                waiting(),
            );
            let bake = Replay::bake(&bench, clip, lane, 0.25);
            assert!(bake.error() <= 0.25, "{easing:?}");
            assert!(
                bake.samples().len() < 400,
                "{easing:?}: {}",
                bake.samples().len()
            );
            let worst = Replay::worst(&mut bench, clip, lane, &bake);
            assert!(worst <= 0.3, "{easing:?}: {worst}");
        }
    }

    #[test]
    fn bake_keeps_jumps_exact_and_small() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let rules = [Modifier::Grid(25.0)];
        let clip = bench.clip(
            &[TrackSpec::new(&[lane], &[Key::to(100.0)])
                .eased(Easing::Linear)
                .modified(&rules)],
            waiting(),
        );
        let bake = Replay::bake(&bench, clip, lane, 0.01);
        assert!(bake.error() < 1e-12);
        assert_eq!(bake.samples().len(), 10, "{:?}", bake.samples());
        assert!(Replay::worst(&mut bench, clip, lane, &bake) <= 0.01);
    }

    #[test]
    fn bake_follows_playback_easing_and_nested_windows() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let clip = bench.clip(
            &[TrackSpec::new(&[lane], &[Key::to(100.0)]).eased(Easing::Linear)],
            Playback {
                easing: Some(Easing::Power(Shape::In, 3.0)),
                ..waiting()
            },
        );
        let bake = Replay::bake(&bench, clip, lane, 0.05);
        assert!(bake.samples().len() > 8);
        assert!(Replay::worst(&mut bench, clip, lane, &bake) <= 0.06);

        let timeline = open(&mut bench, waiting());
        let (target, climb) = ([lane], [Key::between(0.0, 100.0)]);
        let rising = [TrackSpec::new(&target, &climb)
            .lasting(300.0)
            .eased(Easing::Sine(Shape::InOut))];
        let looping = ClipSpec {
            tracks: &rising,
            playback: Playback {
                repeat: Repeat::Times(3),
                alternate: false,
                easing: Some(Easing::Power(Shape::Out, 2.0)),
                ..Playback::default()
            },
        };
        bench.send(ClipCommand::Add(
            timeline,
            Piece::Spec(&looping),
            Position::At(100.0),
        ));
        add(
            &mut bench,
            timeline,
            &[TrackSpec::new(&[lane], &[Key::to(-40.0)]).lasting(500.0)],
            Position::End(Nudge::Plus(200.0)),
        );
        assert_eq!(bench.send(ClipCommand::Seal(timeline)), Reply::NONE);
        let bake = Replay::bake(&bench, timeline, lane, 0.1);
        assert!(bake.error() <= 0.1);
        assert!(bake.samples().len() < 600, "{}", bake.samples().len());
        let worst = Replay::worst(&mut bench, timeline, lane, &bake);
        assert!(worst <= 0.15, "{worst}");
    }

    #[test]
    fn bake_stops_at_its_limit_and_says_so() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let clip = bench.clip(
            &[
                TrackSpec::new(&[lane], &[Key::to(1000.0)]).eased(Easing::Elastic(
                    Shape::Out,
                    1.0,
                    0.1,
                )),
            ],
            waiting(),
        );
        let found = bench.clips.get(clip).expect("Clip");
        for limit in [2, 3, 4, 17, 64] {
            let bake = Bake::of(found, lane, 0, 1e-9, limit).expect("Ausfuhr");
            assert_eq!(bake.samples().len(), limit);
            assert!(bake.error() > 1e-9);
        }
    }

    #[test]
    fn bake_rejects_what_it_cannot_describe() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let other = bench.lane(0.0);
        let keys = [
            Key::to(1.0).eased(Easing::Linear),
            Key::to(2.0),
            Key::to(3.0),
        ];
        let clip = bench.clip(&[TrackSpec::new(&[lane], &keys)], waiting());
        let still = bench.clip(
            &[TrackSpec::new(&[lane], &[Key::to(1.0)])],
            Playback {
                speed: 0.0,
                ..waiting()
            },
        );
        let draft = open(&mut bench, waiting());
        let found = |bench: &Bench, clip: Handle, lane: Handle, tolerance: f64, limit: usize| {
            let clip = bench.clips.get(clip).expect("Clip");
            Bake::of(clip, lane, 0, tolerance, limit).is_some()
        };
        assert!(found(&bench, clip, lane, 0.1, Bake::LIMIT));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
            assert!(!found(&bench, clip, lane, bad, Bake::LIMIT), "{bad}");
        }
        for limit in [0, 1, Bake::LIMIT + 1, usize::MAX, 3] {
            assert!(!found(&bench, clip, lane, 0.1, limit), "{limit}");
        }
        assert!(!found(&bench, clip, other, 0.1, Bake::LIMIT));
        let one = bench.clips.get(clip).expect("Clip");
        assert!(Bake::of(one, lane, 1, 0.1, Bake::LIMIT).is_none());
        assert!(!found(&bench, still, lane, 0.1, Bake::LIMIT));
        assert!(!found(&bench, draft, lane, 0.1, Bake::LIMIT));
    }

    #[test]
    fn bake_of_an_instant_clip_is_two_equal_samples() {
        let mut bench = Bench::new();
        let lane = bench.lane(5.0);
        let clip = bench.clip(
            &[TrackSpec::new(&[lane], &[Key::to(9.0)]).lasting(0.0)],
            waiting(),
        );
        let bake = Replay::bake(&bench, clip, lane, 0.1);
        let seen: Vec<(f64, f64)> = bake
            .samples()
            .iter()
            .map(|sample| (sample.offset, sample.value))
            .collect();
        assert_eq!(seen, [(0.0, 9.0), (1.0, 9.0)]);
        assert_eq!(bake.duration(), 0.0);
    }

    #[test]
    fn fuzz_bakes_stay_finite_ordered_and_bounded() {
        let mut random = Random::seeded(77.0);
        let values = [0.0, 1.0, -3.5, 1e300, -1e308, 1e-300, 250.0];
        for round in 0..300 {
            let mut bench = Bench::new();
            let lane = bench.lane(0.0);
            let mut keys = Vec::new();
            for _ in 0..1 + random.pick(4).expect("Zahl") {
                let easing = [
                    Easing::Linear,
                    Easing::Power(Shape::Out, 2.0),
                    Easing::Steps(3, Jump::Both),
                    Easing::Elastic(Shape::InOut, 2.0, 0.2),
                    Easing::Expo(Shape::In),
                ][random.pick(5).expect("Zahl")];
                let value = values[random.pick(values.len()).expect("Zahl")];
                let span = [0.0, 1e-6, 3.0, 400.0][random.pick(4).expect("Zahl")];
                let wait = [0.0, 0.0, 50.0][random.pick(3).expect("Zahl")];
                keys.push(Key::to(value).lasting(span).after(wait).eased(easing));
            }
            let rules = [Modifier::Wrap(0.0, 7.0)];
            let mut track = TrackSpec::new(std::slice::from_ref(&lane), &keys);
            if random.unit() < 0.3 {
                track = track.modified(&rules);
            }
            let reply = bench.create(
                &[track],
                Playback {
                    easing: (random.unit() < 0.3).then_some(Easing::Back(Shape::InOut, 3.0)),
                    ..waiting()
                },
            );
            let Some(id) = reply.id() else {
                continue;
            };
            let clip = bench.clips.get(Handle::from_raw(id)).expect("Clip");
            let limit = 2 + random.pick(300).expect("Zahl");
            let tolerance = [1e-12, 0.5, 1e290][random.pick(3).expect("Zahl")];
            let Some(bake) = Bake::of(clip, lane, 0, tolerance, limit) else {
                continue;
            };
            let samples = bake.samples();
            assert!((2..=limit).contains(&samples.len()), "Runde {round}");
            assert_eq!(samples[0].offset, 0.0, "Runde {round}");
            assert_eq!(samples[samples.len() - 1].offset, 1.0, "Runde {round}");
            assert!(
                samples
                    .windows(2)
                    .all(|pair| pair[0].offset <= pair[1].offset),
                "Runde {round}"
            );
            assert!(
                samples.iter().all(|sample| sample.value.is_finite()),
                "Runde {round}"
            );
            assert!(bake.error().is_finite(), "Runde {round}");
        }
    }

    #[test]
    fn stretching_never_makes_touching_keys_overlap() {
        let mut refused = Vec::new();
        for step in 1..200 {
            let mut bench = Bench::new();
            let lanes = [bench.lane(0.0)];
            let first = [Key::to(10.0).lasting(33.3), Key::to(20.0).lasting(66.7)];
            let second = [Key::to(30.0)];
            let tracks = [
                TrackSpec::new(&lanes, &first).eased(Easing::Linear),
                TrackSpec::new(&lanes, &second)
                    .lasting(100.0)
                    .after(100.0)
                    .eased(Easing::Linear),
            ];
            let clip = bench.clip(&tracks, Playback::default());
            let length = 100.0 + f64::from(step) * 1.234_567_8;
            if bench.send(ClipCommand::Stretch(clip, length)) != Reply::NONE {
                refused.push(length);
            }
        }
        assert!(refused.is_empty(), "abgelehnt: {refused:?}");
    }

    #[test]
    fn a_clip_stretched_to_almost_nothing_can_stretch_back() {
        for tiny in [1e-7, 4e-7, 1e-12, 1.5e-6, 2.6e-6, 3.7e-5, 0.0123] {
            let mut bench = Bench::new();
            let (lane, clip) = line(&mut bench, &[Key::to(100.0)], waiting());
            bench.send(ClipCommand::Stretch(clip, tiny));
            assert_eq!(
                bench.send(ClipCommand::Stretch(clip, 1000.0)),
                Reply::NONE,
                "{tiny}"
            );
            assert_eq!(bench.head(clip).iteration(), 1000.0, "{tiny}");
            bench.send(ClipCommand::Play(clip));
            bench.frame(0.0);
            bench.frame(500.0);
            assert_eq!(bench.value(lane), 50.0, "{tiny}");
        }
    }

    fn fired(bench: &mut Bench, timeline: Handle, time: f64) -> Vec<u32> {
        bench.send(ClipCommand::Seek(timeline, time));
        bench
            .signals()
            .iter()
            .filter_map(|signal| match signal {
                ClipSignal::Marker(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_fast_child_is_shorter_in_its_timeline() {
        let mut bench = Bench::new();
        let (lane, other) = (bench.lane(0.0), bench.lane(0.0));
        let keys = [Key::to(100.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 1000.0, Easing::Linear);
        let fast = ClipSpec {
            tracks: &tracks,
            playback: Playback {
                speed: 2.0,
                ..Playback::default()
            },
        };
        let tl = open(&mut bench, waiting());
        assert_eq!(
            bench.send(ClipCommand::Add(
                tl,
                Piece::Spec(&fast),
                Position::End(Nudge::None)
            )),
            Reply::NONE
        );
        let inner = open(
            &mut bench,
            Playback {
                speed: 4.0,
                ..Playback::default()
            },
        );
        let next = child(std::slice::from_ref(&other), &keys, 400.0, Easing::Linear);
        add(&mut bench, inner, &next, Position::End(Nudge::None));
        assert_eq!(
            bench.send(ClipCommand::Add(
                tl,
                Piece::Open(inner),
                Position::AfterPrevious(Nudge::None)
            )),
            Reply::NONE
        );
        bench.send(ClipCommand::Seal(tl));
        assert_eq!(bench.head(tl).duration(), Some(600.0));
        let windows = bench.clips.get(tl).expect("Timeline").track().windows();
        assert_eq!(windows[2].offset(), 500.0);
        let mut seen = Vec::new();
        for time in [250.0, 500.0, 550.0, 600.0] {
            bench.send(ClipCommand::Seek(tl, time));
            seen.push((bench.value(lane), bench.value(other)));
        }
        assert_eq!(
            seen,
            [(50.0, 0.0), (100.0, 0.0), (100.0, 50.0), (100.0, 100.0)]
        );
        let frozen = ClipSpec {
            tracks: &tracks,
            playback: Playback {
                speed: 0.0,
                ..Playback::default()
            },
        };
        let tl = open(&mut bench, waiting());
        assert_eq!(
            bench.send(ClipCommand::Add(
                tl,
                Piece::Spec(&frozen),
                Position::End(Nudge::None)
            )),
            Reply::REJECTED,
            "ein stehendes Kind endet nie"
        );
    }

    #[test]
    fn markers_of_a_child_follow_its_loops_and_speed() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(1.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 1000.0, Easing::Linear);
        let lead = child(std::slice::from_ref(&lane), &keys, 200.0, Easing::Linear);
        let inner = open(
            &mut bench,
            Playback {
                repeat: Repeat::Times(1),
                alternate: true,
                ..Playback::default()
            },
        );
        add(&mut bench, inner, &tracks, Position::End(Nudge::None));
        bench.send(ClipCommand::Marker(inner, 3, Position::At(300.0)));
        let outer = open(&mut bench, waiting());
        add(&mut bench, outer, &lead, Position::End(Nudge::None));
        bench.send(ClipCommand::Add(
            outer,
            Piece::Open(inner),
            Position::End(Nudge::None),
        ));
        bench.send(ClipCommand::Seal(outer));
        assert_eq!(bench.head(outer).duration(), Some(2200.0));
        let mut seen = Vec::new();
        for time in [100.0, 400.0, 600.0, 1300.0, 1500.0, 1800.0, 2200.0] {
            seen.push(fired(&mut bench, outer, time));
        }
        let none: Vec<u32> = Vec::new();
        assert_eq!(
            seen,
            [
                none.clone(),
                none.clone(),
                vec![3],
                none.clone(),
                none.clone(),
                none,
                vec![3]
            ],
            "wie die Referenz: vorwärts bei 500, im Rücklauf des zweiten Durchgangs bei 1900"
        );
        let fast = open(
            &mut bench,
            Playback {
                speed: 2.0,
                ..Playback::default()
            },
        );
        add(&mut bench, fast, &tracks, Position::End(Nudge::None));
        bench.send(ClipCommand::Marker(fast, 4, Position::At(300.0)));
        let outer = open(&mut bench, waiting());
        add(&mut bench, outer, &lead, Position::End(Nudge::None));
        bench.send(ClipCommand::Add(
            outer,
            Piece::Open(fast),
            Position::End(Nudge::None),
        ));
        bench.send(ClipCommand::Seal(outer));
        assert_eq!(fired(&mut bench, outer, 340.0), [] as [u32; 0]);
        assert_eq!(fired(&mut bench, outer, 360.0), [4], "200 + 300 / 2");
        assert_eq!(fired(&mut bench, outer, 600.0), [] as [u32; 0]);
    }

    #[test]
    fn a_marker_on_a_round_edge_fires_on_every_entry_like_the_reference() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(1.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 1000.0, Easing::Linear);
        let tl = open(
            &mut bench,
            Playback {
                repeat: Repeat::Times(2),
                ..waiting()
            },
        );
        add(&mut bench, tl, &tracks, Position::End(Nudge::None));
        for (id, at) in [(0, 0.0), (10, 1000.0), (3, 300.0)] {
            bench.send(ClipCommand::Marker(tl, id, Position::At(at)));
        }
        bench.send(ClipCommand::Seal(tl));
        bench.signals();
        let mut seen = Vec::new();
        for time in [1.0, 500.0, 999.0, 1001.0, 1500.0, 2100.0, 2999.0, 3000.0] {
            let mut ids = fired(&mut bench, tl, time);
            ids.sort_unstable();
            seen.push(ids);
        }
        assert_eq!(
            seen,
            [
                vec![0],
                vec![3],
                vec![],
                vec![0, 10],
                vec![3],
                vec![0, 10],
                vec![3],
                vec![10]
            ]
        );
        fired(&mut bench, tl, 0.0);
        assert_eq!(fired(&mut bench, tl, 1.0), [0], "jeder neue Beginn zählt");
        let delayed = open(&mut bench, Playback::default());
        let late = [TrackSpec::new(std::slice::from_ref(&lane), &keys)
            .lasting(100.0)
            .after(50.0)];
        add(&mut bench, delayed, &late, Position::End(Nudge::None));
        bench.send(ClipCommand::Marker(delayed, 0, Position::At(0.0)));
        bench.send(ClipCommand::Seal(delayed));
        bench.signals();
        bench.frame(0.0);
        bench.frame(10.0);
        assert!(bench.signals().contains(&ClipSignal::Marker(0)));
    }

    #[test]
    fn a_refused_scrub_leaves_a_running_clip_running() {
        let mut bench = Bench::new();
        let lane = bench.lane(0.0);
        let keys = [Key::to(1.0)];
        let tracks = child(std::slice::from_ref(&lane), &keys, 9e9, Easing::Linear);
        let clip = bench.clip(&tracks, Playback::default());
        bench.signals();
        bench.clips.scrub(clip, 2.0, &mut bench.lanes);
        assert_eq!(bench.head(clip).stage(), Stage::Running);
        assert_eq!(bench.signals(), []);
        bench.clips.scrub(clip, 0.5, &mut bench.lanes);
        assert_eq!(bench.head(clip).stage(), Stage::Paused);
        assert_eq!(bench.head(clip).current_time(), 4.5e9);
    }

    #[test]
    fn a_lane_finds_its_follower_after_removals() {
        let mut bench = Bench::new();
        let (one, two) = (bench.lane(0.0), bench.lane(0.0));
        let motion = Motion::damped(0.1);
        let first = follow(&mut bench, one, motion, 0);
        let second = follow(&mut bench, two, motion, 3);
        assert_eq!(follow(&mut bench, one, motion, 0), first);
        let send = |bench: &mut Bench, command: FollowCommand<'_>| {
            bench.clips.follow(command, &mut bench.lanes)
        };
        assert_eq!(send(&mut bench, FollowCommand::Remove(first)), Reply::NONE);
        let third = follow(&mut bench, one, motion, 0);
        assert_ne!(third, first);
        assert_eq!(follow(&mut bench, one, motion, 0), third);
        assert_eq!(follow(&mut bench, two, motion, 3), second);
        bench.clips.group(GroupCommand::Remove(3), &mut bench.lanes);
        let fourth = follow(&mut bench, two, motion, 3);
        assert_ne!(fourth, second);
        assert_eq!(follow(&mut bench, two, motion, 3), fourth);
        assert_eq!(
            send(&mut bench, FollowCommand::Remove(second)),
            Reply::UNKNOWN
        );
        assert_eq!(follow(&mut bench, one, motion, 0), third);
    }

    #[test]
    fn a_backward_host_clock_never_freezes_a_clip() {
        let mut bench = Bench::new();
        let (lane, _) = line(&mut bench, &[Key::to(100.0)], Playback::default());
        let mut tempo = Tempo::new();
        let mut seen = Vec::new();
        for host in [5000.0, 5100.0, 5200.0, 1000.0, 1100.0, 1200.0] {
            if let Some(clock) = tempo.advance(host) {
                bench.clips.frame(clock, &mut bench.lanes);
            }
            seen.push(bench.value(lane));
        }
        assert_eq!(seen, [0.0, 10.0, 20.0, 20.0, 30.0, 40.0]);
    }

    struct Shots;

    impl Shots {
        const STEPS: usize = 20;

        fn clip(bench: &mut Bench, playback: Playback) -> (Handle, Handle, Handle) {
            let (lane, other) = (bench.lane(0.0), bench.lane(5.0));
            let curve = Bezier::new(0.3, 0.1, 0.2, 1.4).expect("Bezier");
            let keys = [
                Key::between(10.0, 50.0)
                    .lasting(200.0)
                    .after(100.0)
                    .eased(Easing::Bezier(curve)),
                Key::between(70.0, 90.0)
                    .lasting(300.0)
                    .eased(Easing::Steps(4, Jump::End)),
                Key::to(0.0)
                    .lasting(300.0)
                    .after(50.0)
                    .eased(Easing::Linear),
            ];
            let clip = bench.clip(
                &[
                    TrackSpec::new(&[lane], &keys),
                    TrackSpec::new(&[other], &[Key::to(1.0).lasting(900.0)]),
                ],
                Playback {
                    duration: 1000.0,
                    ..playback
                },
            );
            (clip, lane, other)
        }

        fn export(bench: &Bench, clip: Handle, steps: usize) -> Result<Export, Invalid> {
            Export::of(bench.clips.get(clip).expect("Clip"), steps)
        }

        fn replay(bench: &mut Bench, clip: Handle, lanes: &[Handle], at: usize) -> Vec<f64> {
            let time = 1000.0 * at as f64 / Self::STEPS as f64;
            bench.send(ClipCommand::Seek(clip, time));
            lanes.iter().map(|lane| bench.value(*lane)).collect()
        }

        fn column(export: &Export, lane: Handle) -> usize {
            (0..export.strands())
                .find(|strand| export.target(*strand).map(|(found, _)| found) == Some(lane))
                .expect("Spur")
        }
    }

    #[test]
    fn export_matches_a_real_playback_bit_for_bit() {
        let shaped = Bezier::new(0.5, 0.0, 0.1, 1.0).expect("Bezier");
        for easing in [None, Some(Easing::Bezier(shaped))] {
            let mut bench = Bench::new();
            let (clip, lane, other) = Shots::clip(
                &mut bench,
                Playback {
                    easing,
                    ..waiting()
                },
            );
            assert_eq!(bench.head(clip).iteration(), 1000.0);
            let export = Shots::export(&bench, clip, Shots::STEPS).expect("Ausfuhr");
            assert_eq!((export.strands(), export.intervals()), (2, Shots::STEPS));
            let lanes = [lane, other];
            let columns = lanes.map(|lane| Shots::column(&export, lane));
            let mut distinct = std::collections::HashSet::new();
            for at in 0..=Shots::STEPS {
                let played = Shots::replay(&mut bench, clip, &lanes, at);
                for (value, column) in played.iter().zip(columns) {
                    let sampled = export.values(column).expect("Werte")[at];
                    assert_eq!(value.to_bits(), sampled.to_bits(), "{at} {column}");
                    distinct.insert(sampled.to_bits());
                }
            }
            assert!(distinct.len() > 10, "die Kurve bewegt sich");
        }
    }

    #[test]
    fn export_writes_the_same_values_in_every_format() {
        let mut bench = Bench::new();
        let (clip, lane, other) = Shots::clip(&mut bench, waiting());
        let export = Shots::export(&bench, clip, Shots::STEPS).expect("Ausfuhr");
        let table = export.write(ExportFormat::Table).expect("Tabelle");
        let rows: Vec<&str> = table.lines().collect();
        assert_eq!(rows.len(), Shots::STEPS + 2);
        let header: Vec<&str> = rows[0].split('\t').collect();
        assert_eq!(header[0], "offset");
        let json = Json::parse(&export.write(ExportFormat::Waapi).expect("JSON")).expect("Json");
        let tracks = json.get("tracks").and_then(Json::list).expect("Spuren");
        assert_eq!(tracks.len(), 2);
        for lane in [lane, other] {
            let strand = Shots::column(&export, lane);
            let values = export.values(strand).expect("Werte");
            let name = format!("{}.0", lane.raw());
            let column = header
                .iter()
                .position(|text| *text == name)
                .expect("Spalte");
            let property = format!("--ruanim-{}-0", lane.raw());
            let track = tracks
                .iter()
                .find(|track| track.get("property").and_then(Json::text) == Some(&property))
                .expect("Spur");
            let frames = track.get("keyframes").and_then(Json::list).expect("Frames");
            assert_eq!(frames.len(), Shots::STEPS + 1);
            for (at, value) in values.iter().enumerate() {
                let cell: f64 = rows[at + 1]
                    .split('\t')
                    .nth(column)
                    .expect("Zelle")
                    .parse()
                    .expect("Zahl");
                assert_eq!(cell.to_bits(), value.to_bits());
                let frame = frames[at]
                    .get(&property)
                    .and_then(Json::number)
                    .expect("Wert");
                assert_eq!(frame.to_bits(), value.to_bits());
                let offset = frames[at]
                    .get("offset")
                    .and_then(Json::number)
                    .expect("Lage");
                assert_eq!(offset, at as f64 / Shots::STEPS as f64);
            }
        }
        let css = export.write(ExportFormat::Css).expect("CSS");
        assert_eq!(css.matches("@keyframes ").count(), 2);
        assert_eq!(css.matches("@property ").count(), 2);
        assert_eq!(css.matches("linear(").count(), 2);
        let line = css
            .lines()
            .find(|line| line.starts_with('.') && line.contains("linear("))
            .expect("Regel");
        let stops = line
            .split("linear(")
            .nth(1)
            .expect("Stufen")
            .trim_end_matches("); }");
        assert_eq!(stops.split(", ").count(), Shots::STEPS + 1);
        assert!(line.contains("animation-duration: 1000ms;"));
        assert!(line.contains("animation-iteration-count: 1;"));
        assert!(line.contains("animation-direction: normal;"));
        assert!(stops.starts_with("0, "));
        assert!(stops.ends_with(", 1"));
    }

    #[test]
    fn export_writes_stops_and_timing_for_repeats_and_directions() {
        let mut bench = Bench::new();
        let alternating = Playback {
            repeat: Repeat::Times(2),
            alternate: true,
            ..waiting()
        };
        let (clip, ..) = Shots::clip(&mut bench, alternating);
        let export = Shots::export(&bench, clip, 4).expect("Ausfuhr");
        let css = export.write(ExportFormat::Css).expect("CSS");
        assert!(!css.contains("linear("));
        assert!(css.contains("  50% { --ruanim-"));
        assert!(css.contains("animation-iteration-count: 3;"));
        assert!(css.contains("animation-direction: alternate;"));
        assert!(css.contains("animation-timing-function: linear;"));
        let endless = Playback {
            repeat: Repeat::Endless,
            reversed: true,
            speed: 2.0,
            ..waiting()
        };
        let (clip, ..) = Shots::clip(&mut bench, endless);
        let export = Shots::export(&bench, clip, 4).expect("Ausfuhr");
        let css = export.write(ExportFormat::Css).expect("CSS");
        assert!(css.contains("animation-iteration-count: infinite;"));
        assert!(css.contains("animation-direction: reverse;"));
        assert!(css.contains("animation-duration: 500ms;"));
        let json = Json::parse(&export.write(ExportFormat::Waapi).expect("JSON")).expect("Json");
        let options = json
            .get("tracks")
            .and_then(Json::list)
            .and_then(|tracks| tracks[0].get("options"))
            .expect("Optionen");
        assert_eq!(
            options.get("iterations").and_then(Json::text),
            Some("Infinity")
        );
        assert_eq!(options.get("duration").and_then(Json::number), Some(500.0));
        assert_eq!(
            options.get("direction").and_then(Json::text),
            Some("reverse")
        );
    }

    #[test]
    fn export_refuses_bad_input_without_panicking() {
        let mut bench = Bench::new();
        let (clip, lane, _) = Shots::clip(&mut bench, waiting());
        for steps in [0, Export::LIMIT + 1, usize::MAX] {
            assert_eq!(
                Shots::export(&bench, clip, steps).err(),
                Some(Invalid("export samples")),
                "{steps}"
            );
        }
        assert!(Shots::export(&bench, clip, Export::LIMIT).is_ok());
        assert!(Shots::export(&bench, clip, 1).is_ok());
        let open = open(&mut bench, Playback::default());
        assert_eq!(
            Shots::export(&bench, open, 4).err(),
            Some(Invalid("export of an open clip"))
        );
        let gapped = Playback {
            repeat: Repeat::Times(1),
            gap: 100.0,
            ..waiting()
        };
        let (gapped, ..) = Shots::clip(&mut bench, gapped);
        assert_eq!(
            Shots::export(&bench, gapped, 4).err(),
            Some(Invalid("export gap between repeats"))
        );
        assert_eq!(ExportFormat::parse("gif"), Err(Invalid("export format")));
        assert_eq!(ExportFormat::parse("css"), Ok(ExportFormat::Css));
        assert_eq!(ExportFormat::parse("waapi"), Ok(ExportFormat::Waapi));
        assert_eq!(ExportFormat::parse("table"), Ok(ExportFormat::Table));
        let export = Shots::export(&bench, clip, 4).expect("Ausfuhr");
        assert_eq!(export.target(9), None);
        assert!(export.values(9).is_none());
        let found = export.target(Shots::column(&export, lane));
        assert_eq!(found.map(|(found, _)| found), Some(lane));
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri, hing dort über Stunden")]
    fn export_output_stays_bounded() {
        let mut bench = Bench::new();
        let lanes: Vec<Handle> = (0..120).map(|_| bench.lane(0.0)).collect();
        let keys = [Key::to(1.0).lasting(100.0)];
        let tracks: Vec<TrackSpec<'_>> = lanes
            .iter()
            .map(|lane| TrackSpec::new(std::slice::from_ref(lane), &keys))
            .collect();
        let clip = bench.clip(&tracks, waiting());
        let export = Shots::export(&bench, clip, Export::LIMIT).expect("Ausfuhr");
        for format in [ExportFormat::Css, ExportFormat::Waapi, ExportFormat::Table] {
            assert_eq!(
                export.write(format),
                Err(Invalid("export too large")),
                "{format:?}"
            );
        }
        let small = Shots::export(&bench, clip, 8).expect("Ausfuhr");
        for format in [ExportFormat::Css, ExportFormat::Waapi, ExportFormat::Table] {
            assert!(small.write(format).expect("Text").len() < Export::BYTES);
        }
    }
}
