//! Foundation: maths, time, slots, handles, easing, springs, decay, colors, matrices, lanes and replies.
//! It knows no other area and is the only home of the motion formulas.

use std::fmt;

/// Scalar maths helpers shared by every area; all take and return `f64`.
pub struct Maths;

impl Maths {
    /// Limits `input` to `min..=max`; `min` wins if the bounds are reversed.
    pub fn clamp(min: f64, input: f64, max: f64) -> f64 {
        input.min(max).max(min)
    }

    /// Linear interpolation from `x` to `y` by `t`; `t` is not clamped.
    pub fn lerp(x: f64, y: f64, t: f64) -> f64 {
        (1.0 - t) * x + t * y
    }

    /// Frame-rate independent approach of `x` toward `y`; `lambda` is the rate per second, `delta_time` is in seconds.
    pub fn damp(x: f64, y: f64, lambda: f64, delta_time: f64) -> f64 {
        Self::lerp(x, y, 1.0 - (-lambda * delta_time).exp())
    }

    /// Floored modulo; the result has the sign of `d`, so it is never negative for positive `d`.
    pub fn modulo(n: f64, d: f64) -> f64 {
        ((n % d) + d) % d
    }

    /// `1.0` for positive, `-1.0` for negative, otherwise `x` itself (zero or NaN).
    pub fn sign(x: f64) -> f64 {
        if x > 0.0 {
            1.0
        } else if x < 0.0 {
            -1.0
        } else {
            x
        }
    }

    /// JavaScript truthiness for numbers: false only for zero and NaN.
    pub fn truthy(x: f64) -> bool {
        x != 0.0 && !x.is_nan()
    }

    /// Rounds half up (toward positive infinity) like JavaScript `Math.round`.
    pub fn round(x: f64) -> f64 {
        let floor = x.floor();
        if x - floor >= 0.5 { floor + 1.0 } else { floor }
    }

    /// Clamps to `0.0..=1.0`; NaN becomes `0.0`.
    pub fn unit(x: f64) -> f64 {
        if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
    }

    /// `part / whole` clamped to `0.0..=1.0`.
    pub fn ratio(part: f64, whole: f64) -> f64 {
        Self::unit(part / whole)
    }

    const TENFOLD_MOST: u32 = 300;

    pub(crate) fn tenfold(decimals: i32) -> f64 {
        let steps = decimals.unsigned_abs().min(Self::TENFOLD_MOST);
        let power = (0..steps).fold(1.0f64, |value, _| value * 10.0);
        if decimals < 0 { power.recip() } else { power }
    }

    /// Rounds to `decimals` places (negative counts round to tens, hundreds, ...); returns `x` unchanged if scaling overflows.
    pub fn fixed(x: f64, decimals: i32) -> f64 {
        let scale = Self::tenfold(decimals);
        let scaled = x * scale;
        if scaled.is_finite() {
            Self::round(scaled) / scale
        } else {
            x
        }
    }

    /// Wraps `x` into the range `min..max`.
    pub fn wrap(x: f64, min: f64, max: f64) -> f64 {
        Self::modulo(x - min, max - min) + min
    }

    /// Maps `x` from the input range onto the output range linearly, without clamping.
    pub fn map_range(x: f64, in_low: f64, in_high: f64, out_low: f64, out_high: f64) -> f64 {
        out_low + ((x - in_low) / (in_high - in_low)) * (out_high - out_low)
    }

    /// Applies the optional modifier to `x`; returns `x` if there is none or its result is not finite.
    pub fn shaped(x: f64, modifier: Option<fn(f64) -> f64>) -> f64 {
        modifier.map_or(x, |modifier| {
            let shaped = modifier(x);
            if shaped.is_finite() { shaped } else { x }
        })
    }

    /// Rounds `x` to the nearest multiple of `step`; returns `x` if `step` is zero or NaN.
    pub fn snap(x: f64, step: f64) -> f64 {
        if Self::truthy(step) {
            Self::round(x / step) * step
        } else {
            x
        }
    }

    /// Length of the vector `(dx, dy)`.
    pub fn length(dx: f64, dy: f64) -> f64 {
        dx.hypot(dy)
    }

    /// Angle of the vector `(dx, dy)` in radians, from `atan2`.
    pub fn angle(dy: f64, dx: f64) -> f64 {
        dy.atan2(dx)
    }

    /// Square root.
    pub fn root(x: f64) -> f64 {
        x.sqrt()
    }

    /// Tangent of `x` in radians.
    pub fn tangent(x: f64) -> f64 {
        x.tan()
    }

    /// `x` raised to `exponent`.
    pub fn power(x: f64, exponent: f64) -> f64 {
        x.powf(exponent)
    }
}

/// Number and string formatting that follows JavaScript output.
pub struct Text;

impl Text {
    /// Most decimal places [`Text::round_pad`] accepts.
    pub const DECIMALS_MOST: usize = 100;
    /// Longest padded length in characters [`Text::pad_start`] and [`Text::pad_end`] accept.
    pub const PAD_MOST: usize = 1_048_576;
    const EXACT: usize = 1100;
    const PLAIN_BELOW: f64 = 1e21;

    /// Fixed-point text with `decimals` places, rounding exact halves up like `toFixed`. `None` above [`Text::DECIMALS_MOST`]; non-finite or very large numbers fall back to [`Text::number`].
    pub fn round_pad(x: f64, decimals: usize) -> Option<String> {
        if decimals > Self::DECIMALS_MOST {
            return None;
        }
        if !x.is_finite() || x.abs() >= Self::PLAIN_BELOW {
            return Some(Self::number(x));
        }
        let negative = x < 0.0;
        let magnitude = x.abs();
        let mut text = format!("{magnitude:.decimals$}");
        let exact = format!("{magnitude:.*}", Self::EXACT);
        let point = exact.find('.').unwrap_or(exact.len());
        let tail = exact.get(point + 1 + decimals..).unwrap_or("");
        if tail.starts_with('5') && tail[1..].bytes().all(|digit| digit == b'0') {
            let shift = Maths::tenfold(-(decimals as i32));
            let lower: f64 = text.parse().unwrap_or(magnitude);
            if lower < magnitude {
                text = format!("{:.decimals$}", lower + shift);
            }
        }
        Some(if negative { format!("-{text}") } else { text })
    }

    /// Shortest text of a number as JavaScript prints it: `NaN`, `Infinity`, `-Infinity`, `0` for zero, exponent form below `1e-6` or from `1e21`.
    pub fn number(x: f64) -> String {
        if x.is_nan() {
            return "NaN".into();
        }
        if x.is_infinite() {
            return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
        }
        let magnitude = x.abs();
        if magnitude != 0.0 && !(1e-6..Self::PLAIN_BELOW).contains(&magnitude) {
            let scientific = format!("{x:e}");
            return match scientific.split_once('e') {
                Some((digits, power)) if !power.starts_with('-') => format!("{digits}e+{power}"),
                _ => scientific,
            };
        }
        if x == 0.0 { "0".into() } else { format!("{x}") }
    }

    /// Pads the start of `text` with repeated `filler` up to `length` characters. `None` above [`Text::PAD_MOST`].
    pub fn pad_start(text: &str, length: usize, filler: &str) -> Option<String> {
        let fill = Self::fill(text, length, filler)?;
        Some(fill + text)
    }

    /// Pads the end of `text` with repeated `filler` up to `length` characters. `None` above [`Text::PAD_MOST`].
    pub fn pad_end(text: &str, length: usize, filler: &str) -> Option<String> {
        let fill = Self::fill(text, length, filler)?;
        Some(text.to_owned() + &fill)
    }

    fn fill(text: &str, length: usize, filler: &str) -> Option<String> {
        if length > Self::PAD_MOST {
            return None;
        }
        let missing = length.saturating_sub(text.chars().count());
        Some(filler.chars().cycle().take(missing).collect())
    }
}

/// A time span or instant as whole nanoseconds, kept within [`Ticks::LIMIT_NS`] so it converts to `f64` milliseconds exactly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticks(i64);

impl Ticks {
    /// Zero nanoseconds.
    pub const ZERO: Ticks = Ticks(0);
    /// Largest absolute nanosecond count of a span (2^53).
    pub const LIMIT_NS: i64 = 1 << 53;
    /// Largest absolute nanosecond count of the world clock (2^62).
    pub const CLOCK_NS: i64 = 1 << 62;
    const PER_MS: f64 = 1e6;

    /// Converts milliseconds to ticks, rounding to nanoseconds. `None` if not finite or beyond [`Ticks::LIMIT_NS`].
    pub fn from_ms(ms: f64) -> Option<Ticks> {
        let nanos = (ms * Self::PER_MS).round();
        (nanos.is_finite() && nanos.abs() <= Self::LIMIT_NS as f64).then_some(Ticks(nanos as i64))
    }

    /// Converts clock milliseconds to ticks. `None` if not finite or beyond [`Ticks::CLOCK_NS`].
    pub fn from_clock_ms(ms: f64) -> Option<Ticks> {
        let nanos = (ms * Self::PER_MS).round();
        (nanos.is_finite() && nanos.abs() <= Self::CLOCK_NS as f64).then_some(Ticks(nanos as i64))
    }

    /// Ticks from nanoseconds, clamped to plus or minus [`Ticks::LIMIT_NS`].
    pub const fn from_nanos(nanos: i64) -> Ticks {
        Ticks(if nanos > Self::LIMIT_NS {
            Self::LIMIT_NS
        } else if nanos < -Self::LIMIT_NS {
            -Self::LIMIT_NS
        } else {
            nanos
        })
    }

    /// The value in nanoseconds.
    pub const fn nanos(self) -> i64 {
        self.0
    }

    /// The value in milliseconds.
    pub fn ms(self) -> f64 {
        self.0 as f64 / Self::PER_MS
    }

    /// Sum, saturating and clamped to plus or minus [`Ticks::LIMIT_NS`].
    pub const fn plus(self, other: Ticks) -> Ticks {
        Ticks::from_nanos(self.0.saturating_add(other.0))
    }

    /// Difference, saturating and clamped to plus or minus [`Ticks::LIMIT_NS`].
    pub const fn minus(self, other: Ticks) -> Ticks {
        Ticks::from_nanos(self.0.saturating_sub(other.0))
    }
}

/// Learns the display frame period from frame timestamps and returns smoothed times that hide jitter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pace {
    raw: Option<f64>,
    steady: f64,
    period: f64,
    samples: u32,
    misses: u8,
}

impl Pace {
    /// Shortest frame gap in milliseconds accepted as the period.
    pub const LEAST_MS: f64 = 2.0;
    /// Longest frame gap in milliseconds accepted as the period.
    pub const MOST_MS: f64 = 50.0;
    /// Gaps longer than this many periods are treated as a pause and resume from the raw time.
    pub const SKIPS: f64 = 4.0;
    /// Largest accepted deviation of a gap from whole periods, as a fraction of the period.
    pub const SLACK: f64 = 0.3;
    /// Smallest weight of a new gap in the running period estimate.
    pub const LEARN: f64 = 0.02;
    /// Fraction of the difference between raw and predicted time pulled into the smoothed time per frame.
    pub const PULL: f64 = 0.05;
    /// Largest correction per frame as a fraction of the period.
    pub const REACH: f64 = 0.5;
    /// Consecutive off-beat gaps after which the period is learned again.
    pub const MISSES: u8 = 3;

    /// A pace that has learned nothing yet.
    pub fn new() -> Pace {
        Pace::default()
    }

    /// The learned frame period in milliseconds; `0.0` until learned.
    pub fn period(&self) -> f64 {
        self.period
    }

    /// Takes a raw frame time in milliseconds and returns the smoothed time. A repeated time returns the previous answer.
    pub fn steady(&mut self, time: f64) -> f64 {
        let gap = self.raw.map_or(0.0, |raw| time - raw);
        let repeated = self.raw == Some(time);
        self.raw = Some(time);
        if repeated {
            return self.steady;
        }
        if gap.is_nan() || gap <= 0.0 {
            self.steady = time;
            return time;
        }
        if self.period <= 0.0 {
            self.learn(gap);
            return self.resume(time, gap);
        }
        let beats = (gap / self.period).round();
        if beats > Self::SKIPS {
            return self.resume(time, gap);
        }
        if beats < 1.0 || (gap - beats * self.period).abs() > Self::SLACK * self.period {
            self.misses = self.misses.saturating_add(1);
            if self.misses >= Self::MISSES {
                self.learn(gap);
            }
            return self.resume(time, gap);
        }
        self.misses = 0;
        self.samples = self.samples.saturating_add(1);
        let weight = (1.0 / f64::from(self.samples)).max(Self::LEARN);
        self.period += weight * (gap / beats - self.period);
        let predicted = self.steady + beats * self.period;
        let reach = Self::REACH * self.period;
        self.steady = predicted + (Self::PULL * (time - predicted)).clamp(-reach, reach);
        self.steady
    }

    fn learn(&mut self, gap: f64) {
        if (Self::LEAST_MS..=Self::MOST_MS).contains(&gap) {
            self.period = gap;
            self.samples = 1;
            self.misses = 0;
        }
    }

    fn resume(&mut self, time: f64, gap: f64) -> f64 {
        self.steady = if time > self.steady {
            time
        } else {
            self.steady + gap
        };
        self.steady
    }
}

/// Measures the time between consecutive frame timestamps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gap {
    last: Option<f64>,
}

impl Gap {
    /// One frame at 60 frames per second in milliseconds.
    pub const FRAME_MS: f64 = 1000.0 / 60.0;
    /// Longest elapsed time in milliseconds a frame may report.
    pub const LONGEST_MS: f64 = 34.0;

    /// A gap with no previous frame.
    pub const fn new() -> Gap {
        Gap { last: None }
    }

    pub(crate) fn elapsed(&mut self, time: f64) -> f64 {
        let elapsed = self.last.map_or(0.0, |last| time - last);
        self.last = Some(time);
        elapsed.clamp(0.0, Self::LONGEST_MS)
    }

    pub(crate) fn last(&self) -> Option<f64> {
        self.last
    }

    pub(crate) fn mark(&mut self, time: Option<f64>) {
        self.last = time;
    }
}

/// Limits updates to a frame rate and tells whether a frame is due.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throttle {
    frame: f64,
    slot: Option<f64>,
}

impl Throttle {
    /// A throttle that lets one frame through per `frame` milliseconds; zero, negative or non-finite means unlimited.
    pub fn every(frame: f64) -> Throttle {
        Throttle {
            frame: if frame.is_finite() && frame > 0.0 {
                frame
            } else {
                0.0
            },
            slot: None,
        }
    }

    /// A throttle for `per_second` updates per `unit` milliseconds; `None` means unlimited.
    pub fn rate(per_second: Option<f64>, unit: f64) -> Throttle {
        Throttle::every(per_second.map_or(0.0, |rate| unit / rate))
    }

    /// The rate per `unit` milliseconds, or `None` if unlimited.
    pub fn per_second(&self, unit: f64) -> Option<f64> {
        (self.frame > 0.0).then(|| unit / self.frame)
    }

    /// The frame length in milliseconds; `0.0` if unlimited.
    pub fn frame(&self) -> f64 {
        self.frame
    }

    /// Whether an update is due at `time` milliseconds; `period` is the display frame period used as tolerance. Always true if unlimited.
    pub fn due(&mut self, time: f64, period: f64) -> bool {
        if self.frame <= 0.0 {
            return true;
        }
        let Some(last) = self.slot.filter(|last| time >= *last) else {
            self.slot = Some(time);
            return true;
        };
        let frame = self.frame;
        let elapsed = time - last;
        let period = if period > 0.0 { period } else { frame };
        let tolerance = period.min(frame) * 0.5;
        if elapsed + tolerance < frame {
            return false;
        }
        let lead = (frame - elapsed).clamp(0.0, frame * 0.01);
        let near = elapsed < frame + tolerance * 1.5;
        self.slot = Some(if near { last + frame - lead } else { time });
        true
    }
}

/// Changes to the pause, speed, visibility and frame rate of time-driven motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TempoCommand {
    /// Stops the clock.
    Pause,
    /// Lets the clock run again.
    Resume,
    /// Marks the page as hidden (`true`) or visible; a hidden page stops the clock.
    Hidden(bool),
    /// Sets the speed factor, `0.0` to [`TempoCommand::FASTEST`].
    Speed(f64),
    /// Caps the frame rate in frames per second; `None` removes the cap.
    Fps(Option<f64>),
}

impl TempoCommand {
    /// Largest speed factor.
    pub const FASTEST: f64 = 1000.0;

    /// The stable command name `world.verb`.
    pub fn name(&self) -> &'static str {
        match self {
            TempoCommand::Pause => "world.pause",
            TempoCommand::Resume => "world.resume",
            TempoCommand::Hidden(_) => "world.hidden",
            TempoCommand::Speed(_) => "world.speed",
            TempoCommand::Fps(_) => "world.fps",
        }
    }

    pub(crate) fn finite(&self) -> bool {
        match self {
            TempoCommand::Speed(speed) => (0.0..=Self::FASTEST).contains(speed),
            TempoCommand::Fps(fps) => fps.is_none_or(|fps| fps.is_finite() && fps > 0.0),
            TempoCommand::Pause | TempoCommand::Resume | TempoCommand::Hidden(_) => true,
        }
    }
}

/// The world clock: speed factor, pause, hidden page and frame cap applied to host time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    speed: f64,
    paused: bool,
    hidden: bool,
    throttle: Throttle,
    host: Option<f64>,
    base: f64,
    anchor: f64,
    clock: f64,
    waiting: bool,
}

impl Default for Tempo {
    fn default() -> Self {
        Tempo {
            speed: 1.0,
            paused: false,
            hidden: false,
            throttle: Throttle::default(),
            host: None,
            base: 0.0,
            anchor: 0.0,
            clock: 0.0,
            waiting: false,
        }
    }
}

impl Tempo {
    const UNIT: f64 = 1000.0;

    /// A tempo at normal speed, running, uncapped.
    pub fn new() -> Tempo {
        Tempo::default()
    }

    /// The speed factor.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Whether the clock is paused.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Whether the page is hidden.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// The frame cap in frames per second, `None` if uncapped.
    pub fn fps(&self) -> Option<f64> {
        self.throttle.per_second(Self::UNIT)
    }

    /// The clock in milliseconds, as of the last update.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// Whether the clock advances: not paused, not hidden and speed above zero.
    pub fn flowing(&self) -> bool {
        !self.paused && !self.hidden && self.speed > 0.0
    }

    fn live(&self) -> f64 {
        match self.host {
            Some(host) if self.flowing() => self.base + (host - self.anchor) * self.speed,
            Some(_) | None => self.base,
        }
    }

    fn rebase(&mut self) {
        self.base = self.live();
        self.anchor = self.host.unwrap_or(0.0);
    }

    pub(crate) fn dispatch(&mut self, command: TempoCommand) -> Reply {
        let flowing = self.flowing();
        self.rebase();
        match command {
            TempoCommand::Pause => self.paused = true,
            TempoCommand::Resume => self.paused = false,
            TempoCommand::Hidden(hidden) => self.hidden = hidden,
            TempoCommand::Speed(speed) => self.speed = speed,
            TempoCommand::Fps(fps) => {
                self.throttle = Throttle::rate(fps, Self::UNIT);
            }
        }
        self.waiting |= !flowing && self.flowing();
        Reply::NONE
    }

    pub(crate) fn advance(&mut self, time: f64) -> Option<Ticks> {
        let period = match self.host {
            Some(host) if time >= host => time - host,
            Some(_) => {
                self.base = self.live();
                self.anchor = time;
                0.0
            }
            None => {
                self.anchor = time;
                0.0
            }
        };
        if std::mem::take(&mut self.waiting) {
            self.anchor = time;
        }
        self.host = Some(time);
        if self.throttle.due(time, period) {
            self.clock = self.live().max(self.clock);
        }
        Ticks::from_clock_ms(self.clock)
    }
}

/// A generational reference to an item; the low 32 bits are the slot index, the high 32 bits the generation. Stale handles do not resolve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle(u64);

impl Handle {
    /// A handle from its raw 64-bit value.
    pub const fn from_raw(raw: u64) -> Handle {
        Handle(raw)
    }

    /// The raw 64-bit value.
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// The slot index in the low 32 bits.
    pub const fn index(self) -> u32 {
        self.0 as u32
    }

    const fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }

    const fn new(index: u32, generation: u32) -> Handle {
        Handle(((generation as u64) << 32) | index as u64)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Slots<T> {
    items: Vec<Option<T>>,
    generations: Vec<u32>,
    free: Vec<u32>,
    limit: usize,
    count: usize,
}

impl<T> Slots<T> {
    pub(crate) const fn new(limit: usize) -> Self {
        Self {
            items: Vec::new(),
            generations: Vec::new(),
            free: Vec::new(),
            limit,
            count: 0,
        }
    }

    pub(crate) fn insert(&mut self, item: T) -> Option<Handle> {
        if self.count >= self.limit {
            return None;
        }
        let index = loop {
            match self.free.pop() {
                Some(index) if self.items.get(index as usize).is_some_and(Option::is_none) => {
                    break index as usize;
                }
                Some(_) => {}
                None => {
                    let index = self.items.len();
                    self.items.push(None);
                    if self.generations.len() <= index {
                        self.generations.push(0);
                    }
                    if self.generations[index] < u32::MAX {
                        break index;
                    }
                }
            }
        };
        let generation = self.generations[index].saturating_add(1);
        self.generations[index] = generation;
        self.items[index] = Some(item);
        self.count += 1;
        Some(Handle::new(index as u32, generation))
    }

    pub(crate) fn slot(&self, handle: Handle) -> Option<usize> {
        let index = handle.index() as usize;
        (self.generations.get(index) == Some(&handle.generation())
            && self.items.get(index).is_some_and(Option::is_some))
        .then_some(index)
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&T> {
        self.slot(handle)
            .and_then(|index| self.items[index].as_ref())
    }

    pub(crate) fn peek(&self, index: usize) -> Option<&T> {
        self.items.get(index).and_then(Option::as_ref)
    }

    pub(crate) fn at_mut(&mut self, index: usize) -> Option<&mut T> {
        self.items.get_mut(index).and_then(Option::as_mut)
    }

    pub(crate) fn remove(&mut self, handle: Handle) -> Option<T> {
        let index = self.slot(handle)?;
        if self.generations[index] < u32::MAX {
            self.free.push(index as u32);
        }
        self.count -= 1;
        let item = self.items[index].take();
        while self.items.last().is_some_and(Option::is_none) {
            self.items.pop();
        }
        item
    }

    pub(crate) fn len(&self) -> usize {
        self.count
    }

    pub(crate) fn span(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn handle(&self, index: usize) -> Option<Handle> {
        self.items
            .get(index)?
            .as_ref()
            .map(|_| Handle::new(index as u32, self.generations[index]))
    }
}

/// A small seeded random generator; the same seed gives the same sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Random {
    next: u32,
}

impl Random {
    const STEP: u32 = 1_831_565_813;
    const SPAN: f64 = 4_294_967_296.0;

    /// A generator started from `seed`; a non-finite seed counts as zero.
    pub fn seeded(seed: f64) -> Random {
        let start = seed + f64::from(Self::STEP);
        let next = if start.is_finite() {
            start.trunc().rem_euclid(Self::SPAN) as u32
        } else {
            0
        };
        Random { next }
    }

    /// The next value in `0.0..1.0`.
    pub fn unit(&mut self) -> f64 {
        let mut t = self.next;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        self.next = t.wrapping_add(Self::STEP);
        f64::from(t ^ (t >> 14)) / Self::SPAN
    }

    /// A value from `min` to `max` stepped by `10^-decimals`, both ends reachable.
    pub fn draw(&mut self, min: f64, max: f64, decimals: i32) -> f64 {
        let scale = Maths::tenfold(decimals);
        let drawn = ((self.unit() * (max - min + 1.0 / scale) + min) * scale).floor() / scale;
        if drawn.is_finite() { drawn } else { min }
    }

    /// A random index below `count`; `None` if `count` is zero.
    pub fn pick(&mut self, count: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        Some((self.draw(0.0, last as f64, 0) as usize).min(last))
    }

    /// Shuffles `items` in place.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let mut remaining = items.len();
        while remaining > 0 {
            remaining -= 1;
            let other = (self.draw(0.0, remaining as f64, 0) as usize).min(remaining);
            items.swap(remaining, other);
        }
    }
}

/// How an easing curve is mirrored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The curve as is.
    In,
    /// The curve mirrored, starting fast and ending slow.
    Out,
    /// In for the first half, out for the second.
    InOut,
    /// Out for the first half, in for the second.
    OutIn,
}

/// Where a stepped easing jumps, as in CSS `steps()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    /// The jump happens at the start of each step.
    Start,
    /// The jump happens at the end of each step.
    End,
    /// Jumps at both the start and the end.
    Both,
    /// No jump at the start or the end.
    None,
}

impl Jump {
    fn jumps(self, steps: u32) -> u32 {
        match self {
            Jump::Start | Jump::End => steps,
            Jump::Both => steps.saturating_add(1),
            Jump::None => steps.saturating_sub(1),
        }
    }

    fn apply(self, steps: u32, t: f64) -> f64 {
        let jumps = f64::from(self.jumps(steps));
        if jumps < 1.0 {
            return t;
        }
        let lift = match self {
            Jump::Start | Jump::Both => 1.0,
            Jump::End | Jump::None => 0.0,
        };
        ((t * f64::from(steps)).floor() + lift).min(jumps) / jumps
    }
}

/// A CSS-style cubic Bezier easing with control points `(x1, y1)` and `(x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezier {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Bezier {
    const NEWTON: usize = 8;
    const BISECTION: usize = 60;
    const TOLERANCE: f64 = 1e-9;

    /// A curve from the control points; `x` values are clamped to `0..=1`. `None` if any value is not finite.
    pub fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Option<Bezier> {
        [x1, y1, x2, y2]
            .iter()
            .all(|value| value.is_finite())
            .then(|| Bezier {
                x1: x1.clamp(0.0, 1.0),
                y1,
                x2: x2.clamp(0.0, 1.0),
                y2,
            })
    }

    /// The CSS `ease` curve.
    pub const EASE: Bezier = Bezier::fixed(0.25, 0.1, 0.25, 1.0);
    /// The CSS `ease-in` curve.
    pub const EASE_IN: Bezier = Bezier::fixed(0.42, 0.0, 1.0, 1.0);
    /// The CSS `ease-out` curve.
    pub const EASE_OUT: Bezier = Bezier::fixed(0.0, 0.0, 0.58, 1.0);
    /// The CSS `ease-in-out` curve.
    pub const EASE_IN_OUT: Bezier = Bezier::fixed(0.42, 0.0, 0.58, 1.0);

    const fn fixed(x1: f64, y1: f64, x2: f64, y2: f64) -> Bezier {
        Bezier { x1, y1, x2, y2 }
    }

    /// The control points as `[x1, y1, x2, y2]`.
    pub fn points(self) -> [f64; 4] {
        [self.x1, self.y1, self.x2, self.y2]
    }

    fn axis(t: f64, p1: f64, p2: f64) -> f64 {
        (((1.0 - 3.0 * p2 + 3.0 * p1) * t + (3.0 * p2 - 6.0 * p1)) * t + 3.0 * p1) * t
    }

    fn slope(t: f64, p1: f64, p2: f64) -> f64 {
        (3.0 * (1.0 - 3.0 * p2 + 3.0 * p1) * t + 2.0 * (3.0 * p2 - 6.0 * p1)) * t + 3.0 * p1
    }

    fn parameter(self, x: f64) -> f64 {
        let mut t = x;
        for _ in 0..Self::NEWTON {
            let error = Self::axis(t, self.x1, self.x2) - x;
            if error.abs() <= Self::TOLERANCE {
                return t;
            }
            let slope = Self::slope(t, self.x1, self.x2);
            if slope.abs() < 1e-12 {
                break;
            }
            t -= error / slope;
            if !(0.0..=1.0).contains(&t) {
                break;
            }
        }
        let (mut low, mut high) = (0.0, 1.0);
        t = x;
        for _ in 0..Self::BISECTION {
            let error = Self::axis(t, self.x1, self.x2) - x;
            if error.abs() <= Self::TOLERANCE {
                break;
            }
            if error > 0.0 {
                high = t;
            } else {
                low = t;
            }
            t = (low + high) / 2.0;
        }
        t
    }

    fn apply(self, x: f64) -> f64 {
        if (self.x1 == self.y1 && self.x2 == self.y2) || x <= 0.0 || x >= 1.0 {
            return x;
        }
        Self::axis(self.parameter(x), self.y1, self.y2)
    }
}

/// A store of piecewise linear curves, each a list of `[x, y]` points, referred to by [`Handle`].
#[derive(Debug)]
pub struct Stops {
    lists: Slots<Vec<[f64; 2]>>,
}

impl Default for Stops {
    fn default() -> Self {
        Self::new()
    }
}

impl Stops {
    /// Most curves stored at once.
    pub const LIMIT: usize = 4096;
    /// Most points in one curve.
    pub const POINTS: usize = 1024;

    /// An empty store.
    pub const fn new() -> Self {
        Self {
            lists: Slots::new(Self::LIMIT),
        }
    }

    /// Stores a curve. Points need 2 to [`Stops::POINTS`] finite entries, rising `x` from `0` to `1`. `None` if invalid or the store is full.
    pub fn add(&mut self, points: &[[f64; 2]]) -> Option<Handle> {
        let sized = (2..=Self::POINTS).contains(&points.len());
        let finite = points.iter().flatten().all(|value| value.is_finite());
        let framed = points.first().map(|point| point[0]) == Some(0.0)
            && points.last().map(|point| point[0]) == Some(1.0);
        let rising = points.windows(2).all(|pair| pair[0][0] <= pair[1][0]);
        if !(sized && finite && framed && rising) {
            return None;
        }
        self.lists.insert(points.to_vec())
    }

    /// Stores a curve from `y` values spread evenly over `x` from `0` to `1`. `None` if invalid.
    pub fn even(&mut self, values: &[f64]) -> Option<Handle> {
        if !(2..=Self::POINTS).contains(&values.len()) {
            return None;
        }
        let last = (values.len() - 1) as f64;
        let points: Vec<[f64; 2]> = values
            .iter()
            .enumerate()
            .map(|(index, value)| [index as f64 / last, *value])
            .collect();
        self.add(&points)
    }

    /// Stores a curve of `length` points with random rising steps shaped by `randomness` and `seed`, ending at `1`. `None` if invalid or the store is full.
    pub fn irregular(&mut self, length: usize, randomness: f64, seed: f64) -> Option<Handle> {
        if length >= Self::POINTS || !(randomness.is_finite() && randomness >= 0.0) {
            return None;
        }
        let total = length.saturating_sub(1).max(1);
        let mut random = Random::seeded(seed);
        let mut values = Vec::with_capacity(total + 1);
        values.push(0.0);
        for index in 0..total {
            let step = random.draw(0.0, 1.0, 9).powf(randomness);
            values.push(values[index] + step);
        }
        let sum = values[total];
        if !(sum.is_finite() && sum > 0.0) {
            return None;
        }
        for value in &mut values {
            *value /= sum;
        }
        self.even(&values)
    }

    /// Removes a curve; true if it existed.
    pub fn remove(&mut self, handle: Handle) -> bool {
        self.lists.remove(handle).is_some()
    }

    /// The number of stored curves.
    pub fn len(&self) -> usize {
        self.lists.len()
    }

    /// Whether the store holds no curves.
    pub fn is_empty(&self) -> bool {
        self.lists.len() == 0
    }

    /// The `y` of a curve at `t` (clamped to `0..=1`) by linear interpolation. `None` for an unknown handle.
    pub fn sample(&self, handle: Handle, t: f64) -> Option<f64> {
        let points = self.lists.get(handle)?;
        let t = Maths::unit(t);
        let index = 1 + points[1..].partition_point(|point| point[0] < t);
        let [x0, y0] = points[index - 1];
        let [x1, y1] = points[index.min(points.len() - 1)];
        let width = x1 - x0;
        Some(if width > 0.0 {
            y0 + (y1 - y0) * (t - x0) / width
        } else {
            y1
        })
    }
}

/// A damped spring with mass, stiffness, damping and initial velocity; times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    mass: f64,
    stiffness: f64,
    damping: f64,
    velocity: f64,
    span: f64,
}

impl Default for Spring {
    fn default() -> Self {
        Spring {
            mass: 1.0,
            stiffness: 100.0,
            damping: 10.0,
            velocity: 0.0,
            span: 0.0,
        }
        .measured()
    }
}

impl Spring {
    /// Fraction of the starting offset below which a spring counts as at rest.
    pub const REST: f64 = 0.0005;
    /// Longest settle time in seconds.
    pub const LIMIT: f64 = 60.0;
    const CEILING: f64 = 1e6;
    const FLOOR: f64 = 1e-7;
    const FASTEST: f64 = 1000.0;
    const BISECTION: usize = 60;

    /// A spring from raw values, clamped to a usable range. `None` if any value is not finite.
    pub fn new(mass: f64, stiffness: f64, damping: f64, velocity: f64) -> Option<Spring> {
        [mass, stiffness, damping, velocity]
            .iter()
            .all(|value| value.is_finite())
            .then(|| {
                Spring {
                    mass: Maths::clamp(1.0, mass, Self::CEILING),
                    stiffness: Maths::clamp(Self::FLOOR, stiffness, Self::CEILING),
                    damping: Maths::clamp(Self::FLOOR, damping, Self::CEILING),
                    velocity: Maths::clamp(-Self::CEILING, velocity, Self::CEILING),
                    span: 0.0,
                }
                .measured()
            })
    }

    /// A spring from `bounce` (`-1.0..=1.0`, clamped) and perceived duration in milliseconds. `None` if not finite.
    pub fn tuned(bounce: f64, duration_ms: f64) -> Option<Spring> {
        if !(bounce.is_finite() && duration_ms.is_finite()) {
            return None;
        }
        let bounce = Maths::clamp(-1.0, bounce, 1.0);
        let seconds = Maths::clamp(10.0, duration_ms, Self::CEILING) / 1000.0;
        let turn = std::f64::consts::TAU;
        let stiffness = (turn / seconds).powi(2);
        let damping = if bounce >= 0.0 {
            (1.0 - bounce) * 2.0 * turn / seconds
        } else {
            2.0 * turn / (seconds * (1.0 + bounce))
        };
        Self::new(
            1.0,
            Self::thousandths(Maths::clamp(Self::FLOOR, stiffness, Self::CEILING)),
            Self::thousandths(Maths::clamp(Self::FLOOR, damping, 300.0)),
            0.0,
        )
    }

    fn thousandths(value: f64) -> f64 {
        Maths::round(value * 1000.0) / 1000.0
    }

    /// The mass.
    pub fn mass(self) -> f64 {
        self.mass
    }

    /// The stiffness.
    pub fn stiffness(self) -> f64 {
        self.stiffness
    }

    /// The damping coefficient.
    pub fn damping(self) -> f64 {
        self.damping
    }

    /// The initial velocity.
    pub fn velocity(self) -> f64 {
        self.velocity
    }

    /// The bounce in `-1.0..=1.0` of the actual motion, from mass, stiffness and damping; for mass 1 it is the bounce the spring was tuned with.
    pub fn bounce(self) -> f64 {
        let ratio = self.damping / (2.0 * (self.stiffness * self.mass).sqrt());
        let bounce = if ratio <= 1.0 {
            1.0 - ratio
        } else {
            1.0 / ratio - 1.0
        };
        Self::thousandths(Maths::clamp(-1.0, bounce, 1.0))
    }

    /// The perceived duration in milliseconds, one undamped period of mass and stiffness.
    pub fn perceived(self) -> f64 {
        let period = std::f64::consts::TAU * (self.mass / self.stiffness).sqrt();
        Self::thousandths(Maths::clamp(10.0, period * 1000.0, Self::CEILING))
    }

    fn natural(self) -> (f64, f64) {
        let natural = Maths::clamp(
            Self::FLOOR,
            (self.stiffness / self.mass).sqrt(),
            Self::FASTEST,
        );
        let ratio = self.damping / (2.0 * (self.stiffness * self.mass).sqrt());
        (natural, ratio)
    }

    /// Offset and velocity at `time` seconds for a start `offset` and `velocity`, relative to the target.
    pub fn solve(self, offset: f64, velocity: f64, time: f64) -> (f64, f64) {
        let (natural, ratio) = self.natural();
        Self::swing(natural, ratio, offset, velocity, time)
    }

    fn swing(natural: f64, ratio: f64, offset: f64, velocity: f64, time: f64) -> (f64, f64) {
        let lead = ratio * natural;
        if ratio < 1.0 {
            let damped = natural * (1.0 - ratio * ratio).sqrt();
            let swing = (velocity + lead * offset) / damped;
            let (sin, cos) = (damped * time).sin_cos();
            let envelope = (-lead * time).exp();
            (
                envelope * (offset * cos + swing * sin),
                envelope
                    * ((swing * damped - lead * offset) * cos
                        - (offset * damped + lead * swing) * sin),
            )
        } else if ratio == 1.0 {
            let rise = velocity + natural * offset;
            let envelope = (-natural * time).exp();
            (
                envelope * (offset + rise * time),
                envelope * (rise - natural * (offset + rise * time)),
            )
        } else {
            let spread = (ratio * ratio - 1.0).sqrt();
            let slow = -natural / (ratio + spread);
            let fast = -natural * (ratio + spread);
            let first = (velocity - fast * offset) / (slow - fast);
            let second = offset - first;
            let (near, far) = ((slow * time).exp(), (fast * time).exp());
            (
                first * near + second * far,
                slow * first * near + fast * second * far,
            )
        }
    }

    fn fade(amplitude: f64, rate: f64, threshold: f64) -> f64 {
        if amplitude <= threshold {
            0.0
        } else {
            (amplitude / threshold).ln() / rate
        }
    }

    fn above(offset: f64, rise: f64, natural: f64, threshold: f64, time: f64) -> bool {
        (offset.abs() + rise * time) * (-natural * time).exp() > threshold
    }

    fn measured(mut self) -> Spring {
        self.span = self.settle(-1.0, self.velocity, Self::REST);
        self
    }

    /// Seconds the spring takes to settle from a unit offset.
    pub fn span(self) -> f64 {
        self.span
    }

    /// Seconds until the motion stays below `threshold`, at most [`Spring::LIMIT`].
    pub fn settle(self, offset: f64, velocity: f64, threshold: f64) -> f64 {
        let (natural, ratio) = self.natural();
        Self::calm(natural, ratio, offset, velocity, threshold)
    }

    fn calm(natural: f64, ratio: f64, offset: f64, velocity: f64, threshold: f64) -> f64 {
        let lead = ratio * natural;
        let time = if ratio < 1.0 {
            let damped = natural * (1.0 - ratio * ratio).sqrt();
            let swing = (velocity + lead * offset) / damped;
            Self::fade(offset.hypot(swing), lead, threshold)
        } else if ratio == 1.0 {
            let rise = (velocity + natural * offset).abs();
            if Self::above(offset, rise, natural, threshold, 0.0) {
                let mut high = 1.0 / natural;
                let mut low = 0.0;
                while Self::above(offset, rise, natural, threshold, high) && high < Self::LIMIT {
                    low = high;
                    high *= 2.0;
                }
                for _ in 0..Self::BISECTION {
                    let middle = (low + high) / 2.0;
                    if Self::above(offset, rise, natural, threshold, middle) {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                high
            } else {
                0.0
            }
        } else {
            let spread = (ratio * ratio - 1.0).sqrt();
            let slow = natural / (ratio + spread);
            let fast = -natural * (ratio + spread);
            let first = (velocity - fast * offset) / (-slow - fast);
            Self::fade(first.abs() + (offset - first).abs(), slow, threshold)
        };
        if time.is_finite() {
            time.clamp(0.0, Self::LIMIT)
        } else {
            Self::LIMIT
        }
    }

    /// The rest threshold for the given start `offset` and `velocity`.
    pub fn threshold(self, offset: f64, velocity: f64) -> f64 {
        Self::limit(self.natural().0, offset, velocity)
    }

    fn limit(natural: f64, offset: f64, velocity: f64) -> f64 {
        Self::REST * offset.abs().max(velocity.abs() / natural)
    }

    /// Progress `0.0..=1.0` of the spring easing at `t`; `t` spans the settle time and the ends are exactly `0` and `1`.
    pub fn ease(self, t: f64) -> f64 {
        let t = Maths::unit(t);
        if t >= 1.0 {
            return 1.0;
        }
        if t <= 0.0 {
            return 0.0;
        }
        let span = self.span();
        1.0 + self.solve(-1.0, self.velocity, t * span).0
    }
}

/// A free motion that slows to a stop, parameterised in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decay {
    /// Exponential slowdown with the time constant `tau`.
    Exponential(f64),
    /// Constant deceleration.
    Brake(f64),
}

impl Decay {
    const TAIL: f64 = 0.25;

    /// Whether the parameter is finite and positive.
    pub fn valid(self) -> bool {
        match self {
            Decay::Exponential(value) | Decay::Brake(value) => value.is_finite() && value > 0.0,
        }
    }

    /// Total distance travelled from `velocity` until it stops.
    pub fn travel(self, velocity: f64) -> f64 {
        match self {
            Decay::Exponential(tau) => velocity * tau,
            Decay::Brake(deceleration) => velocity * velocity.abs() / (2.0 * deceleration),
        }
    }

    /// The decay of the same kind that travels `distance` from `velocity`. `None` if that is not valid.
    pub fn reaching(self, velocity: f64, distance: f64) -> Option<Decay> {
        let fitted = match self {
            Decay::Exponential(_) => Decay::Exponential(distance / velocity),
            Decay::Brake(_) => Decay::Brake(velocity * velocity.abs() / (2.0 * distance)),
        };
        fitted.valid().then_some(fitted)
    }

    /// Seconds until the motion has stopped, at most [`Spring::LIMIT`].
    pub fn settle(self, velocity: f64) -> f64 {
        let time = match self {
            Decay::Exponential(tau) if velocity != 0.0 => {
                let rest = (Spring::REST * (velocity * tau).abs()).min(Self::TAIL);
                tau * ((velocity * tau).abs() / rest).ln().max(0.0)
            }
            Decay::Exponential(_) => 0.0,
            Decay::Brake(deceleration) => velocity.abs() / deceleration,
        };
        if time.is_finite() {
            time.clamp(0.0, Spring::LIMIT)
        } else {
            Spring::LIMIT
        }
    }

    /// Distance travelled and velocity at `time` seconds from `velocity`.
    pub fn solve(self, velocity: f64, time: f64) -> (f64, f64) {
        match self {
            Decay::Exponential(tau) => {
                let fade = (-time / tau).exp();
                (velocity * tau * (1.0 - fade), velocity * fade)
            }
            Decay::Brake(deceleration) => {
                let stop = velocity.abs() / deceleration;
                if time >= stop {
                    return (self.travel(velocity), 0.0);
                }
                let slow = deceleration.copysign(velocity);
                let travel = self.travel(velocity);
                let way = velocity * time - slow * time * time / 2.0;
                (
                    if velocity > 0.0 {
                        way.min(travel)
                    } else {
                        way.max(travel)
                    },
                    velocity - slow * time,
                )
            }
        }
    }
}

/// A curve that maps progress `0.0..=1.0` to eased progress.
#[derive(Clone, Copy, Debug)]
pub enum Easing {
    /// The exponential ease-out of the standard smooth scroll.
    Lenis,
    /// No easing.
    Linear,
    /// A power curve with the given exponent.
    Power(Shape, f64),
    /// A sine curve.
    Sine(Shape),
    /// A circular curve.
    Circ(Shape),
    /// An exponential curve.
    Expo(Shape),
    /// Overshooting back curve with the given overshoot.
    Back(Shape, f64),
    /// Elastic curve with the given amplitude and period.
    Elastic(Shape, f64, f64),
    /// A bouncing curve.
    Bounce(Shape),
    /// A cubic Bezier curve.
    Bezier(Bezier),
    /// A stepped curve with the given step count and jump mode.
    Steps(u32, Jump),
    /// A curve stored in [`Stops`]; resolved by [`Easing::sample`].
    Stops(Handle),
    /// The settling curve of a spring.
    Spring(Spring),
    /// Smoothstep, `3t^2 - 2t^3`.
    Smooth,
    /// Smootherstep, `6t^5 - 15t^4 + 10t^3`.
    Smoother,
    /// Exponential growth by the given ratio between the end and the start.
    ExpoScale(f64),
    /// A caller-supplied function from progress to eased progress.
    Custom(fn(f64) -> f64),
}

impl Easing {
    /// Default exponent of the plain `in`, `out` and `inOut` names.
    pub const POWER: f64 = 1.68;
    /// Exponent of quad.
    pub const QUAD: f64 = 2.0;
    /// Exponent of cubic.
    pub const CUBIC: f64 = 3.0;
    /// Exponent of quart.
    pub const QUART: f64 = 4.0;
    /// Exponent of quint.
    pub const QUINT: f64 = 5.0;
    /// Default overshoot of back.
    pub const OVERSHOOT: f64 = 1.7;
    /// Default amplitude of elastic.
    pub const AMPLITUDE: f64 = 1.0;
    /// Default period of elastic.
    pub const PERIOD: f64 = 0.3;
    const RATIO: f64 = 1e12;

    /// The easing for a name such as `linear`, `out`, `inQuad`, `outBack` or
    /// `inOutElastic`, with the default parameters. `None` for unknown names.
    pub fn named(name: &str) -> Option<Easing> {
        if name == "linear" {
            return Some(Easing::Linear);
        }
        if name == "lenis" {
            return Some(Easing::Lenis);
        }
        let (shape, rest) = [
            ("inOut", Shape::InOut),
            ("outIn", Shape::OutIn),
            ("in", Shape::In),
            ("out", Shape::Out),
        ]
        .into_iter()
        .find_map(|(prefix, shape)| name.strip_prefix(prefix).map(|rest| (shape, rest)))?;
        Some(match rest {
            "" => Easing::Power(shape, Easing::POWER),
            "Quad" => Easing::Power(shape, Easing::QUAD),
            "Cubic" => Easing::Power(shape, Easing::CUBIC),
            "Quart" => Easing::Power(shape, Easing::QUART),
            "Quint" => Easing::Power(shape, Easing::QUINT),
            "Sine" => Easing::Sine(shape),
            "Circ" => Easing::Circ(shape),
            "Expo" => Easing::Expo(shape),
            "Bounce" => Easing::Bounce(shape),
            "Back" => Easing::Back(shape, Easing::OVERSHOOT),
            "Elastic" => Easing::Elastic(shape, Easing::AMPLITUDE, Easing::PERIOD),
            _ => return None,
        })
    }

    /// The eased progress at `t`. Curves are clamped to `0..=1` except custom ones; invalid parameters fall back to linear. [`Easing::Stops`] is linear here, use [`Easing::sample`].
    #[inline]
    pub fn apply(self, t: f64) -> f64 {
        match self {
            Easing::Lenis => (1.001 - 2f64.powf(-10.0 * t)).min(1.0),
            Easing::Linear => Maths::unit(t),
            Easing::Custom(curve) => curve(t),
            _ => self.catalog(t),
        }
    }

    #[inline(never)]
    fn catalog(self, t: f64) -> f64 {
        match self {
            _ if !self.valid() => Maths::unit(t),
            Easing::Lenis | Easing::Linear | Easing::Custom(_) => t,
            Easing::Bezier(bezier) => bezier.apply(Maths::unit(t)),
            Easing::Steps(steps, jump) => jump.apply(steps, Maths::unit(t)),
            Easing::Stops(_) => Maths::unit(t),
            Easing::Spring(spring) => spring.ease(t),
            Easing::Smooth => Self::smooth(Maths::unit(t)),
            Easing::Smoother => Self::smoother(Maths::unit(t)),
            Easing::ExpoScale(ratio) => Self::scaled(Maths::unit(t), ratio),
            Easing::Power(shape, _)
            | Easing::Sine(shape)
            | Easing::Circ(shape)
            | Easing::Expo(shape)
            | Easing::Back(shape, _)
            | Easing::Elastic(shape, _, _)
            | Easing::Bounce(shape) => self.shaped(shape, Maths::unit(t)),
        }
    }

    /// Like [`Easing::apply`] but resolves [`Easing::Stops`] in `stops`.
    pub fn sample(self, t: f64, stops: &Stops) -> f64 {
        match self {
            Easing::Stops(handle) => stops.sample(handle, t).unwrap_or_else(|| Maths::unit(t)),
            _ => self.apply(t),
        }
    }

    /// Whether the parameters are usable (finite, positive where needed, steps that jump at least once).
    pub fn valid(self) -> bool {
        match self {
            Easing::Power(_, power) => power.is_finite() && power > 0.0,
            Easing::Back(_, overshoot) => overshoot.is_finite(),
            Easing::Elastic(_, amplitude, period) => amplitude.is_finite() && period.is_finite(),
            Easing::Steps(steps, jump) => jump.jumps(steps) >= 1,
            Easing::ExpoScale(ratio) => ratio.is_finite() && ratio > 0.0,
            _ => true,
        }
    }

    pub(crate) fn standalone(self) -> bool {
        self.valid() && !matches!(self, Easing::Stops(_))
    }

    fn shaped(self, shape: Shape, t: f64) -> f64 {
        match shape {
            Shape::In => self.rise(t),
            Shape::Out => 1.0 - self.rise(1.0 - t),
            Shape::InOut if t < 0.5 => self.rise(t * 2.0) / 2.0,
            Shape::InOut => 1.0 - self.rise(t * -2.0 + 2.0) / 2.0,
            Shape::OutIn if t < 0.5 => (1.0 - self.rise(1.0 - t * 2.0)) / 2.0,
            Shape::OutIn => (self.rise(t * 2.0 - 1.0) + 1.0) / 2.0,
        }
    }

    fn smooth(t: f64) -> f64 {
        t * t * (3.0 - 2.0 * t)
    }

    fn smoother(t: f64) -> f64 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    fn scaled(t: f64, ratio: f64) -> f64 {
        let growth = Maths::clamp(1.0 / Self::RATIO, ratio, Self::RATIO).ln();
        if growth == 0.0 || !ratio.is_finite() {
            t
        } else {
            (growth * t).exp_m1() / growth.exp_m1()
        }
    }

    fn expo(t: f64) -> f64 {
        (2f64.powf(10.0 * t) - 1.0) / 1023.0
    }

    fn rise(self, t: f64) -> f64 {
        match self {
            Easing::Power(_, power) => t.powf(power),
            Easing::Sine(_) => 1.0 - (t * (std::f64::consts::PI / 2.0)).cos(),
            Easing::Circ(_) => 1.0 - (1.0 - t * t).sqrt(),
            Easing::Expo(_) => Self::expo(t),
            Easing::Back(_, overshoot) => (overshoot + 1.0) * t * t * t - overshoot * t * t,
            Easing::Elastic(_, amplitude, period) => {
                let amplitude = Maths::clamp(1.0, amplitude, 10.0);
                let period = Maths::clamp(1e-7, period, 2.0);
                let turn = std::f64::consts::TAU;
                let shift = period / turn * (1.0 / amplitude).asin();
                -amplitude * Self::expo(t) * (((1.0 - t) - shift) * (turn / period)).sin()
            }
            Easing::Bounce(_) => {
                let mut band = 4.0;
                let mut width;
                loop {
                    band -= 1.0;
                    width = 2f64.powf(band);
                    if !(t < (width - 1.0) / 11.0 && band != 0.0) {
                        break;
                    }
                }
                1.0 / 4f64.powf(3.0 - band) - 7.5625 * ((width * 3.0 - 2.0) / 22.0 - t).powi(2)
            }
            _ => t,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Countdown {
    delay: f64,
    armed: bool,
    due: f64,
}

impl Countdown {
    pub(crate) const fn new(delay: f64) -> Self {
        Self {
            delay,
            armed: false,
            due: f64::NAN,
        }
    }

    pub(crate) fn armed(&self) -> bool {
        self.armed
    }

    pub(crate) fn arm(&mut self) {
        self.armed = true;
        self.due = f64::NAN;
    }

    pub(crate) fn clear(&mut self) {
        self.armed = false;
    }

    pub(crate) fn fire(&mut self, now: f64) -> bool {
        if !self.armed {
            return false;
        }
        if self.due.is_nan() {
            self.due = now + self.delay;
            return false;
        }
        if now < self.due {
            return false;
        }
        self.armed = false;
        true
    }
}

/// How a value moves to its target: damping, or a duration with an easing, or a spring. Unset parts are filled from defaults.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Damping factor per frame at 60 frames per second; the value closes that fraction of the gap each frame.
    pub lerp: Option<f64>,
    /// Duration in seconds.
    pub duration: Option<f64>,
    /// The easing; a spring easing drives the motion without a duration.
    pub easing: Option<Easing>,
}

impl Motion {
    /// A damped motion with the given factor per frame.
    pub const fn damped(lerp: f64) -> Self {
        Self {
            lerp: Some(lerp),
            duration: None,
            easing: None,
        }
    }

    /// A timed motion with `duration` in seconds and an easing.
    pub const fn timed(duration: f64, easing: Easing) -> Self {
        Self {
            lerp: None,
            duration: Some(duration),
            easing: Some(easing),
        }
    }

    /// A motion driven by a spring.
    pub const fn spring(spring: Spring) -> Self {
        Self {
            lerp: None,
            duration: None,
            easing: Some(Easing::Spring(spring)),
        }
    }

    pub(crate) fn settled(mut self) -> Self {
        match (self.duration, self.easing) {
            (Some(_), None) => self.easing = Some(Easing::Lenis),
            (None, Some(Easing::Spring(_))) => {}
            (None, Some(_)) => self.duration = Some(1.0),
            _ => {}
        }
        self
    }

    pub(crate) fn or(self, base: Motion) -> Self {
        Self {
            lerp: self.lerp.or(base.lerp),
            duration: self.duration.or(base.duration),
            easing: self.easing.or(base.easing),
        }
    }

    pub(crate) fn finite(&self) -> bool {
        let usable = |value: f64| value.is_finite() && value >= 0.0;
        self.lerp.is_none_or(usable)
            && self.duration.is_none_or(usable)
            && self.easing.is_none_or(Easing::standalone)
    }
}

#[derive(Clone, Copy, Debug)]
enum Curve {
    Timed {
        duration: f64,
        easing: Easing,
    },
    Damped {
        lambda: f64,
    },
    Jump,
    Spring {
        natural: f64,
        ratio: f64,
        velocity: f64,
        settle: f64,
    },
    Decay {
        decay: Decay,
        velocity: f64,
        settle: f64,
    },
}

impl Curve {
    fn bounce(natural: f64, ratio: f64, offset: f64, velocity: f64) -> Self {
        Curve::Spring {
            natural,
            ratio,
            velocity,
            settle: Spring::calm(
                natural,
                ratio,
                offset,
                velocity,
                Spring::limit(natural, offset, velocity),
            ),
        }
    }

    fn of(motion: Motion, offset: f64, velocity: f64) -> Self {
        match (motion.duration, motion.easing, motion.lerp) {
            (None, Some(Easing::Spring(spring)), _) => {
                let (natural, ratio) = spring.natural();
                Self::bounce(natural, ratio, offset, velocity)
            }
            (Some(duration), Some(easing), _) if duration > 0.0 && duration.is_finite() => {
                Curve::Timed { duration, easing }
            }
            (_, _, Some(lerp)) if lerp > 0.0 && lerp.is_finite() => Curve::Damped {
                lambda: lerp * 60.0,
            },
            _ => Curve::Jump,
        }
    }
}

/// The result of one animation step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// The value after the step.
    pub value: f64,
    /// Whether the motion has finished and stopped.
    pub completed: bool,
}

/// Moves one value toward a target by damping, a timed easing, a spring or a decay, one step at a time.
#[derive(Clone, Copy, Debug)]
pub struct Animate {
    running: bool,
    value: f64,
    from: f64,
    to: f64,
    current_time: f64,
    curve: Curve,
    pixel: f64,
    ceiling: f64,
    brake: f64,
    reach: f64,
}

impl Default for Animate {
    fn default() -> Self {
        Self {
            running: false,
            value: 0.0,
            from: 0.0,
            to: 0.0,
            current_time: 0.0,
            curve: Curve::Jump,
            pixel: 0.0,
            ceiling: f64::INFINITY,
            brake: 0.0,
            reach: 0.0,
        }
    }
}

impl Animate {
    const EPSILON: f64 = 0.05;
    const SLOPE: f64 = 1e-4;
    const TRACK: f64 = 30.0;

    /// An animator that moves in whole multiples of `pixel`; non-finite or negative counts as zero (no snapping).
    pub fn with_pixel(pixel: f64) -> Self {
        Self {
            pixel: if pixel.is_finite() {
                pixel.max(0.0)
            } else {
                0.0
            },
            ..Self::default()
        }
    }

    /// Makes slow damped motion end with a constant brake once the remaining distance is below `rest`.
    pub fn braking(mut self, rest: f64) -> Self {
        self.brake = if rest.is_finite() { rest.max(0.0) } else { 0.0 };
        self
    }

    /// Starts a motion from `from` to `to`.
    pub fn start(&mut self, from: f64, to: f64, motion: Motion) {
        self.begin(from, to, Curve::of(motion, from - to, 0.0));
    }

    /// Like [`Animate::start`] with an initial `velocity` for spring motions.
    pub fn fling(&mut self, from: f64, to: f64, velocity: f64, motion: Motion) {
        let velocity = if velocity.is_finite() { velocity } else { 0.0 };
        self.begin(from, to, Curve::of(motion, from - to, velocity));
    }

    /// Starts a free glide from `from` with `velocity` that slows by `decay`.
    pub fn glide(&mut self, from: f64, velocity: f64, decay: Decay) {
        let curve = if decay.valid() && velocity.is_finite() {
            Curve::Decay {
                decay,
                velocity,
                settle: decay.settle(velocity),
            }
        } else {
            Curve::Jump
        };
        let travel = match curve {
            Curve::Decay { .. } => decay.travel(velocity),
            _ => 0.0,
        };
        self.begin(from, from + travel, curve);
    }

    fn begin(&mut self, from: f64, to: f64, curve: Curve) {
        if !(to - from).is_finite() {
            self.running = false;
            return;
        }
        self.from = from;
        self.value = from;
        self.to = to;
        self.curve = curve;
        self.current_time = 0.0;
        self.ceiling = f64::INFINITY;
        self.reach = 0.0;
        self.running = true;
    }

    /// The current velocity in units per second; `0.0` if not running.
    pub fn velocity(&self) -> f64 {
        if !self.running {
            return 0.0;
        }
        match self.curve {
            Curve::Spring {
                natural,
                ratio,
                velocity,
                ..
            } => {
                Spring::swing(
                    natural,
                    ratio,
                    self.from - self.to,
                    velocity,
                    self.current_time,
                )
                .1
            }
            Curve::Decay {
                decay, velocity, ..
            } => decay.solve(velocity, self.current_time).1,
            Curve::Damped { lambda } => {
                let rest = self.to - self.value;
                if self.reach > 0.0 {
                    (lambda * (self.reach * rest.abs()).sqrt()).copysign(rest)
                } else {
                    lambda * rest
                }
            }
            Curve::Timed { duration, easing } => {
                let progress = Maths::clamp(0.0, self.current_time / duration, 1.0);
                let reach = Self::SLOPE.min(progress);
                if reach <= 0.0 {
                    return 0.0;
                }
                let rise = easing.apply(progress) - easing.apply(progress - reach);
                (self.to - self.from) * rise / (reach * duration)
            }
            Curve::Jump => 0.0,
        }
    }

    fn quantized(&mut self, ideal: f64, delta_time: f64) -> f64 {
        let rest = self.to - self.value;
        let allowed = (self.ceiling * delta_time / self.pixel).round().max(1.0);
        let pixels = (ideal.abs() / self.pixel).round().max(1.0).min(allowed);
        self.ceiling = pixels * self.pixel / delta_time;
        let step = pixels * self.pixel;
        if step >= rest.abs() {
            self.to
        } else {
            self.value + step.copysign(rest)
        }
    }

    /// Stops without finishing; the value stays where it is.
    pub fn stop(&mut self) {
        self.running = false;
    }

    /// Moves the target to `to` while the current value is `value`, keeping the motion going.
    pub fn retarget(&mut self, value: f64, to: f64) {
        if value == self.value && to == self.to {
            return;
        }
        match self.curve {
            Curve::Timed { .. } => {
                self.from = value;
                self.current_time = 0.0;
            }
            Curve::Spring { natural, ratio, .. } => {
                let velocity = self.velocity();
                self.curve = Curve::bounce(natural, ratio, value - to, velocity);
                self.from = value;
                self.current_time = 0.0;
            }
            Curve::Decay { .. } => self.curve = Curve::Jump,
            Curve::Damped { .. } | Curve::Jump => {}
        }
        self.value = value;
        self.to = to;
        self.ceiling = f64::INFINITY;
        self.reach = 0.0;
    }

    /// Whether a motion is running.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// The target value.
    pub fn to(&self) -> f64 {
        self.to
    }

    /// The current value.
    pub fn value(&self) -> f64 {
        self.value
    }

    #[inline(never)]
    fn physics(curve: Curve, from: f64, to: f64, time: f64) -> (f64, bool) {
        let (settle, position) = match curve {
            Curve::Spring {
                natural,
                ratio,
                velocity,
                settle,
            } => (
                settle,
                to + Spring::swing(natural, ratio, from - to, velocity, time).0,
            ),
            Curve::Decay {
                decay,
                velocity,
                settle,
            } => (settle, from + decay.solve(velocity, time).0),
            _ => (0.0, to),
        };
        if time >= settle {
            (to, true)
        } else {
            (position, false)
        }
    }

    #[inline(never)]
    fn braked(&mut self, lambda: f64, delta_time: f64) -> f64 {
        let rest = self.to - self.value;
        let mut left = delta_time;
        let mut start = rest.abs();
        if self.reach == 0.0 {
            if start > self.brake {
                let damped = Maths::damp(self.value, self.to, lambda, delta_time);
                if (self.to - damped).abs() >= self.brake {
                    return damped;
                }
                left -= (start / self.brake).ln() / lambda;
                start = self.brake;
            }
            self.reach = start;
        }
        let root = start.sqrt() - lambda * self.reach.sqrt() * left / 2.0;
        if root <= 0.0 {
            self.to
        } else if left > 0.0 {
            self.to - (root * root).copysign(rest)
        } else {
            self.value
        }
    }

    /// Advances by `delta_time` seconds. `None` if not running, otherwise the new value and whether it finished.
    pub fn advance(&mut self, delta_time: f64) -> Option<Step> {
        if !self.running {
            return None;
        }
        let delta_time = delta_time.max(0.0);
        let completed = match self.curve {
            Curve::Timed { duration, easing } => {
                self.current_time += delta_time;
                let progress = Maths::clamp(0.0, self.current_time / duration, 1.0);
                let completed = progress >= 1.0;
                let eased = if completed {
                    1.0
                } else {
                    easing.apply(progress)
                };
                self.value = self.from + (self.to - self.from) * eased;
                completed
            }
            Curve::Damped { lambda } => {
                let damped = if self.brake > 0.0 && self.pixel == 0.0 && lambda < Self::TRACK {
                    self.braked(lambda, delta_time)
                } else {
                    Maths::damp(self.value, self.to, lambda, delta_time)
                };
                let next = if self.pixel > 0.0 && delta_time > 0.0 {
                    self.quantized(damped - self.value, delta_time)
                } else {
                    damped
                };
                let stalled = next == self.value && delta_time > 0.0;
                self.value = next;
                let near = if self.reach > 0.0 {
                    self.value == self.to
                } else {
                    (self.to - self.value).abs() < Self::EPSILON
                };
                let completed = stalled || near;
                if completed {
                    self.value = self.to;
                }
                completed
            }
            Curve::Jump => {
                self.value = self.to;
                true
            }
            Curve::Spring { .. } | Curve::Decay { .. } => {
                self.current_time += delta_time;
                let (value, completed) =
                    Self::physics(self.curve, self.from, self.to, self.current_time);
                self.value = value;
                completed
            }
        };
        let completed = completed || !self.value.is_finite();
        if !self.value.is_finite() {
            self.value = self.to;
        }
        if completed {
            self.running = false;
        }
        Some(Step {
            value: self.value,
            completed,
        })
    }
}

/// A playback action a scroll watch applies to a clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cue {
    /// No action.
    #[default]
    None,
    /// Plays the clip.
    Play,
    /// Pauses the clip.
    Pause,
    /// Resumes the clip.
    Resume,
    /// Restarts the clip from the beginning.
    Restart,
    /// Reverses the clip.
    Reverse,
    /// Jumps the clip to its end.
    Complete,
    /// Reverts the clip to its initial state.
    Revert,
}

/// What a command or input reports back: a set of flags plus an optional id of a created item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    bits: u8,
    id: Option<u64>,
}

impl Reply {
    /// No flags, nothing to report.
    pub const NONE: Reply = Reply { bits: 0, id: None };
    /// The host should prevent the default action of the input.
    pub const PREVENT: Reply = Reply { bits: 1, id: None };
    /// The input was consumed; outer scroll areas on the event path ignore it.
    pub const STOP: Reply = Reply {
        bits: 1 << 1,
        id: None,
    };
    /// The command was refused, for example because of invalid values or a full store.
    pub const REJECTED: Reply = Reply {
        bits: 1 << 2,
        id: None,
    };
    /// The command named a handle that does not exist.
    pub const UNKNOWN: Reply = Reply {
        bits: 1 << 3,
        id: None,
    };
    /// A click on a same-page anchor link was resolved and the engine scrolls to it.
    pub const ANCHOR: Reply = Reply {
        bits: 1 << 4,
        id: None,
    };

    /// Whether all flags of `other` are set; false if `other` has none.
    pub fn contains(self, other: Reply) -> bool {
        other.bits != 0 && self.bits & other.bits == other.bits
    }

    /// Whether no flag is set.
    pub fn is_none(self) -> bool {
        self.bits == 0
    }

    /// The raw id of a created item, if any.
    pub fn id(self) -> Option<u64> {
        self.id
    }

    /// The id of a created item as a [`Handle`], if any.
    pub fn handle(self) -> Option<Handle> {
        self.id.map(Handle::from_raw)
    }

    pub(crate) fn created(id: u64) -> Reply {
        Reply {
            bits: 0,
            id: Some(id),
        }
    }

    pub(crate) fn with(self, other: Reply) -> Reply {
        Reply {
            bits: self.bits | other.bits,
            id: self.id.or(other.id),
        }
    }
}

/// A rejected input, carrying a short reason; shown by [`Display`](std::fmt::Display).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid(pub(crate) &'static str);

impl fmt::Display for Invalid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for Invalid {}

/// Counts items dropped from a list that grew past its limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spill {
    lost: u64,
}

impl Spill {
    /// Most items such a list keeps.
    pub const LIMIT: usize = 65_536;

    pub(crate) fn trim<T>(&mut self, items: &mut Vec<T>) {
        let excess = items.len().saturating_sub(Self::LIMIT);
        if excess > 0 {
            items.drain(..excess);
            self.lost = self.lost.saturating_add(excess as u64);
        }
    }

    pub(crate) fn take(&mut self) -> Option<u64> {
        let lost = std::mem::take(&mut self.lost);
        (lost > 0).then_some(lost)
    }
}

/// A JSON value read and written without outside code. Objects keep their order; on duplicate
/// keys [`Json::get`] answers the last one, like JavaScript.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// A finite number.
    Number(f64),
    /// A string.
    Text(String),
    /// An array.
    List(Vec<Json>),
    /// An object as ordered key and value pairs.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Longest accepted input in bytes.
    pub const LONGEST: usize = 1_048_576;
    /// Deepest accepted nesting of arrays and objects.
    pub const DEEPEST: usize = 64;
    /// The input is not valid JSON or holds a number outside `f64`.
    pub const MALFORMED: Invalid = Invalid("malformed json");
    /// The input is longer than [`Json::LONGEST`] or deeper than [`Json::DEEPEST`].
    pub const TOO_LARGE: Invalid = Invalid("json too long or too deep");

    /// Reads one JSON value; only whitespace may surround it.
    pub fn parse(text: &str) -> Result<Json, Invalid> {
        if text.len() > Self::LONGEST {
            return Err(Self::TOO_LARGE);
        }
        let mut at = 0;
        let value = Self::value(text, &mut at, 0)?;
        Self::blank(text.as_bytes(), &mut at);
        if at == text.len() {
            Ok(value)
        } else {
            Err(Self::MALFORMED)
        }
    }

    /// The value under `key` if this is an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The number, if this is one.
    pub fn number(&self) -> Option<f64> {
        match self {
            Json::Number(number) => Some(*number),
            _ => None,
        }
    }

    /// The string, if this is one.
    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    pub fn boolean(&self) -> Option<bool> {
        match self {
            Json::Bool(flag) => Some(*flag),
            _ => None,
        }
    }

    /// The items, if this is an array.
    pub fn list(&self) -> Option<&[Json]> {
        match self {
            Json::List(items) => Some(items),
            _ => None,
        }
    }

    /// Appends this value as compact JSON. Non-finite numbers become `null`.
    pub fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
            Json::Number(number) if number.is_finite() => out.push_str(&number.to_string()),
            Json::Number(_) => out.push_str("null"),
            Json::Text(text) => Self::quote(text, out),
            Json::List(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (index, (name, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    Self::quote(name, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }

    /// This value as compact JSON text.
    pub fn written(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn quote(text: &str, out: &mut String) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        out.push('"');
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if u32::from(c) < 0x20 => {
                    let code = u32::from(c) as usize;
                    out.push_str("\\u00");
                    out.push(char::from(HEX[code >> 4]));
                    out.push(char::from(HEX[code & 15]));
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }

    fn blank(bytes: &[u8], at: &mut usize) {
        while matches!(bytes.get(*at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            *at += 1;
        }
    }

    fn eat(bytes: &[u8], at: &mut usize, byte: u8) -> bool {
        Self::blank(bytes, at);
        let found = bytes.get(*at) == Some(&byte);
        if found {
            *at += 1;
        }
        found
    }

    fn value(text: &str, at: &mut usize, depth: usize) -> Result<Json, Invalid> {
        let bytes = text.as_bytes();
        Self::blank(bytes, at);
        if depth >= Self::DEEPEST && matches!(bytes.get(*at), Some(b'{' | b'[')) {
            return Err(Self::TOO_LARGE);
        }
        match bytes.get(*at) {
            Some(b'{') => {
                *at += 1;
                let mut fields = Vec::new();
                if Self::eat(bytes, at, b'}') {
                    return Ok(Json::Object(fields));
                }
                loop {
                    Self::blank(bytes, at);
                    let name = Self::quoted(text, at)?;
                    if !Self::eat(bytes, at, b':') {
                        return Err(Self::MALFORMED);
                    }
                    fields.push((name, Self::value(text, at, depth + 1)?));
                    if Self::eat(bytes, at, b'}') {
                        return Ok(Json::Object(fields));
                    }
                    if !Self::eat(bytes, at, b',') {
                        return Err(Self::MALFORMED);
                    }
                }
            }
            Some(b'[') => {
                *at += 1;
                let mut items = Vec::new();
                if Self::eat(bytes, at, b']') {
                    return Ok(Json::List(items));
                }
                loop {
                    items.push(Self::value(text, at, depth + 1)?);
                    if Self::eat(bytes, at, b']') {
                        return Ok(Json::List(items));
                    }
                    if !Self::eat(bytes, at, b',') {
                        return Err(Self::MALFORMED);
                    }
                }
            }
            Some(b'"') => Self::quoted(text, at).map(Json::Text),
            Some(b't') => Self::word(bytes, at, b"true", Json::Bool(true)),
            Some(b'f') => Self::word(bytes, at, b"false", Json::Bool(false)),
            Some(b'n') => Self::word(bytes, at, b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => Self::numeral(text, at),
            _ => Err(Self::MALFORMED),
        }
    }

    fn word(bytes: &[u8], at: &mut usize, word: &[u8], value: Json) -> Result<Json, Invalid> {
        if bytes[*at..].starts_with(word) {
            *at += word.len();
            Ok(value)
        } else {
            Err(Self::MALFORMED)
        }
    }

    fn digits(bytes: &[u8], at: &mut usize) -> usize {
        let start = *at;
        while bytes.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at - start
    }

    fn numeral(text: &str, at: &mut usize) -> Result<Json, Invalid> {
        let bytes = text.as_bytes();
        let start = *at;
        if bytes.get(*at) == Some(&b'-') {
            *at += 1;
        }
        let whole = Self::digits(bytes, at);
        if whole == 0 || (whole > 1 && bytes[*at - whole] == b'0') {
            return Err(Self::MALFORMED);
        }
        if bytes.get(*at) == Some(&b'.') {
            *at += 1;
            if Self::digits(bytes, at) == 0 {
                return Err(Self::MALFORMED);
            }
        }
        if matches!(bytes.get(*at), Some(b'e' | b'E')) {
            *at += 1;
            if matches!(bytes.get(*at), Some(b'+' | b'-')) {
                *at += 1;
            }
            if Self::digits(bytes, at) == 0 {
                return Err(Self::MALFORMED);
            }
        }
        text[start..*at]
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(Json::Number)
            .ok_or(Self::MALFORMED)
    }

    fn quoted(text: &str, at: &mut usize) -> Result<String, Invalid> {
        let bytes = text.as_bytes();
        if bytes.get(*at) != Some(&b'"') {
            return Err(Self::MALFORMED);
        }
        *at += 1;
        let mut out = String::new();
        loop {
            let start = *at;
            while bytes
                .get(*at)
                .is_some_and(|&byte| byte != b'"' && byte != b'\\' && byte >= 0x20)
            {
                *at += 1;
            }
            out.push_str(&text[start..*at]);
            match bytes.get(*at) {
                Some(b'"') => {
                    *at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    *at += 1;
                    out.push(Self::escape(bytes, at)?);
                }
                _ => return Err(Self::MALFORMED),
            }
        }
    }

    fn escape(bytes: &[u8], at: &mut usize) -> Result<char, Invalid> {
        let byte = bytes.get(*at).copied().ok_or(Self::MALFORMED)?;
        *at += 1;
        let plain = match byte {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let high = Self::hex(bytes, at)?;
                let code = if (0xD800..0xDC00).contains(&high) {
                    if !bytes[*at..].starts_with(b"\\u") {
                        return Err(Self::MALFORMED);
                    }
                    *at += 2;
                    let low = Self::hex(bytes, at)?;
                    if !(0xDC00..0xE000).contains(&low) {
                        return Err(Self::MALFORMED);
                    }
                    0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
                } else {
                    high
                };
                return char::from_u32(code).ok_or(Self::MALFORMED);
            }
            _ => return Err(Self::MALFORMED),
        };
        Ok(plain)
    }

    fn hex(bytes: &[u8], at: &mut usize) -> Result<u32, Invalid> {
        let digits = bytes.get(*at..*at + 4).ok_or(Self::MALFORMED)?;
        let mut code = 0;
        for &digit in digits {
            code = code * 16 + char::from(digit).to_digit(16).ok_or(Self::MALFORMED)?;
        }
        *at += 4;
        Ok(code)
    }
}

/// A color space for channels and mixing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// Gamma-encoded sRGB: red, green, blue.
    Srgb,
    /// Linear-light RGB: red, green, blue.
    Linear,
    /// Oklab: lightness, a, b.
    Oklab,
    /// Oklch: lightness, chroma, hue in degrees.
    Oklch,
}

/// A color stored as sRGB channels and alpha `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

impl Color {
    const LONGEST: usize = 256;
    const REACH: f64 = 1e6;

    /// A color from sRGB channels and alpha; alpha is clamped. `None` if a value is not finite or out of range.
    pub fn rgba(red: f64, green: f64, blue: f64, alpha: f64) -> Option<Color> {
        Self::from_space(Space::Srgb, [red, green, blue, alpha])
    }

    /// A color from four channels (alpha last) in `space`. `None` if a value is not finite or out of range.
    pub fn from_space(space: Space, channels: [f64; 4]) -> Option<Color> {
        if !channels.iter().all(|value| value.is_finite()) {
            return None;
        }
        let [first, second, third, alpha] = channels;
        let [red, green, blue] = match space {
            Space::Srgb => [first, second, third],
            Space::Linear => [first, second, third].map(Self::encode),
            Space::Oklab => Self::from_oklab(first, second, third).map(Self::encode),
            Space::Oklch => {
                let (sin, cos) = third.to_radians().sin_cos();
                Self::from_oklab(first, second * cos, second * sin).map(Self::encode)
            }
        };
        let color = Color {
            red,
            green,
            blue,
            alpha: alpha.clamp(0.0, 1.0),
        };
        [red, green, blue]
            .iter()
            .all(|value| value.is_finite() && value.abs() <= Self::REACH)
            .then_some(color)
    }

    /// The four channels in `space`, alpha last.
    pub fn channels(self, space: Space) -> [f64; 4] {
        let srgb = [self.red, self.green, self.blue];
        let [first, second, third] = match space {
            Space::Srgb => srgb,
            Space::Linear => srgb.map(Self::decode),
            Space::Oklab => Self::to_oklab(srgb.map(Self::decode)),
            Space::Oklch => {
                let [lightness, a, b] = Self::to_oklab(srgb.map(Self::decode));
                [
                    lightness,
                    a.hypot(b),
                    Maths::modulo(b.atan2(a).to_degrees(), 360.0),
                ]
            }
        };
        [first, second, third, self.alpha]
    }

    /// Mixes toward `other` by `t` (clamped to `0..=1`) in `space`; Oklch hue takes the short way. Falls back to the nearer end if the result is invalid.
    pub fn mix(self, other: Color, t: f64, space: Space) -> Color {
        let t = Maths::unit(t);
        let from = self.channels(space);
        let to = other.channels(space);
        let mut mixed = [0.0; 4];
        for index in 0..4 {
            mixed[index] = Maths::lerp(from[index], to[index], t);
        }
        if space == Space::Oklch {
            mixed[2] = Self::hue(from, to, t);
        }
        Self::from_space(space, mixed).unwrap_or(if t < 0.5 { self } else { other })
    }

    fn hue(from: [f64; 4], to: [f64; 4], t: f64) -> f64 {
        const GREY: f64 = 1e-9;
        let (start, end) = match (from[1] < GREY, to[1] < GREY) {
            (true, false) => (to[2], to[2]),
            (false, true) => (from[2], from[2]),
            _ => (from[2], to[2]),
        };
        let turn = Maths::wrap(end - start, -180.0, 180.0);
        Maths::modulo(start + turn * t, 360.0)
    }

    fn decode(value: f64) -> f64 {
        let size = value.abs();
        let linear = if size <= 0.04045 {
            size / 12.92
        } else {
            ((size + 0.055) / 1.055).powf(2.4)
        };
        linear.copysign(value)
    }

    fn encode(value: f64) -> f64 {
        let size = value.abs();
        let gamma = if size <= 0.0031308 {
            size * 12.92
        } else {
            1.055 * size.powf(1.0 / 2.4) - 0.055
        };
        gamma.copysign(value)
    }

    fn to_oklab([red, green, blue]: [f64; 3]) -> [f64; 3] {
        let long = (0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue).cbrt();
        let middle = (0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue).cbrt();
        let short = (0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue).cbrt();
        [
            0.2104542553 * long + 0.7936177850 * middle - 0.0040720468 * short,
            1.9779984951 * long - 2.4285922050 * middle + 0.4505937099 * short,
            0.0259040371 * long + 0.7827717662 * middle - 0.8086757660 * short,
        ]
    }

    fn from_oklab(lightness: f64, a: f64, b: f64) -> [f64; 3] {
        let long =
            (0.9999999984505198 * lightness + 0.39633779217376786 * a + 0.2158037580607588 * b)
                .powi(3);
        let middle =
            (1.0000000088817609 * lightness - 0.10556134232365635 * a - 0.06385417477170591 * b)
                .powi(3);
        let short =
            (1.0000000546724108 * lightness - 0.08948418209496575 * a - 1.2914855378640917 * b)
                .powi(3);
        [
            4.076741661347994 * long - 3.3077115904081933 * middle + 0.2309699287294279 * short,
            -1.268438004092176 * long + 2.6097574006633715 * middle - 0.3413193963102196 * short,
            -0.004196086541837109 * long - 0.7034186144594496 * middle + 1.7076147009309448 * short,
        ]
    }

    /// Reads a CSS color: hex, `rgb()`, `hsl()`, `oklab()`, `oklch()` or `color()`. [`Invalid`] if the text is not one.
    pub fn parse(text: &str) -> Result<Color, Invalid> {
        const BAD: Invalid = Invalid("color");
        let text = text.trim();
        if text.len() > Self::LONGEST || !text.is_ascii() {
            return Err(BAD);
        }
        let lower = text.to_ascii_lowercase();
        if let Some(digits) = lower.strip_prefix('#') {
            return Self::hex(digits).ok_or(BAD);
        }
        let (name, rest) = lower.split_once('(').ok_or(BAD)?;
        let inner = rest.strip_suffix(')').ok_or(BAD)?;
        if inner.contains(['(', ')']) {
            return Err(BAD);
        }
        let mut tokens = [""; 5];
        let mut count = 0;
        let mut slash = None;
        for (index, part) in inner.split('/').enumerate() {
            if index > 1 {
                return Err(BAD);
            }
            if index == 1 {
                slash = Some(count);
            }
            for token in part
                .split([' ', ',', '\t', '\n'])
                .filter(|token| !token.is_empty())
            {
                *tokens.get_mut(count).ok_or(BAD)? = token;
                count += 1;
            }
        }
        if slash.is_some_and(|at| at + 1 != count) {
            return Err(BAD);
        }
        let name = name.trim();
        let (space, channels) = if name == "color" {
            let space = match tokens[0] {
                "srgb" => Space::Srgb,
                "srgb-linear" => Space::Linear,
                _ => return Err(BAD),
            };
            if !(count == 4 || count == 5) {
                return Err(BAD);
            }
            let mut channels = [0.0, 0.0, 0.0, 1.0];
            for (index, token) in tokens[1..count].iter().enumerate() {
                channels[index] = Self::number(token, 1.0).ok_or(BAD)?;
            }
            (space, channels)
        } else {
            if !(count == 3 || count == 4) {
                return Err(BAD);
            }
            let alpha = if count == 4 {
                Self::number(tokens[3], 1.0).ok_or(BAD)?
            } else {
                1.0
            };
            match name {
                "rgb" | "rgba" => {
                    let mut channels = [0.0, 0.0, 0.0, alpha];
                    for index in 0..3 {
                        channels[index] = (Self::number(tokens[index], 255.0).ok_or(BAD)? / 255.0)
                            .clamp(0.0, 1.0);
                    }
                    (Space::Srgb, channels)
                }
                "hsl" | "hsla" => {
                    let hue = Self::angle(tokens[0]).ok_or(BAD)?;
                    let saturation = Self::number(tokens[1], 100.0).ok_or(BAD)? / 100.0;
                    let lightness = Self::number(tokens[2], 100.0).ok_or(BAD)? / 100.0;
                    let [red, green, blue] =
                        Self::from_hsl(hue, saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
                    (Space::Srgb, [red, green, blue, alpha])
                }
                "oklab" => (
                    Space::Oklab,
                    [
                        Self::number(tokens[0], 1.0).ok_or(BAD)?.clamp(0.0, 1.0),
                        Self::number(tokens[1], 0.4).ok_or(BAD)?,
                        Self::number(tokens[2], 0.4).ok_or(BAD)?,
                        alpha,
                    ],
                ),
                "oklch" => (
                    Space::Oklch,
                    [
                        Self::number(tokens[0], 1.0).ok_or(BAD)?.clamp(0.0, 1.0),
                        Self::number(tokens[1], 0.4).ok_or(BAD)?.max(0.0),
                        Self::angle(tokens[2]).ok_or(BAD)?,
                        alpha,
                    ],
                ),
                _ => return Err(BAD),
            }
        };
        Self::from_space(space, channels).ok_or(BAD)
    }

    fn hex(digits: &str) -> Option<Color> {
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let value = |index: usize, width: usize| {
            let part = digits.get(index * width..(index + 1) * width)?;
            let number = u8::from_str_radix(part, 16).ok()?;
            Some(if width == 1 { number * 17 } else { number })
        };
        let width = match digits.len() {
            3 | 4 => 1,
            6 | 8 => 2,
            _ => return None,
        };
        let channels = digits.len() / width;
        let mut values = [255u8; 4];
        for (index, slot) in values.iter_mut().enumerate().take(channels) {
            *slot = value(index, width)?;
        }
        Self::rgba(
            f64::from(values[0]) / 255.0,
            f64::from(values[1]) / 255.0,
            f64::from(values[2]) / 255.0,
            f64::from(values[3]) / 255.0,
        )
    }

    fn number(token: &str, full: f64) -> Option<f64> {
        if token == "none" {
            return Some(0.0);
        }
        let (digits, scale) = match token.strip_suffix('%') {
            Some(digits) => (digits, full / 100.0),
            None => (token, 1.0),
        };
        let value = digits.parse::<f64>().ok()? * scale;
        value.is_finite().then_some(value)
    }

    fn angle(token: &str) -> Option<f64> {
        if token == "none" {
            return Some(0.0);
        }
        let units = [
            ("deg", 1.0),
            ("grad", 0.9),
            ("rad", 180.0 / std::f64::consts::PI),
            ("turn", 360.0),
        ];
        let (digits, scale) = units
            .iter()
            .find_map(|(unit, scale)| token.strip_suffix(unit).map(|digits| (digits, *scale)))
            .unwrap_or((token, 1.0));
        let value = digits.parse::<f64>().ok()? * scale;
        value.is_finite().then(|| Maths::modulo(value, 360.0))
    }

    fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let channel = |shift: f64| {
            let k = Maths::modulo(shift + hue / 30.0, 12.0);
            lightness - chroma / 2.0 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        [channel(0.0), channel(8.0), channel(4.0)]
    }
}

/// A 4 by 4 matrix of finite numbers stored by rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix([f64; 16]);

impl Matrix {
    /// The identity matrix.
    pub const IDENTITY: Matrix = Matrix([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    const SINGULAR: f64 = 1e-12;
    const SHIFTS: [usize; 3] = [3, 7, 11];

    /// A matrix from 16 numbers by rows. `None` if any is not finite.
    pub fn new(rows: [f64; 16]) -> Option<Matrix> {
        rows.iter()
            .all(|value| value.is_finite())
            .then_some(Matrix(rows))
    }

    /// The 16 numbers by rows.
    pub fn rows(self) -> [f64; 16] {
        self.0
    }

    /// The number at `row` and `column`; `None` if either is 4 or more.
    pub fn at(self, row: usize, column: usize) -> Option<f64> {
        if row < 4 && column < 4 {
            Some(self.cell(row, column))
        } else {
            None
        }
    }

    fn cell(self, row: usize, column: usize) -> f64 {
        self.0[row * 4 + column]
    }

    /// The product `self * other`.
    pub fn multiply(self, other: Matrix) -> Matrix {
        let mut out = [0.0; 16];
        for row in 0..4 {
            for column in 0..4 {
                out[row * 4 + column] = (0..4)
                    .map(|k| self.cell(row, k) * other.cell(k, column))
                    .sum();
            }
        }
        Matrix(out)
    }

    /// The inverse. `None` if the matrix is singular.
    pub fn inverse(self) -> Option<Matrix> {
        let mut left = self.0;
        let mut right = Self::IDENTITY.0;
        let scale = left
            .iter()
            .enumerate()
            .filter(|(index, _)| !Self::SHIFTS.contains(index))
            .fold(0.0f64, |most, (_, value)| most.max(value.abs()));
        if scale == 0.0 {
            return None;
        }
        for column in 0..4 {
            let pivot = (column..4).max_by(|a, b| {
                left[a * 4 + column]
                    .abs()
                    .total_cmp(&left[b * 4 + column].abs())
            })?;
            if left[pivot * 4 + column].abs() <= Self::SINGULAR * scale {
                return None;
            }
            for k in 0..4 {
                left.swap(column * 4 + k, pivot * 4 + k);
                right.swap(column * 4 + k, pivot * 4 + k);
            }
            let lead = left[column * 4 + column];
            for k in 0..4 {
                left[column * 4 + k] /= lead;
                right[column * 4 + k] /= lead;
            }
            for row in (0..4).filter(|row| *row != column) {
                let factor = left[row * 4 + column];
                if factor != 0.0 {
                    for k in 0..4 {
                        left[row * 4 + k] -= factor * left[column * 4 + k];
                        right[row * 4 + k] -= factor * right[column * 4 + k];
                    }
                }
            }
        }
        Self::new(right)
    }

    /// Transforms a point, dividing by the resulting `w`. `None` if `w` is zero or the result is not finite.
    pub fn apply(self, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
        let w = self.cell(3, 0) * x + self.cell(3, 1) * y + self.cell(3, 2) * z + self.cell(3, 3);
        if w == 0.0 {
            return None;
        }
        let point = [0, 1, 2].map(|row| {
            (self.cell(row, 0) * x
                + self.cell(row, 1) * y
                + self.cell(row, 2) * z
                + self.cell(row, 3))
                / w
        });
        point.iter().all(|value| value.is_finite()).then_some(point)
    }

    /// A 2D matrix from `[x, y, rotate, scale_x, scale_y, skew]`; angles in radians. `None` if not finite.
    pub fn compose(pose: [f64; 6]) -> Option<Matrix> {
        let [x, y, rotate, scale_x, scale_y, skew] = pose;
        let (sin, cos) = rotate.sin_cos();
        let shear = skew.tan();
        let a = cos * scale_x;
        let b = sin * scale_x;
        let c = (cos * shear - sin) * scale_y;
        let d = (sin * shear + cos) * scale_y;
        Self::new([
            a, c, 0.0, x, b, d, 0.0, y, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ])
    }

    /// Splits the 2D part back into `[x, y, rotate, scale_x, scale_y, skew]`. `None` if degenerate.
    pub fn pose(self) -> Option<[f64; 6]> {
        let (mut a, mut b) = (self.cell(0, 0), self.cell(1, 0));
        let (mut c, mut d) = (self.cell(0, 1), self.cell(1, 1));
        let mut scale_x = a.hypot(b);
        if scale_x == 0.0 {
            return None;
        }
        a /= scale_x;
        b /= scale_x;
        let mut shear = a * c + b * d;
        c -= a * shear;
        d -= b * shear;
        let scale_y = c.hypot(d);
        if scale_y == 0.0 {
            return None;
        }
        shear /= scale_y;
        if a * d - b * c < 0.0 {
            a = -a;
            b = -b;
            shear = -shear;
            scale_x = -scale_x;
        }
        let pose = [
            self.cell(0, 3),
            self.cell(1, 3),
            b.atan2(a),
            scale_x,
            scale_y,
            shear.atan(),
        ];
        pose.iter().all(|value| value.is_finite()).then_some(pose)
    }
}

/// Estimates pointer velocity from the latest samples.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tracker {
    times: [f64; Tracker::SAMPLES],
    points: [[f64; 2]; Tracker::SAMPLES],
    newest: usize,
    count: usize,
}

impl Tracker {
    /// Most samples kept.
    pub const SAMPLES: usize = 8;
    /// Samples older than this many milliseconds are ignored.
    pub const WINDOW_MS: f64 = 100.0;

    /// Adds a sample at `time_ms`. [`Reply::REJECTED`] if a value is not finite or the time goes backward.
    pub fn push(&mut self, time_ms: f64, point: [f64; 2]) -> Reply {
        let fresh = time_ms.is_finite() && point.iter().all(|value| value.is_finite());
        if !fresh || (self.count > 0 && time_ms < self.times[self.newest]) {
            return Reply::REJECTED;
        }
        self.newest = if self.count == 0 {
            0
        } else {
            (self.newest + 1) % Self::SAMPLES
        };
        self.times[self.newest] = time_ms;
        self.points[self.newest] = point;
        self.count = (self.count + 1).min(Self::SAMPLES);
        Reply::NONE
    }

    /// Forgets all samples.
    pub fn reset(&mut self) {
        self.count = 0;
    }

    /// The velocity in units per millisecond at `now_ms`; zero with fewer than two samples or if the newest is older than [`Tracker::WINDOW_MS`].
    pub fn velocity(&self, now_ms: f64) -> [f64; 2] {
        const STILL: [f64; 2] = [0.0, 0.0];
        if self.count < 2 || !now_ms.is_finite() {
            return STILL;
        }
        let latest = self.times[self.newest];
        if now_ms - latest > Self::WINDOW_MS {
            return STILL;
        }
        let mut weights = 0.0;
        let mut time = 0.0;
        let mut place = [0.0; 2];
        let mut used = 0;
        for age in 0..self.count {
            let index = (self.newest + Self::SAMPLES - age) % Self::SAMPLES;
            if latest - self.times[index] > Self::WINDOW_MS {
                break;
            }
            let weight = (self.count - age) as f64;
            weights += weight;
            time += weight * self.times[index];
            place[0] += weight * self.points[index][0];
            place[1] += weight * self.points[index][1];
            used += 1;
        }
        if used < 2 {
            return STILL;
        }
        let (time, place) = (time / weights, [place[0] / weights, place[1] / weights]);
        let mut spread = 0.0;
        let mut drift = [0.0; 2];
        for age in 0..used {
            let index = (self.newest + Self::SAMPLES - age) % Self::SAMPLES;
            let weight = (self.count - age) as f64;
            let offset = self.times[index] - time;
            spread += weight * offset * offset;
            drift[0] += weight * offset * (self.points[index][0] - place[0]);
            drift[1] += weight * offset * (self.points[index][1] - place[1]);
        }
        if spread <= 0.0 {
            return STILL;
        }
        let velocity = [drift[0] / spread, drift[1] / spread];
        if velocity.iter().all(|value| value.is_finite()) {
            velocity
        } else {
            STILL
        }
    }
}

/// Positions a motion may come to rest at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detents {
    /// Any position.
    Free,
    /// Positions `origin + k * step` for whole `k`.
    Grid {
        /// Distance between two positions; positive.
        step: f64,
        /// One position on the grid.
        origin: f64,
    },
}

impl Detents {
    /// Whether the settings are usable: a grid needs a finite positive `step` and a finite `origin`.
    pub fn valid(self) -> bool {
        match self {
            Detents::Free => true,
            Detents::Grid { step, origin } => step.is_finite() && step > 0.0 && origin.is_finite(),
        }
    }

    /// The rest position nearest to `at`; `at` itself if free or invalid.
    pub fn settle(self, at: f64) -> f64 {
        match self {
            Detents::Grid { step, origin } if self.valid() => {
                origin + Maths::round((at - origin) / step) * step
            }
            _ => at,
        }
    }

    /// The value in sorted `points` nearest to `at`; `None` if empty.
    pub fn nearest(points: &[f64], at: f64) -> Option<f64> {
        match Self::around(points, at) {
            (_, Some(found), _) => Some(points[found]),
            (Some(low), None, Some(high)) => Some(if at - points[low] <= points[high] - at {
                points[low]
            } else {
                points[high]
            }),
            (Some(found), None, None) | (None, None, Some(found)) => Some(points[found]),
            (None, None, None) => None,
        }
    }

    /// For sorted `points`, the indices of the last value below `at`, the value equal to `at` and the first value above `at`.
    pub fn around(points: &[f64], at: f64) -> (Option<usize>, Option<usize>, Option<usize>) {
        let below = points.partition_point(|value| *value < at);
        let above = points.partition_point(|value| *value <= at);
        (
            below.checked_sub(1),
            (below < above).then_some(below),
            (above < points.len()).then_some(above),
        )
    }
}

/// Resistance beyond the ends of a range: the shown overshoot is `factor` times the real one, up to a limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rubber {
    factor: f64,
    limit: f64,
}

impl Default for Rubber {
    fn default() -> Self {
        Rubber {
            factor: 0.2,
            limit: 160.0,
        }
    }
}

impl Rubber {
    /// No stretch at all.
    pub const HARD: Rubber = Rubber {
        factor: 0.0,
        limit: 0.0,
    };
    /// Largest accepted limit.
    pub const WIDEST: f64 = 1e6;

    /// The spring that pulls a stretched value back.
    pub fn recoil() -> Spring {
        Spring::tuned(0.0, 450.0).unwrap_or_default()
    }

    /// Resistance with `factor` in `0..=1` and a stretch `limit` in `0..=`[`Rubber::WIDEST`]. `None` if out of range.
    pub fn new(factor: f64, limit: f64) -> Option<Rubber> {
        ((0.0..=1.0).contains(&factor) && (0.0..=Self::WIDEST).contains(&limit))
            .then_some(Rubber { factor, limit })
    }

    /// The fraction of overshoot shown.
    pub fn factor(self) -> f64 {
        self.factor
    }

    /// The largest stretch shown; zero if the factor is zero.
    pub fn reach(self) -> f64 {
        if self.factor > 0.0 { self.limit } else { 0.0 }
    }

    fn give(self, over: f64) -> f64 {
        (over * self.factor).min(self.reach())
    }

    fn take(self, shown: f64) -> f64 {
        if self.factor > 0.0 {
            shown.min(self.limit) / self.factor
        } else {
            0.0
        }
    }

    /// The shown position for `at` against the range `low..=high`.
    pub fn stretch(self, at: f64, low: f64, high: f64) -> f64 {
        if at > high {
            high + self.give(at - high)
        } else if at < low {
            low - self.give(low - at)
        } else {
            at
        }
    }

    /// The real position for a shown position; the inverse of [`Rubber::stretch`].
    pub fn relax(self, shown: f64, low: f64, high: f64) -> f64 {
        if shown > high {
            high + self.take(shown - high)
        } else if shown < low {
            low - self.take(low - shown)
        } else {
            shown
        }
    }
}

/// What a lane holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One number.
    Scalar,
    /// One angle.
    Angle,
    /// A vector of the given number of channels, at most [`Lanes::WIDTH`].
    Vector(u8),
}

impl Kind {
    /// The number of channels.
    pub const fn width(self) -> usize {
        match self {
            Kind::Scalar | Kind::Angle => 1,
            Kind::Vector(width) => width as usize,
        }
    }

    const fn valid(self) -> bool {
        let width = self.width();
        width >= 1 && width <= Lanes::WIDTH
    }
}

/// An operation on the lanes, the output channels the host reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneCommand<'a> {
    /// Creates a lane for `target` and `property` of the given kind with a start value; the reply carries the new handle.
    Add {
        /// Host id of the animated element.
        target: u32,
        /// Host id of the animated property.
        property: u32,
        /// Shape of the value: scalar, vector, color or matrix.
        kind: Kind,
        /// Start values; unused channels stay 0.
        start: [f64; 4],
    },
    /// Writes a value to a lane.
    Set(Handle, [f64; 4]),
    /// Removes a lane.
    Remove(Handle),
    /// Removes several lanes.
    RemoveMany(&'a [Handle]),
    /// Sets the decimals (at most [`Lanes::PRECISION_MOST`]) used to judge whether a value changed; `None` compares exactly.
    Precision(Option<u8>),
}

impl LaneCommand<'_> {
    /// The stable command name `lane.verb`.
    pub fn name(&self) -> &'static str {
        match self {
            LaneCommand::Add { .. } => "lane.add",
            LaneCommand::Set(..) => "lane.set",
            LaneCommand::Remove(_) => "lane.remove",
            LaneCommand::RemoveMany(_) => "lane.remove_many",
            LaneCommand::Precision(_) => "lane.precision",
        }
    }

    pub(crate) fn finite(&self) -> bool {
        match self {
            LaneCommand::Add { start, .. } | LaneCommand::Set(_, start) => {
                start.iter().all(|value| value.is_finite())
            }
            LaneCommand::Precision(decimals) => {
                decimals.is_none_or(|decimals| decimals <= Lanes::PRECISION_MOST)
            }
            LaneCommand::Remove(_) | LaneCommand::RemoveMany(_) => true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Lane {
    target: u32,
    property: u32,
    kind: Kind,
    epoch: u64,
}

/// The output channels: values in one flat array, [`Lanes::WIDTH`] numbers per lane, plus the lanes that changed.
#[derive(Debug)]
pub struct Lanes {
    lanes: Slots<Lane>,
    values: Vec<f64>,
    changed: Vec<u32>,
    reported: usize,
    epoch: u64,
    precision: Option<i32>,
}

impl Lanes {
    /// Most lanes alive at once.
    pub const LIMIT: usize = 1_048_576;
    /// Numbers reserved per lane.
    pub const WIDTH: usize = 4;
    /// Largest decimals accepted as precision.
    pub const PRECISION_MOST: u8 = 15;

    pub(crate) const fn new() -> Self {
        Self {
            lanes: Slots::new(Self::LIMIT),
            values: Vec::new(),
            changed: Vec::new(),
            reported: 0,
            epoch: 1,
            precision: None,
        }
    }

    pub(crate) fn dispatch(&mut self, command: LaneCommand<'_>) -> Reply {
        match command {
            LaneCommand::Add {
                target,
                property,
                kind,
                start,
            } => {
                if !kind.valid() {
                    return Reply::REJECTED;
                }
                let lane = Lane {
                    target,
                    property,
                    kind,
                    epoch: 0,
                };
                let Some(handle) = self.lanes.insert(lane) else {
                    return Reply::REJECTED;
                };
                let end = self.lanes.span() * Self::WIDTH;
                if self.values.len() < end {
                    self.values.resize(end, 0.0);
                }
                let index = handle.index() as usize;
                self.store(index, start, true);
                Reply::created(handle.raw())
            }
            LaneCommand::Set(handle, value) => match self.lanes.slot(handle) {
                Some(index) => {
                    self.store(index, value, false);
                    Reply::NONE
                }
                None => Reply::UNKNOWN,
            },
            LaneCommand::Precision(decimals) => {
                let precision = decimals.map(i32::from);
                if precision != self.precision {
                    self.precision = precision;
                    for index in 0..self.lanes.span() {
                        if let Some(lane) = self.lanes.at_mut(index) {
                            Self::note(lane, self.epoch, &mut self.changed, index, true);
                        }
                    }
                }
                Reply::NONE
            }
            LaneCommand::Remove(handle) => match self.lanes.remove(handle) {
                Some(lane) => {
                    if lane.epoch + 1 >= self.epoch {
                        let index = handle.index();
                        Self::unlist(&mut self.changed, &mut self.reported, |entry| {
                            entry == index
                        });
                    }
                    Reply::NONE
                }
                None => Reply::UNKNOWN,
            },
            LaneCommand::RemoveMany(handles) => {
                let mut unknown = false;
                let mut listed = false;
                for handle in handles {
                    match self.lanes.remove(*handle) {
                        Some(lane) => listed |= lane.epoch + 1 >= self.epoch,
                        None => unknown = true,
                    }
                }
                if listed {
                    let lanes = &self.lanes;
                    Self::unlist(&mut self.changed, &mut self.reported, |entry| {
                        lanes.peek(entry as usize).is_none()
                    });
                }
                if unknown { Reply::UNKNOWN } else { Reply::NONE }
            }
        }
    }

    pub(crate) fn store(&mut self, index: usize, value: [f64; 4], fresh: bool) {
        let Some(lane) = self.lanes.at_mut(index) else {
            return;
        };
        let width = lane.kind.width();
        let place = &mut self.values[index * Self::WIDTH..(index + 1) * Self::WIDTH];
        let precision = self.precision;
        let mut differs = fresh;
        for (slot, next) in place.iter_mut().zip(value).take(width) {
            if slot.to_bits() != next.to_bits() {
                differs |= Self::visible(precision, *slot, next);
                *slot = next;
            }
        }
        if fresh {
            place[width..].fill(0.0);
        }
        Self::note(lane, self.epoch, &mut self.changed, index, differs);
    }

    pub(crate) fn read(&self, handle: Handle, channel: usize) -> Option<f64> {
        let index = self.lanes.slot(handle)?;
        let lane = self.lanes.get(handle)?;
        (channel < lane.kind.width()).then(|| self.values[index * Self::WIDTH + channel])
    }

    pub(crate) fn put(&mut self, handle: Handle, channel: usize, value: f64) {
        let Some(index) = self.lanes.slot(handle).filter(|_| value.is_finite()) else {
            return;
        };
        let Some(lane) = self
            .lanes
            .at_mut(index)
            .filter(|lane| channel < lane.kind.width())
        else {
            return;
        };
        let Some(slot) = self.values.get_mut(index * Self::WIDTH + channel) else {
            return;
        };
        if slot.to_bits() == value.to_bits() {
            return;
        }
        let differs = Self::visible(self.precision, *slot, value);
        *slot = value;
        Self::note(lane, self.epoch, &mut self.changed, index, differs);
    }

    fn visible(precision: Option<i32>, old: f64, new: f64) -> bool {
        precision.is_none_or(|decimals| Maths::fixed(old, decimals) != Maths::fixed(new, decimals))
    }

    fn note(lane: &mut Lane, epoch: u64, changed: &mut Vec<u32>, index: usize, differs: bool) {
        if differs && lane.epoch != epoch {
            lane.epoch = epoch;
            changed.push(index as u32);
        }
    }

    fn unlist(changed: &mut Vec<u32>, reported: &mut usize, gone: impl Fn(u32) -> bool) {
        let shown = *reported;
        let mut position = 0;
        let mut dropped = 0;
        changed.retain(|entry| {
            let keep = !gone(*entry);
            if !keep && position < shown {
                dropped += 1;
            }
            position += 1;
            keep
        });
        *reported -= dropped;
    }

    pub(crate) fn begin_frame(&mut self) {
        if self.reported > 0 {
            self.changed.drain(..self.reported);
            self.reported = 0;
        }
    }

    pub(crate) fn end_frame(&mut self) {
        self.reported = self.changed.len();
        self.epoch += 1;
    }

    /// All values, [`Lanes::WIDTH`] per slot; the slot is [`Handle::index`].
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Slots of the lanes whose visible value changed in the current frame.
    pub fn changed(&self) -> &[u32] {
        &self.changed
    }

    /// The number of lanes.
    pub fn len(&self) -> usize {
        self.lanes.len()
    }

    /// Whether there are no lanes.
    pub fn is_empty(&self) -> bool {
        self.lanes.len() == 0
    }

    /// The four values of a lane; `None` for an unknown handle.
    pub fn value(&self, handle: Handle) -> Option<[f64; 4]> {
        let index = self.lanes.slot(handle)?;
        let mut value = [0.0; 4];
        value.copy_from_slice(&self.values[index * Self::WIDTH..(index + 1) * Self::WIDTH]);
        Some(value)
    }

    /// The kind of a lane; `None` for an unknown handle.
    pub fn kind(&self, handle: Handle) -> Option<Kind> {
        self.lanes.get(handle).map(|lane| lane.kind)
    }

    /// The `(target, property)` a lane was created for; `None` for an unknown handle.
    pub fn owner(&self, handle: Handle) -> Option<(u32, u32)> {
        self.lanes
            .get(handle)
            .map(|lane| (lane.target, lane.property))
    }
}

/// One recorded command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceEntry {
    /// The command name.
    pub name: &'static str,
    /// What the command replied.
    pub reply: Reply,
    /// The world clock when it ran.
    pub time: Ticks,
}

/// A ring of the most recent commands with replies and times.
#[derive(Debug, Default)]
pub struct Trace {
    entries: Vec<TraceEntry>,
    next: usize,
    capacity: usize,
}

impl Trace {
    /// Most entries the ring holds.
    pub const LIMIT: usize = 4096;

    pub(crate) fn set(&mut self, capacity: usize) -> Reply {
        if capacity > Self::LIMIT {
            return Reply::REJECTED;
        }
        self.entries = Vec::with_capacity(capacity);
        self.next = 0;
        self.capacity = capacity;
        Reply::NONE
    }

    pub(crate) fn active(&self) -> bool {
        self.capacity > 0
    }

    pub(crate) fn record(&mut self, entry: TraceEntry) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() < self.capacity {
            self.entries.push(entry);
        } else {
            self.entries[self.next] = entry;
        }
        self.next = (self.next + 1) % self.capacity;
    }

    /// The recorded entries from oldest to newest.
    pub fn entries(&self) -> impl Iterator<Item = &TraceEntry> {
        let split = if self.entries.len() < self.capacity {
            0
        } else {
            self.next
        };
        let (older, newer) = self.entries.split_at(split);
        newer.iter().chain(older)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn empty_reply_is_not_contained_in_others() {
        assert!(!Reply::PREVENT.contains(Reply::NONE));
        assert!(!Reply::NONE.contains(Reply::NONE));
        assert!(Reply::PREVENT.with(Reply::STOP).contains(Reply::STOP));
    }

    #[test]
    fn text_and_number_utilities_match_the_reference() {
        let pads = [
            (2.5, 0),
            (0.125, 2),
            (1.005, 2),
            (-0.5, 0),
            (-0.001, 2),
            (-0.0, 2),
            (123.456, 1),
            (1e21, 2),
            (f64::NAN, 1),
            (f64::INFINITY, 0),
            (0.000001, 8),
            (5e-7, 3),
            (1.45, 1),
            (8.345, 2),
            (1234.5678, 10),
            (0.1 + 0.2, 20),
        ];
        let expected = [
            "3",
            "0.13",
            "1.00",
            "-1",
            "-0.00",
            "0.00",
            "123.5",
            "1e+21",
            "NaN",
            "Infinity",
            "0.00000100",
            "0.000",
            "1.4",
            "8.35",
            "1234.5678000000",
            "0.30000000000000004441",
        ];
        for ((value, decimals), want) in pads.into_iter().zip(expected) {
            assert_eq!(
                Text::round_pad(value, decimals).as_deref(),
                Some(want),
                "{value} {decimals}"
            );
        }
        assert_eq!(Text::round_pad(1.0, 101), None);
        let numbers = [
            0.1,
            1e21,
            1.5e300,
            1e-7,
            0.000001,
            123456789012345680000.0,
            -0.0,
            -2.5e-9,
            1.0 / 3.0,
        ];
        let written = [
            "0.1",
            "1e+21",
            "1.5e+300",
            "1e-7",
            "0.000001",
            "123456789012345680000",
            "0",
            "-2.5e-9",
            "0.3333333333333333",
        ];
        for (value, want) in numbers.into_iter().zip(written) {
            assert_eq!(Text::number(value), want);
        }
        assert_eq!(Text::pad_start("7", 3, "0"), Some("007".into()));
        assert_eq!(Text::pad_start("abc", 8, "xy"), Some("xyxyxabc".into()));
        assert_eq!(Text::pad_start("long", 2, "0"), Some("long".into()));
        assert_eq!(Text::pad_start("x", 4, ""), Some("x".into()));
        assert_eq!(Text::pad_end("7", 3, "0"), Some("700".into()));
        assert_eq!(Text::pad_end("abc", 8, "xy"), Some("abcxyxyx".into()));
        assert_eq!(Text::pad_start("a", usize::MAX, "x"), None);
        assert_eq!(Text::pad_end("a", Text::PAD_MOST + 1, "x"), None);
        assert_eq!(
            Text::pad_end("a", Text::PAD_MOST, "x").map(|text| text.len()),
            Some(Text::PAD_MOST)
        );
        assert_eq!(Maths::wrap(370.0, 0.0, 360.0), 10.0);
        assert_eq!(Maths::wrap(-30.0, 0.0, 360.0), 330.0);
        assert_eq!(Maths::wrap(5.5, 1.0, 3.0), 1.5);
        assert_eq!(Maths::map_range(5.0, 0.0, 10.0, 100.0, 200.0), 150.0);
        assert_eq!(Maths::map_range(-2.0, 0.0, 4.0, 1.0, -1.0), 2.0);
        assert_eq!(Maths::snap(17.0, 5.0), 15.0);
        assert_eq!(Maths::snap(-17.5, 5.0), -15.0);
        assert_eq!(Maths::snap(3.3, 0.0), 3.3);
        assert_eq!(Maths::snap(0.35, 0.1), 0.30000000000000004);
    }

    #[test]
    fn a_throttle_ticks_like_the_reference_on_every_display() {
        let count = |fps: f64, display: f64, jitter: f64| {
            let mut throttle = Throttle::every(1000.0 / fps);
            let period = 1000.0 / display;
            let mut ticks = 0;
            for frame in 0..600 {
                let wobble = if frame % 2 == 0 { jitter } else { -jitter };
                let time = f64::from(frame) * period + wobble;
                ticks += usize::from(throttle.due(time, period));
            }
            ticks
        };
        assert_eq!(count(30.0, 60.0, 0.0), 300);
        assert_eq!(count(30.0, 60.0, 1.5), 300);
        assert_eq!(count(60.0, 60.0, 1.5), 600);
        assert_eq!(count(60.0, 50.0, 0.0), 600);
        assert_eq!(count(24.0, 60.0, 0.0), 241);
        assert_eq!(count(60.0, 120.0, 0.5), 300);
        let mut free = Throttle::every(0.0);
        assert!((0..10).all(|frame| free.due(f64::from(frame), 1.0)));
        let mut back = Throttle::every(100.0);
        assert!(back.due(1000.0, 16.0));
        assert!(back.due(10.0, 16.0), "rückläufige Uhr setzt neu an");
    }

    #[test]
    fn a_spring_keeps_its_span_bit_for_bit() {
        let springs = [
            Spring::default(),
            Spring::new(1.0, 100.0, 20.0, 0.0).expect("kritisch"),
            Spring::new(1.0, 100.0, 40.0, 3.0).expect("überdämpft"),
            Spring::new(2.5, 300.0, 1.0, -7.0).expect("schwingend"),
            Spring::tuned(0.3, 600.0).expect("gestimmt"),
        ];
        for spring in springs {
            assert_eq!(
                spring.span().to_bits(),
                spring
                    .settle(-1.0, spring.velocity(), Spring::REST)
                    .to_bits(),
                "{spring:?}"
            );
        }
    }

    #[test]
    fn broken_easings_fall_back_to_linear() {
        for easing in [
            Easing::Power(Shape::Out, f64::NAN),
            Easing::Power(Shape::InOut, -1.0),
            Easing::Back(Shape::In, f64::INFINITY),
            Easing::Elastic(Shape::Out, f64::NAN, 0.3),
            Easing::ExpoScale(0.0),
        ] {
            for t in [0.0, 0.25, 0.5, 1.0] {
                assert_eq!(easing.apply(t), t, "{easing:?} {t}");
            }
        }
    }

    #[test]
    fn rounding_survives_extreme_decimals() {
        assert_eq!(Maths::fixed(1.234, 2), 1.23);
        assert_eq!(Maths::fixed(1.5, 400), 1.5);
        assert_eq!(Maths::fixed(1.5, 309), 1.5);
        assert_eq!(Maths::fixed(1e10, 305), 1e10);
        assert_eq!(Maths::fixed(1.5, -400), 0.0);
        assert_eq!(Maths::fixed(-7.0, i32::MIN), 0.0);
        let mut random = Random::seeded(3.0);
        for decimals in [-400, -309, 0, 9, 309, 400, i32::MAX] {
            let value = random.draw(2.0, 5.0, decimals);
            assert!(value.is_finite(), "{decimals}: {value}");
        }
    }

    #[test]
    fn maths_matches_lenis_semantics() {
        assert_eq!(Maths::clamp(0.0, 150.0, 100.0), 100.0);
        assert_eq!(Maths::clamp(0.0, 50.0, -10.0), 0.0);
        assert_eq!(Maths::modulo(-30.0, 100.0), 70.0);
        assert_eq!(Maths::sign(0.0), 0.0);
        assert_eq!(Maths::sign(-3.0), -1.0);
        assert_eq!(Maths::round(-2.5), -2.0);
        assert_eq!(Maths::round(2.5), 3.0);
        assert_eq!(Maths::round(0.499_999_999_999_999_94), 0.0);
        assert!((Maths::damp(0.0, 100.0, 6.0, 1.0 / 60.0) - 9.516258196404048).abs() < 1e-12);
    }

    struct Run;

    impl Run {
        fn trace(mut animate: Animate, to: f64, step: f64) -> Vec<f64> {
            animate.start(0.0, to, Motion::damped(0.1));
            let mut seen = vec![0.0];
            while let Some(next) = animate.advance(step) {
                seen.push(next.value);
                assert!(seen.len() < 100_000);
            }
            seen
        }

        fn pause(seen: &[f64], step: f64) -> f64 {
            let moves: Vec<usize> = (1..seen.len())
                .filter(|&at| Maths::round(seen[at]) != Maths::round(seen[at - 1]))
                .collect();
            let widest = moves.windows(2).map(|pair| pair[1] - pair[0]).max();
            widest.unwrap_or(0) as f64 * step
        }
    }

    struct Metronome {
        random: Random,
        pace: Pace,
        ideal: f64,
        raw: f64,
        steady: f64,
    }

    impl Metronome {
        const PERIOD: f64 = 1000.0 / 120.0;
        const JITTER: f64 = 0.5;

        fn new(seed: f64) -> Self {
            let mut pace = Pace::new();
            Self {
                random: Random::seeded(seed),
                steady: pace.steady(1000.0),
                pace,
                ideal: 1000.0,
                raw: 1000.0,
            }
        }

        fn wobble(&mut self) -> f64 {
            (self.random.unit() * 2.0 - 1.0) * Self::JITTER
        }

        fn after(&mut self, gap: f64) -> f64 {
            self.ideal += gap;
            self.raw = self.raw.max(self.ideal + self.wobble());
            let before = self.steady;
            self.steady = self.pace.steady(self.raw);
            self.steady - before
        }

        fn beat(&mut self, period: f64) -> f64 {
            self.after(period)
        }
    }

    #[test]
    fn pace_turns_jittered_frame_times_into_even_steps() {
        let mut metronome = Metronome::new(7.0);
        let mut widest = 0.0f64;
        let mut furthest = 0.0f64;
        for frame in 0..1200 {
            let step = metronome.beat(Metronome::PERIOD);
            assert!(step > 0.0, "Bild {frame}: Zeit läuft nicht vorwärts");
            if frame >= 120 {
                widest = widest.max((step - Metronome::PERIOD).abs());
            }
            furthest = furthest.max((metronome.steady - metronome.raw).abs());
        }
        assert!(widest < 0.15, "Schritt schwankt um {widest} ms");
        assert!(furthest < 3.0, "geglättete Zeit läuft {furthest} ms weg");
        assert!((metronome.pace.period() - Metronome::PERIOD).abs() < 0.1);
    }

    #[test]
    fn pace_counts_a_dropped_frame_as_two_beats() {
        let mut metronome = Metronome::new(3.0);
        for _ in 0..240 {
            metronome.beat(Metronome::PERIOD);
        }
        let step = metronome.beat(2.0 * Metronome::PERIOD);
        assert!((step - 2.0 * Metronome::PERIOD).abs() < 0.3, "{step}");
        let next = metronome.beat(Metronome::PERIOD);
        assert!((next - Metronome::PERIOD).abs() < 0.15, "{next}");
    }

    #[test]
    fn pace_resumes_after_a_rest_at_the_given_time() {
        let mut metronome = Metronome::new(5.0);
        for _ in 0..240 {
            metronome.beat(Metronome::PERIOD);
        }
        let period = metronome.pace.period();
        metronome.after(700.0);
        assert_eq!(metronome.steady, metronome.raw);
        assert_eq!(metronome.pace.period(), period);
        for _ in 0..30 {
            let step = metronome.beat(Metronome::PERIOD);
            assert!((step - Metronome::PERIOD).abs() < 0.15, "{step}");
        }
    }

    #[test]
    fn pace_follows_a_new_refresh_rate() {
        let slow = 1000.0 / 60.0;
        let mut metronome = Metronome::new(11.0);
        for _ in 0..240 {
            metronome.beat(slow);
        }
        assert!((metronome.pace.period() - slow).abs() < 0.2);
        for _ in 0..120 {
            metronome.beat(Metronome::PERIOD);
        }
        assert!((metronome.pace.period() - Metronome::PERIOD).abs() < 0.2);
        let step = metronome.beat(Metronome::PERIOD);
        assert!((step - Metronome::PERIOD).abs() < 0.2, "{step}");
    }

    #[test]
    fn pace_never_runs_backwards_and_stays_finite() {
        for seed in 1..40 {
            let mut metronome = Metronome::new(f64::from(seed));
            for frame in 0..2000 {
                let gap = match frame % 7 {
                    0 => metronome.random.unit() * 0.5 + 2.0,
                    1 => metronome.random.unit() * 400.0 + 2.0,
                    _ => metronome.random.unit() * 30.0 + 2.0,
                };
                let step = metronome.after(gap);
                assert!(
                    step > 0.0 && step.is_finite(),
                    "Saat {seed}, Bild {frame}: {step}"
                );
            }
        }
        let mut pace = Pace::new();
        let mut time = 0.0;
        let mut last = pace.steady(time);
        for frame in 0..4000 {
            time += if frame % 3 == 0 { 1e-3 } else { 8.3 };
            let steady = pace.steady(time);
            assert!(steady > last, "Bild {frame}: {steady} nach {last}");
            last = steady;
        }
        let mut pace = Pace::new();
        assert_eq!(pace.steady(50.0), 50.0);
        assert_eq!(pace.steady(20.0), 20.0);
        assert_eq!(pace.steady(20.0), 20.0);
        let mut pace = Pace::new();
        let mut random = Random::seeded(7.0);
        let mut raw = 0.0;
        let mut last = pace.steady(raw);
        for frame in 0..600 {
            raw += 1000.0 / 60.0 + (random.unit() - 0.5) * 8.0;
            let repeats = if frame % 5 == 0 { 2 } else { 1 };
            for _ in 0..repeats {
                let steady = pace.steady(raw);
                assert!(steady >= last, "Bild {frame}: {steady} nach {last}");
                last = steady;
            }
        }
    }

    #[test]
    fn a_brake_of_nothing_changes_no_bit() {
        for rest in [0.0, -3.0, f64::NAN, f64::INFINITY] {
            let off = Run::trace(Animate::default().braking(rest), 100.0, 1.0 / 120.0);
            let plain = Run::trace(Animate::default(), 100.0, 1.0 / 120.0);
            assert_eq!(off, plain, "{rest}");
        }
    }

    #[test]
    fn the_pixel_floor_keeps_its_own_tail() {
        for pixel in [1.0 / 3.0, 0.5, 1.0] {
            let braked = Animate::with_pixel(pixel).braking(8.0);
            let seen = Run::trace(braked, 100.0, 1.0 / 120.0);
            assert_eq!(
                seen,
                Run::trace(Animate::with_pixel(pixel), 100.0, 1.0 / 120.0),
                "{pixel}"
            );
        }
    }

    #[test]
    fn braking_stops_in_finite_time_with_falling_steps() {
        for (hertz, to) in [(60.0, 100.0), (120.0, -100.0), (144.0, 33.5), (120.0, 3.0)] {
            let step = 1.0 / hertz;
            let seen = Run::trace(Animate::default().braking(8.0), to, step);
            assert_eq!(seen.last(), Some(&to));
            let start = f64::min(to.abs(), 8.0);
            let halt = (to.abs() / start).ln() / 6.0 + 2.0 / 6.0;
            assert_eq!(seen.len() - 1, (halt / step - 1e-9).ceil() as usize, "{to}");
            let steps: Vec<f64> = seen
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .collect();
            assert!(
                steps.windows(2).all(|pair| pair[1] <= pair[0] + 1e-12),
                "{hertz} Hz, {to}"
            );
        }
    }

    #[test]
    fn braking_beats_the_lerp_tail_on_the_pixel_grid() {
        let step = 1.0 / 120.0;
        let plain = Run::trace(Animate::default(), 100.0, step);
        let braked = Run::trace(Animate::default().braking(8.0), 100.0, step);
        assert!(Run::pause(&plain, step) > 0.18);
        assert!(Run::pause(&braked, step) < 0.06);
        assert!(braked.len() * 3 < plain.len() * 2);
        let lead = braked
            .iter()
            .zip(&plain)
            .map(|(fast, slow)| fast - slow)
            .fold(0.0, f64::max);
        assert!(lead < 1.3, "{lead}");
    }

    #[test]
    fn braking_is_the_same_on_every_raster_and_keeps_the_speed() {
        let at = |parts: &[f64]| {
            let mut animate = Animate::default().braking(8.0);
            animate.start(0.0, 100.0, Motion::damped(0.1));
            for part in parts {
                animate.advance(*part);
            }
            (animate.value(), animate.velocity())
        };
        let whole = at(&[0.6]);
        for parts in [vec![0.01; 60], vec![0.2, 0.0, 0.25, 0.15], vec![0.005; 120]] {
            let split = at(&parts);
            assert!((split.0 - whole.0).abs() < 1e-9, "{split:?} {whole:?}");
            assert!((split.1 - whole.1).abs() < 1e-6, "{split:?} {whole:?}");
        }
        let takeover = (100.0f64 / 8.0).ln() / 6.0;
        let before = at(&[takeover - 1e-7]);
        let after = at(&[takeover + 1e-7]);
        assert!((before.1 - 48.0).abs() < 1e-3, "{before:?}");
        assert!((after.1 - 48.0).abs() < 1e-3, "{after:?}");
        let inside = at(&[takeover + 0.1]);
        let probe = at(&[takeover + 0.100_001]);
        assert!(((probe.0 - inside.0) / 1e-6 - inside.1).abs() < 1e-2);
    }

    #[test]
    fn a_new_target_restarts_the_brake() {
        let mut animate = Animate::default().braking(8.0);
        animate.start(0.0, 5.0, Motion::damped(0.1));
        animate.advance(0.1);
        let value = animate.value();
        animate.retarget(value, 500.0);
        assert_eq!(animate.velocity(), 6.0 * (500.0 - value));
        let step = animate.advance(0.01).expect("läuft");
        assert_eq!(step.value, Maths::damp(value, 500.0, 6.0, 0.01));
        for wild in [f64::NAN, f64::INFINITY, 1e308, -1.0] {
            let mut animate = Animate::default().braking(1e308);
            animate.start(-1e308, 1e308, Motion::damped(0.1));
            for _ in 0..4 {
                if let Some(step) = animate.advance(wild) {
                    assert!(step.value.is_finite(), "{wild}");
                }
            }
            assert!(
                animate.velocity().is_finite() || animate.is_running(),
                "{wild}"
            );
        }
    }

    #[test]
    fn animate_lerp_snaps_within_epsilon() {
        let mut animate = Animate::default();
        animate.start(0.0, 100.0, Motion::damped(0.1));
        let mut last = None;
        while let Some(step) = animate.advance(1.0 / 60.0) {
            last = Some(step);
        }
        assert_eq!(
            last,
            Some(Step {
                value: 100.0,
                completed: true
            })
        );
    }

    #[test]
    fn animate_lerp_completes_when_precision_stalls() {
        let from = 783_710_065_200_388.5;
        let mut animate = Animate::default();
        animate.start(from, from + 0.125, Motion::damped(0.9));
        let completed = (0..100).any(|_| {
            animate
                .advance(1.0 / 60.0)
                .is_some_and(|step| step.completed)
        });
        assert!(completed);
        assert_eq!(animate.value(), from + 0.125);
    }

    #[test]
    fn animate_timed_completes_at_duration() {
        let mut animate = Animate::default();
        animate.start(0.0, 50.0, Motion::timed(0.5, Easing::Linear));
        assert_eq!(
            animate.advance(0.25),
            Some(Step {
                value: 25.0,
                completed: false
            })
        );
        assert_eq!(
            animate.advance(0.25),
            Some(Step {
                value: 50.0,
                completed: true
            })
        );
    }

    #[test]
    fn animate_without_motion_jumps() {
        let mut animate = Animate::default();
        animate.start(0.0, 50.0, Motion::damped(0.0));
        assert_eq!(
            animate.advance(0.0),
            Some(Step {
                value: 50.0,
                completed: true
            })
        );
    }

    #[test]
    fn ticks_reject_non_finite_and_huge_times() {
        assert_eq!(Ticks::from_ms(1.5).map(Ticks::nanos), Some(1_500_000));
        assert_eq!(Ticks::from_ms(-2.0).map(Ticks::nanos), Some(-2_000_000));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e10, -1e10] {
            assert_eq!(Ticks::from_ms(bad), None, "{bad}");
        }
        let edge = Ticks::from_nanos(Ticks::LIMIT_NS);
        assert_eq!(edge.plus(edge).nanos(), Ticks::LIMIT_NS);
        assert_eq!(
            Ticks::ZERO.minus(edge).minus(edge).nanos(),
            -Ticks::LIMIT_NS
        );
        assert_eq!(Ticks::from_nanos(i64::MIN).nanos(), -Ticks::LIMIT_NS);
        assert_eq!(Ticks::from_ms(0.25).map(Ticks::ms), Some(0.25));
    }

    #[test]
    fn slots_shrink_after_mass_removal_and_keep_old_handles_stale() {
        let mut slots = Slots::new(100);
        let handles: Vec<Handle> = (0..50).map(|n| slots.insert(n).expect("Platz")).collect();
        let kept = handles[3];
        for handle in handles.iter().rev() {
            if *handle != kept {
                slots.remove(*handle);
            }
        }
        assert_eq!(slots.span(), 4);
        assert_eq!(slots.get(kept), Some(&3));
        slots.remove(kept);
        assert_eq!(slots.span(), 0);
        let fresh: Vec<Handle> = (0..50)
            .map(|n| slots.insert(100 + n).expect("Platz"))
            .collect();
        for (old, new) in handles.iter().zip(&fresh) {
            assert_eq!(slots.get(*old), None, "{old:?}");
            assert!(slots.get(*new).is_some());
        }
        assert_eq!(slots.span(), 50);
        assert_eq!(slots.len(), 50);
        let mut seen: Vec<u32> = fresh.iter().map(|handle| handle.index()).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 50);
    }

    #[test]
    fn slots_reject_stale_handles_and_respect_the_limit() {
        let mut slots = Slots::new(2);
        let first = slots.insert('a').expect("frei");
        let second = slots.insert('b').expect("frei");
        assert_eq!(slots.insert('c'), None);
        assert_eq!(slots.remove(first), Some('a'));
        assert_eq!(slots.remove(first), None);
        let third = slots.insert('c').expect("Platz wieder frei");
        assert_eq!(third.index(), first.index());
        assert_ne!(third, first);
        assert_eq!(slots.get(first), None);
        assert_eq!(slots.get(third), Some(&'c'));
        assert_eq!(slots.get(second), Some(&'b'));
        assert_eq!(slots.get(Handle::from_raw(0)), None);
        assert_eq!(slots.get(Handle::from_raw(u64::MAX)), None);
        assert_eq!(slots.len(), 2);
    }

    #[test]
    fn a_spill_keeps_the_newest_and_counts_the_rest_once() {
        let mut spill = Spill::default();
        let mut items: Vec<usize> = (0..Spill::LIMIT + 5).collect();
        spill.trim(&mut items);
        assert_eq!(items.len(), Spill::LIMIT);
        assert_eq!(items.first(), Some(&5), "das Älteste fällt weg");
        assert_eq!(items.last(), Some(&(Spill::LIMIT + 4)));
        spill.trim(&mut items);
        assert_eq!(spill.take(), Some(5));
        assert_eq!(spill.take(), None);
    }

    #[test]
    fn a_slot_with_a_full_generation_is_never_handed_out_again() {
        let mut slots = Slots::new(4);
        let first = slots.insert('a').expect("frei");
        let keep = slots.insert('k').expect("frei");
        slots.generations[first.index() as usize] = u32::MAX - 1;
        assert_eq!(slots.get(first), None);
        let first = Handle::new(first.index(), u32::MAX - 1);
        assert_eq!(slots.remove(first), Some('a'));
        let last = slots.insert('b').expect("frei");
        assert_eq!(last.index(), first.index());
        assert_eq!(slots.remove(last), Some('b'));
        let next = slots.insert('c').expect("frei");
        assert_ne!(next.index(), first.index(), "stillgelegt");
        for stale in [first, last] {
            assert_eq!(slots.get(stale), None);
        }
        assert_eq!(slots.get(keep), Some(&'k'));

        let mut slots = Slots::new(4);
        let tail = slots.insert('a').expect("frei");
        slots.generations[0] = u32::MAX;
        let tail = Handle::new(tail.index(), u32::MAX);
        assert_eq!(slots.remove(tail), Some('a'));
        assert_eq!(slots.span(), 0, "Ende geschrumpft");
        let again = slots.insert('b').expect("frei");
        assert_eq!(again.index(), 1, "stillgelegter Platz am Ende übersprungen");
        assert_eq!(slots.get(tail), None);
    }

    #[test]
    fn removing_many_lanes_equals_removing_them_one_by_one() {
        let build = || {
            let mut lanes = Lanes::new();
            let handles: Vec<Handle> = (0..400)
                .map(|n| {
                    lanes
                        .dispatch(LaneCommand::Add {
                            target: n,
                            property: 1,
                            kind: Kind::Scalar,
                            start: [0.0; 4],
                        })
                        .handle()
                        .expect("Kennung")
                })
                .collect();
            lanes.end_frame();
            lanes.begin_frame();
            for handle in handles.iter().step_by(3) {
                lanes.dispatch(LaneCommand::Set(*handle, [1.0, 0.0, 0.0, 0.0]));
            }
            lanes.end_frame();
            for handle in handles.iter().step_by(5) {
                lanes.dispatch(LaneCommand::Set(*handle, [2.0, 0.0, 0.0, 0.0]));
            }
            (lanes, handles)
        };
        let (mut one, handles) = build();
        let (mut many, _) = build();
        let doomed: Vec<Handle> = handles.iter().copied().step_by(2).collect();
        for handle in &doomed {
            assert_eq!(one.dispatch(LaneCommand::Remove(*handle)), Reply::NONE);
        }
        assert_eq!(many.dispatch(LaneCommand::RemoveMany(&doomed)), Reply::NONE);
        assert_eq!(one.changed(), many.changed());
        assert_eq!(one.len(), many.len());
        for lanes in [&mut one, &mut many] {
            lanes.begin_frame();
        }
        assert_eq!(
            one.changed(),
            many.changed(),
            "gemeldeter Teil gleich gezählt"
        );
        assert_eq!(
            many.dispatch(LaneCommand::RemoveMany(&[handles[1], doomed[0]])),
            Reply::UNKNOWN
        );
        assert_eq!(many.value(handles[1]), None, "bekannte trotzdem entfernt");
        assert_eq!(LaneCommand::RemoveMany(&[]).name(), "lane.remove_many");
    }

    #[test]
    fn lanes_refilled_after_mass_removal_start_clean() {
        let mut lanes = Lanes::new();
        let add = |kind, start| LaneCommand::Add {
            target: 1,
            property: 1,
            kind,
            start,
        };
        let old: Vec<Handle> = (0..64)
            .map(|n| {
                lanes
                    .dispatch(add(Kind::Vector(4), [f64::from(n) + 1.0; 4]))
                    .handle()
                    .expect("Kennung")
            })
            .collect();
        lanes.end_frame();
        lanes.begin_frame();
        for handle in old.iter().rev() {
            assert_eq!(lanes.dispatch(LaneCommand::Remove(*handle)), Reply::NONE);
        }
        assert!(lanes.is_empty());
        let fresh: Vec<Handle> = (0..64)
            .map(|_| {
                lanes
                    .dispatch(add(Kind::Scalar, [-2.0, 0.0, 0.0, 0.0]))
                    .handle()
                    .expect("Kennung")
            })
            .collect();
        for handle in &fresh {
            assert_eq!(lanes.value(*handle), Some([-2.0, 0.0, 0.0, 0.0]));
            assert_eq!(lanes.read(*handle, 1), None);
        }
        for handle in &old {
            assert_eq!(lanes.value(*handle), None);
        }
        let listed = lanes.changed();
        assert_eq!(listed.len(), 64);
        let mut indices: Vec<u32> = fresh.iter().map(|handle| handle.index()).collect();
        indices.sort_unstable();
        let mut sorted = listed.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, indices);
        for &index in listed {
            let base = index as usize * Lanes::WIDTH;
            assert_eq!(
                &lanes.values()[base..base + Lanes::WIDTH],
                &[-2.0, 0.0, 0.0, 0.0]
            );
        }
    }

    #[test]
    fn lanes_store_values_and_list_each_change_once() {
        let mut lanes = Lanes::new();
        let add = |kind, start| LaneCommand::Add {
            target: 7,
            property: 3,
            kind,
            start,
        };
        let scalar = lanes
            .dispatch(add(Kind::Scalar, [5.0, 9.0, 9.0, 9.0]))
            .handle()
            .expect("Kennung");
        let vector = lanes
            .dispatch(add(Kind::Vector(2), [1.0, 2.0, 3.0, 4.0]))
            .handle()
            .expect("Kennung");
        assert_eq!(lanes.value(scalar), Some([5.0, 0.0, 0.0, 0.0]));
        assert_eq!(lanes.value(vector), Some([1.0, 2.0, 0.0, 0.0]));
        assert_eq!(lanes.owner(vector), Some((7, 3)));
        assert_eq!(lanes.changed(), [scalar.index(), vector.index()]);
        lanes.end_frame();
        lanes.dispatch(LaneCommand::Set(scalar, [6.0, 0.0, 0.0, 0.0]));
        lanes.dispatch(LaneCommand::Set(scalar, [7.0, 0.0, 0.0, 0.0]));
        assert_eq!(
            lanes.changed(),
            [scalar.index(), vector.index(), scalar.index()]
        );
        lanes.begin_frame();
        assert_eq!(
            lanes.changed(),
            [scalar.index()],
            "Änderung zwischen den Bildern bleibt sichtbar"
        );
        lanes.end_frame();
        lanes.begin_frame();
        assert!(lanes.changed().is_empty());
        lanes.dispatch(LaneCommand::Set(scalar, [7.0, 0.0, 0.0, 0.0]));
        assert!(
            lanes.changed().is_empty(),
            "gleicher Wert ist keine Änderung"
        );
        lanes.dispatch(LaneCommand::Set(vector, [1.0, 2.0, 99.0, 99.0]));
        assert!(lanes.changed().is_empty(), "nur die Breite der Art zählt");
        lanes.dispatch(LaneCommand::Set(vector, [1.0, 5.0, 0.0, 0.0]));
        assert_eq!(lanes.changed(), [vector.index()]);
        assert_eq!(lanes.dispatch(LaneCommand::Remove(vector)), Reply::NONE);
        assert!(
            lanes.changed().is_empty(),
            "entfernte Spur verschwindet aus der Liste"
        );
        assert_eq!(lanes.dispatch(LaneCommand::Remove(vector)), Reply::UNKNOWN);
        assert_eq!(
            lanes.dispatch(LaneCommand::Set(vector, [0.0; 4])),
            Reply::UNKNOWN
        );
        assert_eq!(lanes.value(vector), None);
        assert_eq!(lanes.len(), 1);
    }

    #[test]
    fn lanes_reject_bad_kinds_and_non_finite_values() {
        let mut lanes = Lanes::new();
        for kind in [Kind::Vector(0), Kind::Vector(5)] {
            let add = LaneCommand::Add {
                target: 0,
                property: 0,
                kind,
                start: [0.0; 4],
            };
            assert_eq!(lanes.dispatch(add), Reply::REJECTED);
        }
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let add = LaneCommand::Add {
                target: 0,
                property: 0,
                kind: Kind::Scalar,
                start: [0.0, 0.0, 0.0, bad],
            };
            assert!(!add.finite());
            assert!(!LaneCommand::Set(Handle::from_raw(1), [bad, 0.0, 0.0, 0.0]).finite());
        }
        assert!(LaneCommand::Remove(Handle::from_raw(1)).finite());
        assert!(lanes.is_empty());
    }

    #[test]
    fn trace_keeps_the_newest_entries_in_order() {
        let mut trace = Trace::default();
        let entry = |nanos| TraceEntry {
            name: "lane.set",
            reply: Reply::NONE,
            time: Ticks::from_nanos(nanos),
        };
        trace.record(entry(1));
        assert_eq!(trace.entries().count(), 0, "Standard aus");
        assert_eq!(trace.set(Trace::LIMIT + 1), Reply::REJECTED);
        assert_eq!(trace.set(3), Reply::NONE);
        for nanos in 1..=5 {
            trace.record(entry(nanos));
        }
        let times: Vec<i64> = trace.entries().map(|entry| entry.time.nanos()).collect();
        assert_eq!(times, [3, 4, 5]);
        trace.set(0);
        trace.record(entry(9));
        assert_eq!(trace.entries().count(), 0);
    }

    pub(crate) struct Reference;

    impl Reference {
        const TEXT: &'static str = include_str!("../tests/referenz.txt");
        const T: [f64; 11] = [0.0, 0.05, 0.1, 0.25, 0.33, 0.5, 0.66, 0.75, 0.9, 0.99, 1.0];
        pub(crate) const TOLERANCE: f64 = 1e-9;
        const BEZIER_TOLERANCE: f64 = 1e-6;

        pub(crate) fn values(prefix: &str) -> Vec<(String, f64)> {
            Self::TEXT
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .filter_map(|(key, value)| {
                    let rest = key.strip_prefix(prefix)?;
                    let number = value.parse::<f64>().ok()?;
                    Some((rest.to_owned(), number))
                })
                .collect()
        }

        fn curves() -> Vec<String> {
            let mut names: Vec<String> = Self::values("ease/")
                .into_iter()
                .filter_map(|(key, _)| key.rsplit_once('/').map(|(name, _)| name.to_owned()))
                .collect();
            names.dedup();
            names
        }

        fn named(name: &str, stops: &mut Stops) -> Option<Easing> {
            let fixed = match name {
                "linear" | "none" | "unbekannt" | "inQuad(2)" => Some(Easing::Linear),
                "in(3)" => Some(Easing::Power(Shape::In, 3.0)),
                "outIn(0.5)" => Some(Easing::Power(Shape::OutIn, 0.5)),
                "outBack(2.5)" => Some(Easing::Back(Shape::Out, 2.5)),
                "inOutBack()" => Some(Easing::Back(Shape::InOut, 0.0)),
                "inOutElastic(1.5, .4)" => Some(Easing::Elastic(Shape::InOut, 1.5, 0.4)),
                "outElastic(2,0.2)" => Some(Easing::Elastic(Shape::Out, 2.0, 0.2)),
                "bezier1" => Bezier::new(0.3, 0.1, 0.2, 1.0).map(Easing::Bezier),
                "bezier2" => Bezier::new(0.68, -0.55, 0.265, 1.55).map(Easing::Bezier),
                "bezier3" => Bezier::new(0.5, 0.5, 0.5, 0.5).map(Easing::Bezier),
                "steps1" => Some(Easing::Steps(4, Jump::End)),
                "steps3" => Some(Easing::Steps(10, Jump::End)),
                "points1" => stops.even(&[0.0, 0.25, 1.0]).map(Easing::Stops),
                "points2" => stops
                    .add(&[[0.0, 0.0], [0.75, 0.25], [1.0, 1.0]])
                    .map(Easing::Stops),
                "points3" => stops
                    .add(&[[0.0, 0.0], [1.0 / 3.0, 1.2], [0.7, 0.8], [1.0, 1.0]])
                    .map(Easing::Stops),
                "ir1" => stops.irregular(10, 1.0, 42.0).map(Easing::Stops),
                "ir2" => stops.irregular(5, 2.0, 7.0).map(Easing::Stops),
                "ir3" => stops.irregular(1, 1.0, 3.0).map(Easing::Stops),
                "ir4" => stops.irregular(20, 0.0, 9.0).map(Easing::Stops),
                _ => None,
            };
            fixed.or_else(|| Easing::named(name))
        }
    }

    #[test]
    fn easing_matches_reference() {
        const ELSEWHERE: [&str; 2] = ["steps2", "sp"];
        let values = Reference::values("ease/");
        let mut stops = Stops::new();
        let mut checked = 0;
        let mut skipped = Vec::new();
        for name in Reference::curves() {
            let Some(easing) = Reference::named(&name, &mut stops) else {
                assert!(
                    ELSEWHERE.iter().any(|prefix| name.starts_with(prefix)),
                    "keine Zuordnung für {name}"
                );
                skipped.push(name);
                continue;
            };
            assert!(easing.valid(), "{name}");
            for (index, t) in Reference::T.iter().enumerate() {
                let key = format!("{name}/{index}");
                let expected = values
                    .iter()
                    .find(|(other, _)| *other == key)
                    .map(|(_, value)| *value)
                    .expect("Referenzwert");
                let actual = easing.sample(*t, &stops);
                let tolerance = if name.starts_with("bezier") {
                    Reference::BEZIER_TOLERANCE
                } else {
                    Reference::TOLERANCE
                };
                assert!(
                    (actual - expected).abs() <= tolerance,
                    "{key}: {actual} statt {expected}"
                );
                checked += 1;
            }
        }
        assert_eq!(
            checked,
            66 * Reference::T.len(),
            "übersprungen: {skipped:?}"
        );
    }

    #[test]
    fn random_matches_reference_bit_for_bit() {
        let cases: [(&str, f64, f64, f64, i32); 5] = [
            ("rnd1/", 123.0, 0.0, 1.0, 0),
            ("rnd2/", 42.0, 0.0, 100.0, 2),
            ("rnd3/", 7.0, -50.0, 50.0, 3),
            ("rnd4/", 2.7, 0.0, 1000.0, 0),
            ("rnd5/", -99.0, 0.0, 10.0, 1),
        ];
        let mut checked = 0;
        for (prefix, seed, min, max, decimals) in cases {
            let mut random = Random::seeded(seed);
            for index in 0..12 {
                let expected = Reference::values(prefix)
                    .into_iter()
                    .find(|(key, _)| *key == index.to_string())
                    .map(|(_, value)| value)
                    .expect("Referenzwert");
                assert_eq!(
                    random.draw(min, max, decimals).to_bits(),
                    expected.to_bits(),
                    "{prefix}{index}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 60);
    }

    #[test]
    fn steps_follow_the_four_jump_rules() {
        let at = |steps, jump, t| Easing::Steps(steps, jump).apply(t);
        let probe = [0.0, 0.1, 0.25, 0.5, 0.99, 1.0];
        let table: [(Jump, [f64; 6]); 4] = [
            (Jump::End, [0.0, 0.0, 0.25, 0.5, 0.75, 1.0]),
            (Jump::Start, [0.25, 0.25, 0.5, 0.75, 1.0, 1.0]),
            (Jump::Both, [0.2, 0.2, 0.4, 0.6, 0.8, 1.0]),
            (Jump::None, [0.0, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 1.0]),
        ];
        for (jump, expected) in table {
            for (t, value) in probe.iter().zip(expected) {
                assert_eq!(at(4, jump, *t), value, "{jump:?} bei {t}");
            }
        }
        assert!(!Easing::Steps(0, Jump::End).valid());
        assert!(!Easing::Steps(1, Jump::None).valid());
        assert!(Easing::Steps(2, Jump::None).valid());
        assert!(Easing::Steps(u32::MAX, Jump::Both).valid());
    }

    #[test]
    fn every_curve_lands_and_stays_finite() {
        let mut stops = Stops::new();
        let irregular = stops.irregular(12, 1.5, 3.0).expect("Stützstellen");
        let bezier = Bezier::new(0.68, -0.55, 0.265, 1.55).expect("Bezier");
        let mut curves = vec![
            Easing::Linear,
            Easing::Bezier(bezier),
            Easing::Steps(3, Jump::End),
            Easing::Steps(3, Jump::None),
            Easing::Stops(irregular),
            Easing::Smooth,
            Easing::Smoother,
            Easing::Bezier(Bezier::EASE),
            Easing::Bezier(Bezier::EASE_IN),
            Easing::Bezier(Bezier::EASE_OUT),
            Easing::Bezier(Bezier::EASE_IN_OUT),
        ];
        curves.extend(
            [1e-300, 1e-12, 0.25, 1.0, 1.0 + 1e-15, 4.0, 1e12, f64::MAX].map(Easing::ExpoScale),
        );
        for shape in [Shape::In, Shape::Out, Shape::InOut, Shape::OutIn] {
            curves.extend([
                Easing::Power(shape, Easing::POWER),
                Easing::Power(shape, 0.5),
                Easing::Sine(shape),
                Easing::Circ(shape),
                Easing::Expo(shape),
                Easing::Back(shape, Easing::OVERSHOOT),
                Easing::Elastic(shape, Easing::AMPLITUDE, Easing::PERIOD),
                Easing::Elastic(shape, 50.0, 0.0),
                Easing::Bounce(shape),
            ]);
        }
        for easing in curves {
            assert!(easing.valid(), "{easing:?}");
            assert!(
                easing.sample(0.0, &stops).abs() <= 1e-12,
                "{easing:?} bei 0"
            );
            assert!(
                (easing.sample(1.0, &stops) - 1.0).abs() <= 1e-12,
                "{easing:?} bei 1"
            );
            for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -3.0, 7.0, 1e300] {
                assert!(easing.sample(t, &stops).is_finite(), "{easing:?} bei {t}");
            }
            for index in 0..=1000 {
                assert!(
                    easing.sample(f64::from(index) / 1000.0, &stops).is_finite(),
                    "{easing:?}"
                );
            }
        }
    }

    #[test]
    fn smooth_curves_follow_their_polynomials() {
        let cases = [
            (Easing::Smooth, 0.25, 0.156_25),
            (Easing::Smooth, 0.5, 0.5),
            (Easing::Smoother, 0.25, 0.103_515_625),
            (Easing::Smoother, 0.5, 0.5),
            (Easing::ExpoScale(4.0), 0.5, 1.0 / 3.0),
            (Easing::ExpoScale(0.25), 0.5, 2.0 / 3.0),
            (Easing::ExpoScale(1.0), 0.3, 0.3),
        ];
        for (easing, t, expected) in cases {
            assert!(
                (easing.apply(t) - expected).abs() < 1e-12,
                "{easing:?} bei {t}"
            );
        }
        for ratio in [0.1, 3.0, 250.0] {
            for index in 0..=20 {
                let t = f64::from(index) / 20.0;
                let scale = 1.0 + (ratio - 1.0) * Easing::ExpoScale(ratio).apply(t);
                assert!(
                    (scale / ratio.powf(t) - 1.0).abs() < 1e-9,
                    "{ratio} bei {t}"
                );
            }
        }
        for (wild, edge) in [(f64::MAX, 1e12), (1e-300, 1e-12)] {
            let clamped = Easing::ExpoScale(edge).apply(0.5);
            assert!(
                (Easing::ExpoScale(wild).apply(0.5) - clamped).abs() <= clamped.abs() * 1e-9,
                "{wild}"
            );
        }
        for bad in [f64::NAN, f64::INFINITY, 0.0, -2.0] {
            assert!(!Easing::ExpoScale(bad).valid(), "{bad}");
            assert!(Easing::ExpoScale(bad).apply(0.5).is_finite(), "{bad}");
        }
    }

    #[test]
    fn css_keywords_match_their_published_points() {
        let at = |curve: Bezier, t: f64| Easing::Bezier(curve).apply(t);
        assert_eq!(Bezier::new(0.25, 0.1, 0.25, 1.0), Some(Bezier::EASE));
        assert_eq!(Bezier::new(0.42, 0.0, 1.0, 1.0), Some(Bezier::EASE_IN));
        assert_eq!(Bezier::new(0.0, 0.0, 0.58, 1.0), Some(Bezier::EASE_OUT));
        assert_eq!(Bezier::new(0.42, 0.0, 0.58, 1.0), Some(Bezier::EASE_IN_OUT));
        assert!((at(Bezier::EASE, 0.5) - 0.802_403_4).abs() < 1e-6);
        assert!((at(Bezier::EASE_IN, 0.5) - 0.315_357).abs() < 1e-5);
        assert!((at(Bezier::EASE_IN_OUT, 0.5) - 0.5).abs() < 1e-9);
        for index in 0..=20 {
            let t = f64::from(index) / 20.0;
            let mirrored = 1.0 - at(Bezier::EASE_IN, 1.0 - t);
            assert!((at(Bezier::EASE_OUT, t) - mirrored).abs() < 1e-8, "{t}");
        }
    }

    #[test]
    fn bezier_solves_x_within_tolerance() {
        let bezier = Bezier::new(0.68, -0.55, 0.265, 1.55).expect("Bezier");
        let steep = Bezier::new(1.0, 0.0, 1.0, 0.0).expect("Bezier");
        let flat = Bezier::new(0.0, 1.0, 0.0, 1.0).expect("Bezier");
        for curve in [bezier, steep, flat] {
            for index in 1..1000 {
                let x = f64::from(index) / 1000.0;
                let t = curve.parameter(x);
                assert!(
                    (Bezier::axis(t, curve.x1, curve.x2) - x).abs() <= 1e-9,
                    "{curve:?} bei {x}"
                );
            }
        }
        let clamped = Bezier::new(-2.0, 0.5, 3.0, 0.5).expect("Bezier");
        assert_eq!((clamped.x1, clamped.x2), (0.0, 1.0));
        assert_eq!(Bezier::new(f64::NAN, 0.0, 1.0, 1.0), None);
        assert_eq!(Bezier::new(0.0, f64::INFINITY, 1.0, 1.0), None);
    }

    #[test]
    fn invalid_parameters_are_caught() {
        assert!(!Easing::Power(Shape::In, 0.0).valid());
        assert!(!Easing::Power(Shape::In, f64::NAN).valid());
        assert!(!Easing::Back(Shape::Out, f64::INFINITY).valid());
        assert!(!Easing::Elastic(Shape::Out, f64::NAN, 0.3).valid());
        assert!(!Motion::timed(1.0, Easing::Power(Shape::In, -1.0)).finite());
        assert!(!Motion::timed(1.0, Easing::Stops(Handle::from_raw(1))).finite());
        assert!(Motion::timed(1.0, Easing::Sine(Shape::InOut)).finite());
    }

    #[test]
    fn stops_check_their_points() {
        let mut stops = Stops::new();
        assert_eq!(stops.add(&[[0.0, 0.0]]), None);
        assert_eq!(stops.add(&[[0.1, 0.0], [1.0, 1.0]]), None);
        assert_eq!(stops.add(&[[0.0, 0.0], [0.9, 1.0]]), None);
        assert_eq!(
            stops.add(&[[0.0, 0.0], [0.6, 0.5], [0.4, 0.7], [1.0, 1.0]]),
            None
        );
        assert_eq!(stops.add(&[[0.0, f64::NAN], [1.0, 1.0]]), None);
        assert_eq!(stops.even(&vec![0.0; Stops::POINTS + 1]), None);
        assert_eq!(stops.irregular(Stops::POINTS, 1.0, 1.0), None);
        assert_eq!(stops.irregular(4, -1.0, 1.0), None);
        let jump = stops
            .add(&[[0.0, 0.0], [0.5, 0.2], [0.5, 0.8], [1.0, 1.0]])
            .expect("Sprung erlaubt");
        assert_eq!(stops.sample(jump, 0.5), Some(0.2));
        assert_eq!(stops.sample(jump, 0.75), Some(0.9));
        let flat = stops
            .add(&[[0.0, 0.3], [0.0, 0.6], [1.0, 1.0]])
            .expect("flach");
        assert_eq!(stops.sample(flat, 0.0), Some(0.6));
        assert!(stops.remove(jump));
        assert!(!stops.remove(jump));
        assert_eq!(stops.sample(jump, 0.5), None);
        assert_eq!(Easing::Stops(jump).sample(0.4, &stops), 0.4);
        assert_eq!(stops.len(), 1);
    }

    #[test]
    fn spring_matches_reference() {
        let value = |key: &str| {
            Reference::values("")
                .into_iter()
                .find(|(other, _)| other == key)
                .map(|(_, value)| value)
                .expect("Referenzwert")
        };
        let tuned = Spring::tuned(0.3, 628.0).expect("Feder");
        let cases = [
            ("sp1", Spring::default()),
            ("sp2", Spring::tuned(0.2, 800.0).expect("Feder")),
            ("sp3", Spring::tuned(-0.5, 628.0).expect("Feder")),
            ("sp4", Spring::new(2.0, 200.0, 5.0, 3.0).expect("Feder")),
            ("sp5", Spring::new(1.0, 50.0, 20.0, 0.0).expect("Feder")),
            ("sp6", Spring::new(1.0, 100.0, 20.0, 0.0).expect("Feder")),
            ("sp7", Spring::tuned(0.65, 350.0).expect("Feder")),
            ("sp8", Spring::new(3.0, 300.0, 4.0, -2.0).expect("Feder")),
        ];
        let mut checked = 0;
        for (name, spring) in cases {
            let settling = if name == "sp8" {
                value("sp8/settling2")
            } else {
                value(&format!("{name}/settling"))
            } / 1000.0;
            for (index, t) in Reference::T.iter().enumerate() {
                let expected = value(&format!("ease/{name}/{index}"));
                let actual = if *t >= 1.0 {
                    1.0
                } else {
                    1.0 + spring.solve(-1.0, spring.velocity(), t * settling).0
                };
                assert!(
                    (actual - expected).abs() <= Reference::TOLERANCE,
                    "{name}/{index}: {actual} statt {expected}"
                );
                checked += 1;
            }
            if !matches!(name, "sp4" | "sp8") {
                assert_eq!(
                    spring.stiffness(),
                    value(&format!("{name}/stiffness")),
                    "{name}"
                );
                assert_eq!(
                    spring.damping(),
                    value(&format!("{name}/damping")),
                    "{name}"
                );
            }
        }
        assert_eq!(checked, 8 * Reference::T.len());
        let stiff = Spring::new(1.0, 300.0, tuned.damping(), 0.0).expect("Feder");
        assert_eq!(stiff.bounce(), value("sp8/bounce"));
        assert_eq!(stiff.perceived(), value("sp8/duration"));
        let loose = Spring::new(1.0, 300.0, 4.0, 0.0).expect("Feder");
        assert_eq!(loose.bounce(), value("sp8/bounce2"));
    }

    #[test]
    fn spring_bounce_and_duration_follow_the_motion_including_mass() {
        let heavy = Spring::new(4.0, 400.0, 40.0, 0.0).expect("Feder");
        let light = Spring::new(1.0, 100.0, 10.0, 0.0).expect("Feder");
        assert_eq!(heavy.bounce(), light.bounce());
        assert_eq!(heavy.perceived(), light.perceived());
        assert_eq!(light.bounce(), 0.5);
        let over = Spring::new(9.0, 900.0, 360.0, 0.0).expect("Feder");
        let under = Spring::new(1.0, 100.0, 40.0, 0.0).expect("Feder");
        assert_eq!(over.bounce(), under.bounce());
        assert_eq!(under.bounce(), -0.5);
    }

    #[test]
    fn spring_course_does_not_depend_on_the_frame_grid() {
        let motion = Motion::spring(Spring::tuned(0.4, 500.0).expect("Feder"));
        let course = |step: f64| {
            let mut animate = Animate::default();
            animate.start(0.0, 100.0, motion);
            let mut samples = Vec::new();
            let mut time = 0.0;
            while let Some(frame) = animate.advance(step) {
                time += step;
                samples.push((time, frame.value, frame.completed));
                if frame.completed {
                    break;
                }
            }
            samples
        };
        let fine = course(0.001);
        let spring = Spring::tuned(0.4, 500.0).expect("Feder");
        for (time, value, completed) in &fine {
            if !completed {
                let exact = 100.0 + spring.solve(-100.0, 0.0, *time).0;
                assert!(
                    (value - exact).abs() <= 1e-6,
                    "geschlossene Form bei {time}"
                );
            }
        }
        let (end, value, completed) = *fine.last().expect("Bilder");
        assert!(completed && value == 100.0);
        assert!(end < Spring::LIMIT);
        for step in [0.004, 0.016, 0.1, 0.25, 1.0, 10.0] {
            for (time, value, completed) in course(step) {
                let index = ((time / 0.001).round() as usize).min(fine.len()) - 1;
                let reference = fine[index].1;
                if !completed {
                    assert!(
                        (value - reference).abs() <= 1e-6,
                        "Raster {step} bei {time}: {value} statt {reference}"
                    );
                } else {
                    assert_eq!(value, 100.0);
                }
            }
        }
    }

    #[test]
    fn spring_cases_settle_on_the_target() {
        let springs = [
            Spring::default(),
            Spring::new(1.0, 100.0, 20.0, 0.0).expect("kritisch"),
            Spring::new(1.0, 50.0, 200.0, 0.0).expect("überdämpft"),
            Spring::new(1.0, 1e6, 1e-7, 0.0).expect("kaum gedämpft"),
            Spring::new(1e6, 1e-7, 1e6, 1e6).expect("Grenzen"),
        ];
        for spring in springs {
            for (from, to, velocity) in [(0.0, 100.0, 0.0), (5.0, 5.0, 300.0), (-1e9, 1e9, -1e6)] {
                let mut animate = Animate::default();
                animate.fling(from, to, velocity, Motion::spring(spring));
                let mut time = 0.0;
                let mut last = None;
                while let Some(frame) = animate.advance(1.0 / 60.0) {
                    time += 1.0 / 60.0;
                    assert!(frame.value.is_finite(), "{spring:?}");
                    last = Some(frame);
                }
                let last = last.expect("Bild");
                assert!(
                    last.completed && last.value == to,
                    "{spring:?} von {from} nach {to}"
                );
                assert!(time <= Spring::LIMIT + 1.0 / 60.0, "{spring:?}");
                assert_eq!(animate.velocity(), 0.0);
            }
        }
        let critical = Spring::new(1.0, 100.0, 20.0, 0.0).expect("kritisch");
        let span = critical.settle(-1.0, 0.0, Spring::REST);
        assert!((1.0 + critical.solve(-1.0, 0.0, span).0 - 1.0).abs() <= Spring::REST);
        assert!((1.0 + critical.solve(-1.0, 0.0, span * 0.9).0 - 1.0).abs() > Spring::REST * 0.999);
        assert_eq!(Spring::new(f64::NAN, 1.0, 1.0, 0.0), None);
        assert_eq!(Spring::tuned(f64::INFINITY, 500.0), None);
        assert!(Spring::tuned(-1.0, 500.0).expect("Grenze").damping() <= 300.0);
    }

    #[test]
    fn spring_speed_matches_the_slope() {
        let spring = Spring::new(2.0, 200.0, 5.0, 3.0).expect("Feder");
        for (offset, velocity) in [(-1.0, 3.0), (40.0, -7.0)] {
            for case in [
                spring,
                Spring::new(1.0, 100.0, 20.0, 0.0).expect("kritisch"),
                Spring::new(1.0, 50.0, 90.0, 0.0).expect("über"),
            ] {
                assert!((case.solve(offset, velocity, 0.0).1 - velocity).abs() <= 1e-9);
                for time in [0.01, 0.2, 1.3] {
                    let h = 1e-6;
                    let slope = (case.solve(offset, velocity, time + h).0
                        - case.solve(offset, velocity, time - h).0)
                        / (2.0 * h);
                    assert!(
                        (case.solve(offset, velocity, time).1 - slope).abs() <= 1e-4,
                        "{case:?} bei {time}"
                    );
                }
            }
        }
    }

    #[test]
    fn decay_ends_where_it_said() {
        for decay in [Decay::Exponential(0.35), Decay::Brake(2000.0)] {
            for velocity in [1500.0, -800.0, 0.0] {
                let mut animate = Animate::default();
                animate.glide(10.0, velocity, decay);
                let rest = 10.0 + decay.travel(velocity);
                assert_eq!(animate.to(), rest);
                let mut previous = 10.0;
                let mut last = None;
                while let Some(frame) = animate.advance(1.0 / 120.0) {
                    assert!(
                        (frame.value - previous) * velocity >= 0.0,
                        "{decay:?} läuft zurück"
                    );
                    previous = frame.value;
                    last = Some(frame);
                }
                let last = last.expect("Bild");
                assert!(last.completed && last.value == rest, "{decay:?} {velocity}");
            }
        }
        for velocity in [3000.0, -30_000.0, 120_000.0] {
            let mut animate = Animate::default();
            animate.glide(0.0, velocity, Decay::Exponential(0.325));
            let mut previous = 0.0;
            let mut widest_end = 0.0f64;
            while let Some(frame) = animate.advance(1.0 / 120.0) {
                if frame.completed {
                    widest_end = (frame.value - previous).abs();
                }
                previous = frame.value;
            }
            assert!(widest_end <= 0.5, "{velocity}: Endsprung {widest_end}");
        }
        assert_eq!(Decay::Brake(2000.0).travel(400.0), 40.0);
        assert!(!Decay::Exponential(0.0).valid());
        assert!(!Decay::Brake(f64::NAN).valid());
        let mut animate = Animate::default();
        animate.glide(3.0, 100.0, Decay::Brake(-1.0));
        assert_eq!(animate.advance(0.016).map(|frame| frame.value), Some(3.0));
    }

    #[test]
    fn animate_stays_finite_on_broken_input() {
        let motions = [
            Motion::timed(0.4, Easing::Linear),
            Motion::damped(0.1),
            Motion::spring(Spring::new(1.0, 100.0, 10.0, 0.0).expect("Feder")),
        ];
        for motion in motions {
            for delta in [f64::NAN, -0.5, f64::INFINITY, f64::NEG_INFINITY] {
                let mut animate = Animate::default();
                animate.start(0.0, 100.0, motion);
                animate.advance(0.016);
                let before = animate.value();
                let step = animate.advance(delta);
                assert!(animate.value().is_finite(), "{motion:?} {delta}");
                assert!(
                    step.is_none_or(|step| step.value.is_finite()),
                    "{motion:?} {delta}"
                );
                if !delta.is_nan() && delta < 0.0 {
                    assert_eq!(animate.value(), before, "{motion:?} {delta}");
                }
                while animate.advance(0.016).is_some() {}
                assert_eq!(animate.value(), 100.0, "{motion:?} {delta}");
            }
            for (from, to) in [(f64::NAN, 1.0), (0.0, f64::INFINITY)] {
                let mut animate = Animate::default();
                animate.start(5.0, 5.0, Motion::damped(0.1));
                while animate.advance(0.016).is_some() {}
                animate.start(from, to, motion);
                assert!(!animate.is_running(), "{motion:?}");
                assert_eq!(animate.value(), 5.0);
            }
        }
        let mut animate = Animate::default();
        animate.glide(0.0, f64::NAN, Decay::Exponential(0.3));
        assert!(animate.value().is_finite());
    }

    #[test]
    fn velocity_hands_over_between_rides() {
        let mut animate = Animate::default();
        animate.glide(0.0, 900.0, Decay::Exponential(0.3));
        for _ in 0..10 {
            animate.advance(1.0 / 60.0);
        }
        let speed = animate.velocity();
        let place = animate.value();
        assert!(speed > 0.0 && speed < 900.0);
        let spring = Spring::default();
        animate.fling(place, 0.0, speed, Motion::spring(spring));
        assert!((animate.velocity() - speed).abs() <= 1e-9);
        let next = animate.advance(1e-4).expect("Bild").value;
        assert!(next > place, "Tempo geht bei der Übergabe nicht verloren");
        let before = animate.velocity();
        animate.retarget(animate.value(), 50.0);
        assert!(
            (animate.velocity() - before).abs() <= 1e-9,
            "neues Ziel behält das Tempo"
        );
        let mut timed = Animate::default();
        timed.start(0.0, 100.0, Motion::timed(1.0, Easing::Linear));
        assert_eq!(timed.velocity(), 0.0);
        timed.advance(0.25);
        assert!((timed.velocity() - 100.0).abs() <= 1e-9);
        timed.fling(0.0, 10.0, f64::NAN, Motion::spring(spring));
        assert_eq!(timed.velocity(), 0.0);
    }

    #[test]
    fn spring_as_easing_spans_its_settle_time() {
        let spring = Spring::default();
        let curve = Easing::Spring(spring);
        assert_eq!(curve.apply(0.0), 0.0);
        assert_eq!(curve.apply(1.0), 1.0);
        let span = spring.settle(-1.0, 0.0, Spring::REST);
        assert!((curve.apply(0.3) - (1.0 + spring.solve(-1.0, 0.0, 0.3 * span).0)).abs() <= 1e-12);
        assert!(curve.valid());
        let mut timed = Motion::timed(0.5, curve);
        assert!(timed.finite());
        timed.duration = None;
        assert!(
            timed.settled().duration.is_none(),
            "Feder ohne Dauer bleibt Feder"
        );
    }

    #[test]
    fn random_pick_and_shuffle_match_reference() {
        let value = |key: String| {
            Reference::values("")
                .into_iter()
                .find(|(other, _)| *other == key)
                .map(|(_, value)| value)
                .expect("Referenzwert")
        };
        let mut items: Vec<f64> = (0..10).map(f64::from).collect();
        Random::seeded(5.0).shuffle(&mut items);
        for (index, item) in items.iter().enumerate() {
            assert_eq!(*item, value(format!("shuffle/{index}")), "shuffle/{index}");
        }
        let choices = [10.0, 20.0, 30.0, 40.0, 50.0];
        let mut random = Random::seeded(11.0);
        for index in 0..6 {
            let picked = random.pick(choices.len()).map(|at| choices[at]);
            assert_eq!(picked, Some(value(format!("pick/{index}"))), "pick/{index}");
        }
        assert_eq!(random.pick(0), None);
        let mut empty: [u8; 0] = [];
        random.shuffle(&mut empty);
    }

    #[test]
    fn every_accepted_color_has_finite_channels_in_every_space() {
        let mut accepted = 0;
        for text in [
            "color(srgb 1e300 0 0)",
            "color(srgb-linear 1e200 0 0)",
            "oklab(1e300 0 0)",
            "color(srgb 2 -1 0.5)",
            "oklch(0.5 1e300 30)",
        ] {
            if let Ok(color) = Color::parse(text) {
                accepted += 1;
                for space in [Space::Srgb, Space::Linear, Space::Oklab, Space::Oklch] {
                    let channels = color.channels(space);
                    assert!(
                        channels.iter().all(|value| value.is_finite()),
                        "{text} {space:?} {channels:?}"
                    );
                }
            }
        }
        assert_eq!(accepted, 2, "geklemmtes oklab und gültiges srgb");
        assert!(Color::rgba(1e300, 0.0, 0.0, 1.0).is_none());
        assert!(Color::rgba(2.5, -0.5, 1.0, 1.0).is_some());
    }

    #[test]
    fn colors_parse_every_form() {
        let close = |text: &str, space: Space, expected: [f64; 4]| {
            let channels = Color::parse(text).expect(text).channels(space);
            for (actual, wanted) in channels.iter().zip(expected) {
                assert!(
                    (actual - wanted).abs() <= 1e-6,
                    "{text}: {channels:?} statt {expected:?}"
                );
            }
        };
        close("#f80", Space::Srgb, [1.0, 136.0 / 255.0, 0.0, 1.0]);
        close(
            "#F808",
            Space::Srgb,
            [1.0, 136.0 / 255.0, 0.0, 136.0 / 255.0],
        );
        close("#336699", Space::Srgb, [0.2, 0.4, 0.6, 1.0]);
        close("#33669980", Space::Srgb, [0.2, 0.4, 0.6, 128.0 / 255.0]);
        close("rgb(51, 102, 153)", Space::Srgb, [0.2, 0.4, 0.6, 1.0]);
        close("rgba(51,102,153,0.5)", Space::Srgb, [0.2, 0.4, 0.6, 0.5]);
        close("rgb(20% 40% 60% / 50%)", Space::Srgb, [0.2, 0.4, 0.6, 0.5]);
        close("rgb(300 -5 none)", Space::Srgb, [1.0, 0.0, 0.0, 1.0]);
        close("hsl(120, 100%, 50%)", Space::Srgb, [0.0, 1.0, 0.0, 1.0]);
        close(
            "hsla(0.5turn 100% 25% / 0.2)",
            Space::Srgb,
            [0.0, 0.5, 0.5, 0.2],
        );
        close("hsl(-120deg 100% 50%)", Space::Srgb, [0.0, 0.0, 1.0, 1.0]);
        close("color(srgb 0.2 0.4 0.6)", Space::Srgb, [0.2, 0.4, 0.6, 1.0]);
        close(
            "color(srgb-linear 1 0 0 / 0.5)",
            Space::Srgb,
            [1.0, 0.0, 0.0, 0.5],
        );
        close("oklab(1 0 0)", Space::Srgb, [1.0, 1.0, 1.0, 1.0]);
        close("oklab(50% 0 0)", Space::Oklab, [0.5, 0.0, 0.0, 1.0]);
        close(
            "oklch(0.7 0.1 200deg / 0.25)",
            Space::Oklch,
            [0.7, 0.1, 200.0, 0.25],
        );
        close("#ffffff", Space::Oklab, [1.0, 0.0, 0.0, 1.0]);
        let red = Color::parse("#ff0000").expect("rot").channels(Space::Oklab);
        assert!(
            (red[0] - 0.627955).abs() < 1e-5
                && (red[1] - 0.224863).abs() < 1e-5
                && (red[2] - 0.125846).abs() < 1e-5
        );
        for bad in [
            "",
            "#",
            "#12",
            "#12345",
            "#gggggg",
            "rgb(1 2)",
            "rgb(1 2 3 4 5)",
            "rgb(1 2 3 / 4 / 5)",
            "rgb(1, 2, 3",
            "rgb(1 2 3) x",
            "rgb(1 2 / 3 4)",
            "hsl(a b c)",
            "lab(1 2 3)",
            "color(display-p3 1 0 0)",
            "rgb(1e999 0 0)",
            "rgb(nan 0 0)",
            "oklch(1 1 inf)",
            "rgb((1) 2 3)",
            "rot",
            "#ffffffé",
            "#+f0000",
            "#+ff",
            "#00+f00",
        ] {
            assert_eq!(Color::parse(bad), Err(Invalid("color")), "{bad}");
        }
        assert!(Color::parse(&"9".repeat(300)).is_err());
    }

    #[test]
    fn colors_round_trip_through_every_space() {
        let color = Color::rgba(0.9, 0.25, 0.4, 0.7).expect("Farbe");
        for space in [Space::Srgb, Space::Linear, Space::Oklab, Space::Oklch] {
            let back = Color::from_space(space, color.channels(space)).expect("zurück");
            for (actual, wanted) in back
                .channels(Space::Srgb)
                .iter()
                .zip(color.channels(Space::Srgb))
            {
                assert!((actual - wanted).abs() <= 1e-9, "{space:?}");
            }
        }
        assert_eq!(
            Color::from_space(Space::Oklab, [f64::NAN, 0.0, 0.0, 1.0]),
            None
        );
        assert_eq!(
            Color::rgba(0.0, 0.0, 0.0, 7.0).map(|c| c.channels(Space::Srgb)[3]),
            Some(1.0)
        );
    }

    #[test]
    fn hue_takes_the_short_way() {
        let warm = Color::from_space(Space::Oklch, [0.7, 0.1, 350.0, 1.0]).expect("Farbe");
        let cool = Color::from_space(Space::Oklch, [0.7, 0.1, 10.0, 1.0]).expect("Farbe");
        for (from, to, wanted) in [(warm, cool, 0.0), (cool, warm, 0.0)] {
            let hue = from.mix(to, 0.5, Space::Oklch).channels(Space::Oklch)[2];
            let distance = (hue - wanted).abs().min((hue - wanted - 360.0).abs());
            assert!(distance < 1e-6, "Farbton {hue}");
        }
        let quarter = warm.mix(cool, 0.25, Space::Oklch).channels(Space::Oklch)[2];
        assert!((quarter - 355.0).abs() < 1e-6, "{quarter}");
        let grey = Color::from_space(Space::Oklch, [0.5, 0.0, 120.0, 1.0]).expect("grau");
        let mixed = grey.mix(cool, 0.5, Space::Oklch).channels(Space::Oklch)[2];
        assert!(
            (mixed - 10.0).abs() < 1e-6,
            "graue Seite übernimmt den Farbton: {mixed}"
        );
        let black = Color::rgba(0.0, 0.0, 0.0, 1.0).expect("schwarz");
        let white = Color::rgba(1.0, 1.0, 1.0, 0.0).expect("weiß");
        let middle = black.mix(white, 0.5, Space::Srgb).channels(Space::Srgb);
        assert_eq!(middle, [0.5, 0.5, 0.5, 0.5]);
        let linear = black.mix(white, 0.5, Space::Linear).channels(Space::Srgb);
        assert!((linear[0] - 0.735357).abs() < 1e-5);
        assert_eq!(
            black
                .mix(white, f64::NAN, Space::Oklab)
                .channels(Space::Srgb),
            black.channels(Space::Srgb)
        );
    }

    #[test]
    fn matrix_inverts_or_refuses() {
        let pose = [12.0, -7.0, 0.6, 2.0, 0.5, 0.2];
        let matrix = Matrix::compose(pose).expect("Matrix");
        let inverse = matrix.inverse().expect("umkehrbar");
        let product = matrix.multiply(inverse).rows();
        for (actual, wanted) in product.iter().zip(Matrix::IDENTITY.rows()) {
            assert!((actual - wanted).abs() <= 1e-12);
        }
        let back = matrix.pose().expect("Zerlegung");
        for (actual, wanted) in back.iter().zip(pose) {
            assert!((actual - wanted).abs() <= 1e-12, "{back:?}");
        }
        let flipped = Matrix::compose([0.0, 0.0, 0.3, -1.5, 2.0, 0.25]).expect("Spiegel");
        let rebuilt = Matrix::compose(flipped.pose().expect("Zerlegung")).expect("Matrix");
        for (actual, wanted) in rebuilt.rows().iter().zip(flipped.rows()) {
            assert!((actual - wanted).abs() <= 1e-12);
        }
        let point = matrix.apply([3.0, 4.0, 0.0]).expect("Punkt");
        let home = inverse.apply(point).expect("Punkt");
        assert!((home[0] - 3.0).abs() < 1e-12 && (home[1] - 4.0).abs() < 1e-12);
        let flat = Matrix::compose([1.0, 2.0, 0.0, 0.0, 1.0, 0.0]).expect("Matrix");
        assert_eq!(flat.inverse(), None);
        assert_eq!(flat.pose(), None);
        assert_eq!(Matrix::new([0.0; 16]).and_then(Matrix::inverse), None);
        let mut nearly = Matrix::IDENTITY.rows();
        nearly[0] = 1e-14;
        assert_eq!(Matrix::new(nearly).and_then(Matrix::inverse), None);
        let mut perspective = Matrix::IDENTITY.rows();
        perspective[15] = 0.0;
        assert_eq!(
            Matrix::new(perspective).and_then(|m| m.apply([0.0, 0.0, 0.0])),
            None
        );
        assert_eq!(Matrix::new([f64::NAN; 16]), None);
        assert_eq!(Matrix::IDENTITY.at(3, 3), Some(1.0));
        assert_eq!(Matrix::IDENTITY.at(4, 0), None);
        assert_eq!(Matrix::IDENTITY.at(0, 5), None);
        for pose in [
            [1e13, 0.0, 0.0, 1.0, 1.0, 0.0],
            [1e7, 0.0, 0.0, 1e-6, 1e-6, 0.0],
        ] {
            let far = Matrix::compose(pose).expect("Matrix");
            let back = far
                .inverse()
                .expect("invertierbar trotz großer Verschiebung");
            let spot = back
                .apply(far.apply([3.0, 4.0, 0.0]).expect("Punkt"))
                .expect("Punkt");
            assert!(
                (spot[0] - 3.0).abs() < 1e-3 && (spot[1] - 4.0).abs() < 1e-3,
                "{spot:?}"
            );
        }
    }

    #[test]
    fn tracker_measures_recent_motion() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.velocity(0.0), [0.0, 0.0]);
        for step in 0..20 {
            let time = f64::from(step) * 16.0;
            assert_eq!(tracker.push(time, [time * 2.0, -time * 0.5]), Reply::NONE);
        }
        let [x, y] = tracker.velocity(304.0);
        assert!((x - 2.0).abs() < 1e-9 && (y + 0.5).abs() < 1e-9, "{x} {y}");
        assert_eq!(
            tracker.velocity(304.0 + 101.0),
            [0.0, 0.0],
            "zu alt beim Loslassen"
        );
        assert_eq!(tracker.push(100.0, [0.0, 0.0]), Reply::REJECTED);
        assert_eq!(tracker.push(f64::NAN, [0.0, 0.0]), Reply::REJECTED);
        assert_eq!(tracker.push(400.0, [f64::INFINITY, 0.0]), Reply::REJECTED);
        let mut turn = Tracker::default();
        turn.push(0.0, [0.0, 0.0]);
        turn.push(500.0, [1000.0, 0.0]);
        turn.push(510.0, [1010.0, 0.0]);
        let [x, _] = turn.velocity(510.0);
        assert!(
            (x - 1.0).abs() < 1e-9,
            "alte Probe außerhalb des Fensters zählt nicht: {x}"
        );
        let mut same = Tracker::default();
        same.push(5.0, [1.0, 1.0]);
        same.push(5.0, [9.0, 9.0]);
        assert_eq!(same.velocity(5.0), [0.0, 0.0]);
        same.reset();
        assert_eq!(same.push(1.0, [0.0, 0.0]), Reply::NONE);
    }

    #[test]
    fn detents_snap_and_find_neighbours() {
        let grid = Detents::Grid {
            step: 25.0,
            origin: 10.0,
        };
        assert_eq!(grid.settle(47.0), 35.0);
        assert_eq!(grid.settle(48.0), 60.0);
        assert_eq!(grid.settle(-20.0), -15.0);
        assert_eq!(Detents::Free.settle(47.0), 47.0);
        assert!(
            !Detents::Grid {
                step: 0.0,
                origin: 0.0
            }
            .valid()
        );
        assert_eq!(
            Detents::Grid {
                step: f64::NAN,
                origin: 0.0
            }
            .settle(3.0),
            3.0
        );
        let points = [0.0, 100.0, 100.0, 250.0];
        assert_eq!(Detents::around(&points, 100.0), (Some(0), Some(1), Some(3)));
        assert_eq!(Detents::around(&points, 120.0), (Some(2), None, Some(3)));
        assert_eq!(Detents::around(&points, -5.0), (None, None, Some(0)));
        assert_eq!(Detents::around(&points, 900.0), (Some(3), None, None));
        assert_eq!(Detents::around(&[], 1.0), (None, None, None));
        assert_eq!(Detents::nearest(&points, 49.0), Some(0.0));
        assert_eq!(Detents::nearest(&points, 50.0), Some(0.0));
        assert_eq!(Detents::nearest(&points, 51.0), Some(100.0));
        assert_eq!(Detents::nearest(&points, 900.0), Some(250.0));
        assert_eq!(Detents::nearest(&points, -900.0), Some(0.0));
        assert_eq!(Detents::nearest(&[], 1.0), None);
    }

    #[test]
    fn rubber_gives_linearly_up_to_its_limit_and_back() {
        let rubber = Rubber::new(0.25, 50.0).expect("Gummiband");
        assert_eq!(rubber.stretch(40.0, 0.0, 100.0), 40.0);
        assert_eq!(rubber.stretch(180.0, 0.0, 100.0), 120.0);
        assert_eq!(rubber.stretch(-80.0, 0.0, 100.0), -20.0);
        assert_eq!(rubber.stretch(9000.0, 0.0, 100.0), 150.0);
        assert_eq!(rubber.stretch(-9000.0, 0.0, 100.0), -50.0);
        for step in -1000..=3000 {
            let shown = f64::from(step) * 0.05;
            let back = rubber.stretch(rubber.relax(shown, 0.0, 100.0), 0.0, 100.0);
            assert!((back - shown).abs() < 1e-9, "{shown} wird {back}");
        }
        for step in -200..=300 {
            let raw = f64::from(step);
            let again = rubber.relax(rubber.stretch(raw, 0.0, 100.0), 0.0, 100.0);
            assert!((again - raw).abs() < 1e-9, "{raw} wird {again}");
        }
        assert_eq!(Rubber::HARD.stretch(130.0, 0.0, 100.0), 100.0);
        assert_eq!(Rubber::HARD.relax(100.5, 0.0, 100.0), 100.0);
        assert_eq!(Rubber::new(0.0, 90.0).expect("hart").reach(), 0.0);
        for (factor, limit) in [
            (-0.1, 10.0),
            (1.1, 10.0),
            (f64::NAN, 10.0),
            (0.5, -1.0),
            (0.5, f64::NAN),
            (0.5, f64::INFINITY),
            (0.5, 1e6 + 1.0),
        ] {
            assert_eq!(Rubber::new(factor, limit), None, "{factor} {limit}");
        }
    }

    #[test]
    fn json_reads_and_writes_the_standard_and_nothing_else() {
        let text = " {\"a\" : [1, -2.5e3, true, false, null, \"x\\u00e9\\ud83d\\ude00\\n\\/\"], \"a\": 0} ";
        let Ok(Json::Object(fields)) = Json::parse(text) else {
            panic!("Objekt erwartet");
        };
        assert_eq!(
            fields[0].1,
            Json::List(vec![
                Json::Number(1.0),
                Json::Number(-2500.0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null,
                Json::Text("x\u{e9}\u{1F600}\n/".into()),
            ])
        );
        assert_eq!(Json::Object(fields).get("a"), Some(&Json::Number(0.0)));
        let value = Json::Object(vec![(
            "q\"\\\u{1}".into(),
            Json::List(vec![
                Json::Number(0.1),
                Json::Number(-0.0),
                Json::Number(1e300),
                Json::Number(5e-324),
                Json::Text("\u{1F600}\t\r".into()),
                Json::Object(Vec::new()),
                Json::List(Vec::new()),
            ]),
        )]);
        assert_eq!(Json::parse(&value.written()), Ok(value.clone()));
        assert_eq!(Json::Number(1000.0).written(), "1000");
        assert_eq!(Json::Number(f64::NAN).written(), "null");
        assert_eq!(Json::Text("\u{1}".into()).written(), "\"\\u0001\"");
        for bad in [
            "",
            " ",
            "01",
            "-01",
            "1.",
            "-",
            ".5",
            "1e",
            "1e+",
            "+1",
            "tru",
            "nul",
            "[1,]",
            "[1 2]",
            "{\"a\"}",
            "{\"a\":1,}",
            "{a:1}",
            "{\"a\":1 \"b\":2}",
            "\"\\x\"",
            "\"\\ud800\"",
            "\"\\udc00\"",
            "\"\\ud800\\u0041\"",
            "\"a\nb\"",
            "1 2",
            "1e400",
            "[",
            "\"abc",
            "\"\\u12g4\"",
            "\"\\u+123\"",
            "\"\\",
            "NaN",
            "Infinity",
        ] {
            assert_eq!(Json::parse(bad), Err(Json::MALFORMED), "{bad:?}");
        }
        let deepest = format!(
            "{}1{}",
            "[".repeat(Json::DEEPEST),
            "]".repeat(Json::DEEPEST)
        );
        assert!(Json::parse(&deepest).is_ok());
        let deeper = format!(
            "{}{}",
            "[".repeat(Json::DEEPEST + 1),
            "]".repeat(Json::DEEPEST + 1)
        );
        assert_eq!(Json::parse(&deeper), Err(Json::TOO_LARGE));
        assert_eq!(
            Json::parse(&format!("{}1", " ".repeat(Json::LONGEST))),
            Err(Json::TOO_LARGE)
        );
    }

    #[test]
    fn easing_names_follow_the_reference() {
        assert!(matches!(Easing::named("linear"), Some(Easing::Linear)));
        assert!(matches!(
            Easing::named("out"),
            Some(Easing::Power(Shape::Out, Easing::POWER))
        ));
        assert!(matches!(
            Easing::named("inOutQuad"),
            Some(Easing::Power(Shape::InOut, Easing::QUAD))
        ));
        assert!(matches!(
            Easing::named("outInBounce"),
            Some(Easing::Bounce(Shape::OutIn))
        ));
        for bad in ["", "Quad", "in Quad", "inquad", "wobble", "outBack(2)"] {
            assert!(Easing::named(bad).is_none(), "{bad}");
        }
    }
}
