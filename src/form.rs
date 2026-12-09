//! Shapes: paths, morphs, strokes, flips and text forms.
//! Builds on the foundation and is the only source of paths and forms.

use crate::base::{Handle, Invalid, Lanes, Maths, Random, Reply, Slots};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
/// A point in 2D space, in pixels.
pub struct Spot {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate.
    pub y: f64,
}

impl Spot {
    /// Creates a spot at the given coordinates.
    pub const fn new(x: f64, y: f64) -> Spot {
        Spot { x, y }
    }

    fn plus(self, other: Spot) -> Spot {
        Spot::new(self.x + other.x, self.y + other.y)
    }

    fn toward(self, other: Spot, t: f64) -> Spot {
        Spot::new(
            Maths::lerp(self.x, other.x, t),
            Maths::lerp(self.y, other.y, t),
        )
    }

    fn mirrored(self, pivot: Spot) -> Spot {
        Spot::new(2.0 * pivot.x - self.x, 2.0 * pivot.y - self.y)
    }

    fn span(self, other: Spot) -> f64 {
        Maths::length(other.x - self.x, other.y - self.y)
    }

    fn offside(self, a: Spot, b: Spot) -> f64 {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 {
            Maths::unit(((self.x - a.x) * dx + (self.y - a.y) * dy) / square)
        } else {
            0.0
        };
        self.span(Spot::new(a.x + t * dx, a.y + t * dy))
    }

    fn bounded(self) -> bool {
        self.x.abs() <= Path::EXTENT && self.y.abs() <= Path::EXTENT
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// One absolute drawing step of a path, as built by `Path::build`.
pub enum PathStep {
    /// Starts a new subpath at the spot.
    Move(Spot),
    /// Straight line to the spot.
    Line(Spot),
    /// Quadratic Bezier: control point, then end point.
    Quad(Spot, Spot),
    /// Cubic Bezier: two control points, then end point.
    Cubic(Spot, Spot, Spot),
    /// Elliptical arc to `end`, following the SVG arc flag semantics.
    Arc {
        /// Ellipse radii along its two axes.
        radii: Spot,
        /// Rotation of the ellipse's x axis, in degrees.
        rotation: f64,
        /// Selects the larger of the two possible arcs.
        large: bool,
        /// Selects the arc drawn in the positive-angle direction.
        sweep: bool,
        /// End point of the arc.
        end: Spot,
    },
    /// Closes the current subpath with a line back to its start.
    Close,
}

impl PathStep {
    fn finite(&self) -> bool {
        let spot = |spot: &Spot| spot.x.is_finite() && spot.y.is_finite();
        match self {
            PathStep::Move(end) | PathStep::Line(end) => spot(end),
            PathStep::Quad(first, end) => spot(first) && spot(end),
            PathStep::Cubic(first, second, end) => spot(first) && spot(second) && spot(end),
            PathStep::Arc {
                radii,
                rotation,
                end,
                ..
            } => spot(radii) && rotation.is_finite() && spot(end),
            PathStep::Close => true,
        }
    }
}

struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
    here: Spot,
    home: Spot,
    cubic: Option<Spot>,
    quad: Option<Spot>,
    steps: Vec<PathStep>,
}

impl<'a> Scanner<'a> {
    const BAD: Invalid = Invalid("path");

    fn read(bytes: &'a [u8]) -> Result<Vec<PathStep>, Invalid> {
        if bytes.len() > Path::TEXT {
            return Err(Self::BAD);
        }
        let mut scanner = Scanner {
            bytes,
            at: 0,
            here: Spot::default(),
            home: Spot::default(),
            cubic: None,
            quad: None,
            steps: Vec::new(),
        };
        scanner.run().ok_or(Self::BAD)?;
        Ok(scanner.steps)
    }

    fn run(&mut self) -> Option<()> {
        let mut command = None;
        loop {
            self.blank();
            if self.peek().is_none() {
                break;
            }
            let comma = self.comma();
            let next = self.peek()?;
            if next.is_ascii_alphabetic() {
                if comma || (command.is_none() && !matches!(next, b'M' | b'm')) {
                    return None;
                }
                self.at += 1;
                self.blank();
                command = Some(next);
            } else {
                command = match command? {
                    b'M' => Some(b'L'),
                    b'm' => Some(b'l'),
                    b'Z' | b'z' => return None,
                    same => Some(same),
                };
            }
            if self.steps.len() >= Path::POINTS {
                return None;
            }
            self.step(command?)?;
        }
        command.map(|_| ())
    }

    fn step(&mut self, command: u8) -> Option<()> {
        let relative = command.is_ascii_lowercase();
        let base = if relative { self.here } else { Spot::default() };
        let (mut cubic, mut quad) = (None, None);
        let step = match command.to_ascii_uppercase() {
            b'M' => {
                let end = self.spot(true)?.plus(base);
                self.home = end;
                self.here = end;
                PathStep::Move(end)
            }
            b'L' => {
                self.here = self.spot(true)?.plus(base);
                PathStep::Line(self.here)
            }
            b'H' => {
                self.here.x = self.number(true)? + base.x;
                PathStep::Line(self.here)
            }
            b'V' => {
                self.here.y = self.number(true)? + base.y;
                PathStep::Line(self.here)
            }
            b'C' => {
                let first = self.spot(true)?.plus(base);
                let second = self.spot(false)?.plus(base);
                self.here = self.spot(false)?.plus(base);
                cubic = Some(second);
                PathStep::Cubic(first, second, self.here)
            }
            b'S' => {
                let first = self
                    .cubic
                    .map_or(self.here, |last| last.mirrored(self.here));
                let second = self.spot(true)?.plus(base);
                self.here = self.spot(false)?.plus(base);
                cubic = Some(second);
                PathStep::Cubic(first, second, self.here)
            }
            b'Q' => {
                let first = self.spot(true)?.plus(base);
                self.here = self.spot(false)?.plus(base);
                quad = Some(first);
                PathStep::Quad(first, self.here)
            }
            b'T' => {
                let first = self.quad.map_or(self.here, |last| last.mirrored(self.here));
                self.here = self.spot(true)?.plus(base);
                quad = Some(first);
                PathStep::Quad(first, self.here)
            }
            b'A' => {
                let radii = self.spot(true)?;
                let rotation = self.number(false)?;
                let large = self.flag()?;
                let sweep = self.flag()?;
                self.here = self.spot(false)?.plus(base);
                PathStep::Arc {
                    radii,
                    rotation,
                    large,
                    sweep,
                    end: self.here,
                }
            }
            b'Z' => {
                self.here = self.home;
                PathStep::Close
            }
            _ => return None,
        };
        self.cubic = cubic;
        self.quad = quad;
        self.steps.push(step);
        Some(())
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn blank(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn comma(&mut self) -> bool {
        self.blank();
        let found = self.peek() == Some(b',');
        if found {
            self.at += 1;
            self.blank();
        }
        found
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
        self.at - start
    }

    fn sign(&mut self) {
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.at += 1;
        }
    }

    fn number(&mut self, first: bool) -> Option<f64> {
        if !first {
            self.comma();
        }
        let start = self.at;
        self.sign();
        let mut found = self.digits();
        if self.peek() == Some(b'.') {
            self.at += 1;
            found += self.digits();
        }
        if found == 0 {
            return None;
        }
        let mantissa = self.at;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            self.sign();
            if self.digits() == 0 {
                self.at = mantissa;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).ok()?;
        text.parse::<f64>().ok().filter(|value| value.is_finite())
    }

    fn spot(&mut self, first: bool) -> Option<Spot> {
        let x = self.number(first)?;
        let y = self.number(false)?;
        Some(Spot::new(x, y))
    }

    fn flag(&mut self) -> Option<bool> {
        self.comma();
        let value = match self.peek()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(value)
    }
}

#[derive(Clone, Copy, Debug)]
struct Cubic {
    points: [Spot; 4],
}

impl Cubic {
    fn raised(start: Spot, control: Spot, end: Spot) -> Cubic {
        const TWO_THIRDS: f64 = 2.0 / 3.0;
        Cubic {
            points: [
                start,
                start.toward(control, TWO_THIRDS),
                end.toward(control, TWO_THIRDS),
                end,
            ],
        }
    }

    fn flat(&self, tolerance: f64) -> bool {
        let [start, first, second, end] = self.points;
        first.offside(start, end) <= tolerance && second.offside(start, end) <= tolerance
    }

    fn halves(&self) -> (Cubic, Cubic) {
        let [start, first, second, end] = self.points;
        let a = start.toward(first, 0.5);
        let b = first.toward(second, 0.5);
        let c = second.toward(end, 0.5);
        let d = a.toward(b, 0.5);
        let e = b.toward(c, 0.5);
        let middle = d.toward(e, 0.5);
        (
            Cubic {
                points: [start, a, d, middle],
            },
            Cubic {
                points: [middle, e, c, end],
            },
        )
    }

    fn estimate(&self) -> f64 {
        let [start, first, second, end] = self.points;
        let polygon = start.span(first) + first.span(second) + second.span(end);
        0.5 * (start.span(end) + polygon)
    }
}

#[derive(Clone, Copy, Debug)]
struct Bow {
    center: Spot,
    radii: Spot,
    turn: (f64, f64),
    from: f64,
    step: f64,
    pieces: u32,
    end: Spot,
}

impl Bow {
    const QUARTER_ERROR: f64 = 2.73e-4;
    const SHRINK: f64 = 64.0;
    const PIECES: u32 = 1024;
    const TINY: f64 = 1e-9;

    fn new(
        start: Spot,
        radii: Spot,
        rotation: f64,
        flags: (bool, bool),
        end: Spot,
        tolerance: f64,
    ) -> Result<Option<Bow>, Invalid> {
        let (large, sweep) = flags;
        let (mut rx, mut ry) = (radii.x.abs(), radii.y.abs());
        if rx < Self::TINY || ry < Self::TINY {
            return Ok(None);
        }
        let (sin, cos) = (rotation % 360.0).to_radians().sin_cos();
        let (dx, dy) = (0.5 * (start.x - end.x), 0.5 * (start.y - end.y));
        let mut u = (cos * dx + sin * dy) / rx;
        let mut v = (cos * dy - sin * dx) / ry;
        let mut reach = Maths::length(u, v);
        if !reach.is_finite() || reach <= 0.0 {
            return Ok(None);
        }
        if reach > 1.0 {
            rx *= reach;
            ry *= reach;
            u /= reach;
            v /= reach;
            reach = 1.0;
        }
        if rx > Path::EXTENT || ry > Path::EXTENT {
            return Err(Scanner::BAD);
        }
        let mut factor = Maths::root((1.0 - reach * reach).max(0.0)) / reach;
        if large == sweep {
            factor = -factor;
        }
        let (cu, cv) = (factor * v, -factor * u);
        let from = Maths::angle(v - cv, u - cu);
        let mut turn = Maths::angle(-v - cv, -u - cu) - from;
        if sweep && turn < 0.0 {
            turn += TAU;
        } else if !sweep && turn > 0.0 {
            turn -= TAU;
        }
        let (cx, cy) = (cu * rx, cv * ry);
        let center = Spot::new(
            cos * cx - sin * cy + 0.5 * (start.x + end.x),
            sin * cx + cos * cy + 0.5 * (start.y + end.y),
        );
        let mut pieces = (turn.abs() / FRAC_PI_2 - Self::TINY).ceil().max(1.0) as u32;
        let mut error = Self::QUARTER_ERROR * rx.max(ry);
        while error > tolerance && pieces < Self::PIECES {
            pieces *= 2;
            error /= Self::SHRINK;
        }
        Ok(Some(Bow {
            center,
            radii: Spot::new(rx, ry),
            turn: (sin, cos),
            from,
            step: turn / f64::from(pieces),
            pieces,
            end,
        }))
    }

    fn around(&self, x: f64, y: f64) -> Spot {
        let (sin, cos) = self.turn;
        Spot::new(cos * x - sin * y, sin * x + cos * y)
    }

    fn at(&self, angle: f64) -> (Spot, Spot) {
        let (sin, cos) = angle.sin_cos();
        (
            self.around(self.radii.x * cos, self.radii.y * sin)
                .plus(self.center),
            self.around(-self.radii.x * sin, self.radii.y * cos),
        )
    }

    fn piece(&self, index: u32, start: Spot) -> Cubic {
        let handle = 4.0 / 3.0 * Maths::tangent(0.25 * self.step);
        let angle = self.from + self.step * f64::from(index);
        let (_, leaving) = self.at(angle);
        let (mut end, arriving) = self.at(angle + self.step);
        if index + 1 == self.pieces {
            end = self.end;
        }
        Cubic {
            points: [
                start,
                Spot::new(start.x + handle * leaving.x, start.y + handle * leaving.y),
                Spot::new(end.x - handle * arriving.x, end.y - handle * arriving.y),
                end,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Leg {
    from: Spot,
    to: Spot,
    begin: f64,
    end: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
/// A position on a path together with its direction of travel.
pub struct Station {
    /// Position on the path, in pixels.
    pub spot: Spot,
    /// Direction of the tangent, in degrees.
    pub angle: f64,
}

struct Pen {
    path: Path,
    tolerance: f64,
    here: Spot,
    home: Spot,
    drawing: bool,
    closing: bool,
    visits: usize,
    stack: Vec<(Cubic, u32)>,
}

impl Pen {
    const DEPTH: u32 = 32;
    const VISITS: usize = 8 * Path::POINTS;

    fn draw(steps: &[PathStep], tolerance: f64) -> Result<Path, Invalid> {
        if !(Path::FINEST..=Path::COARSEST).contains(&tolerance) || steps.len() > Path::POINTS {
            return Err(Scanner::BAD);
        }
        let Some(PathStep::Move(first)) = steps.first() else {
            return Err(Scanner::BAD);
        };
        let mut pen = Pen {
            path: Path {
                legs: Vec::new(),
                start: *first,
                length: 0.0,
                parts: 0,
                closed: false,
            },
            tolerance,
            here: *first,
            home: *first,
            drawing: false,
            closing: false,
            visits: 0,
            stack: Vec::new(),
        };
        for step in steps {
            pen.step(*step)?;
        }
        pen.path.closed = pen.closing && pen.path.parts == 1;
        Ok(pen.path)
    }

    fn step(&mut self, step: PathStep) -> Result<(), Invalid> {
        if !step.finite() {
            return Err(Scanner::BAD);
        }
        match step {
            PathStep::Move(end) => {
                self.check(end)?;
                self.here = end;
                self.home = end;
                self.drawing = false;
                return Ok(());
            }
            PathStep::Line(end) => self.line(end)?,
            PathStep::Quad(control, end) => {
                self.check(control)?;
                self.check(end)?;
                self.curve(Cubic::raised(self.here, control, end))?;
            }
            PathStep::Cubic(first, second, end) => {
                self.check(first)?;
                self.check(second)?;
                self.check(end)?;
                self.curve(Cubic {
                    points: [self.here, first, second, end],
                })?;
            }
            PathStep::Arc {
                radii,
                rotation,
                large,
                sweep,
                end,
            } => {
                self.check(radii)?;
                self.check(end)?;
                if end == self.here {
                    return Ok(());
                }
                match Bow::new(
                    self.here,
                    radii,
                    rotation,
                    (large, sweep),
                    end,
                    self.tolerance,
                )? {
                    Some(bow) => {
                        for index in 0..bow.pieces {
                            let piece = bow.piece(index, self.here);
                            for spot in piece.points {
                                self.check(spot)?;
                            }
                            self.curve(piece)?;
                        }
                    }
                    None => self.line(end)?,
                }
            }
            PathStep::Close => {
                self.line(self.home)?;
                self.drawing = false;
                self.closing = true;
                return Ok(());
            }
        }
        self.closing = false;
        Ok(())
    }

    fn check(&self, spot: Spot) -> Result<(), Invalid> {
        spot.bounded().then_some(()).ok_or(Scanner::BAD)
    }

    fn line(&mut self, end: Spot) -> Result<(), Invalid> {
        self.check(end)?;
        let length = self.here.span(end);
        self.leg(end, length)
    }

    fn leg(&mut self, end: Spot, length: f64) -> Result<(), Invalid> {
        if end == self.here {
            return Ok(());
        }
        if !self.drawing {
            self.path.parts += 1;
            self.drawing = true;
        }
        if self.path.points() >= Path::POINTS {
            return Err(Scanner::BAD);
        }
        let begin = self.path.length;
        self.path.length = begin + length;
        self.path.legs.push(Leg {
            from: self.here,
            to: end,
            begin,
            end: self.path.length,
        });
        self.here = end;
        Ok(())
    }

    fn curve(&mut self, curve: Cubic) -> Result<(), Invalid> {
        self.stack.clear();
        self.stack.push((curve, 0));
        while let Some((part, depth)) = self.stack.pop() {
            self.visits += 1;
            if self.visits > Self::VISITS {
                return Err(Scanner::BAD);
            }
            if depth >= Self::DEPTH || part.flat(self.tolerance) {
                self.leg(part.points[3], part.estimate())?;
            } else {
                let (first, second) = part.halves();
                self.stack.push((second, depth + 1));
                self.stack.push((first, depth + 1));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
/// A path flattened into straight legs, with its total length measured.
pub struct Path {
    legs: Vec<Leg>,
    start: Spot,
    length: f64,
    parts: usize,
    closed: bool,
}

impl Path {
    /// Maximum number of path steps or flattened points accepted.
    pub const POINTS: usize = 16_384;
    /// Maximum length of SVG path text, in bytes.
    pub const TEXT: usize = 1 << 20;
    /// Largest absolute coordinate value accepted, in pixels.
    pub const EXTENT: f64 = 1e9;
    /// Default flattening tolerance, in pixels.
    pub const TOLERANCE: f64 = 0.01;
    /// Smallest accepted flattening tolerance, in pixels.
    pub const FINEST: f64 = 1e-6;
    /// Largest accepted flattening tolerance, in pixels.
    pub const COARSEST: f64 = 1e6;

    /// Parses SVG path data and flattens curves within `tolerance` pixels; `Invalid` on bad text, limits or tolerance.
    pub fn parse(text: &str, tolerance: f64) -> Result<Path, Invalid> {
        Pen::draw(&Scanner::read(text.as_bytes())?, tolerance)
    }

    /// Flattens absolute steps within `tolerance` pixels; `Invalid` unless they start with a move and stay within limits.
    pub fn build(steps: &[PathStep], tolerance: f64) -> Result<Path, Invalid> {
        Pen::draw(steps, tolerance)
    }

    /// Total length of the flattened path, in pixels.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// Number of points in the flattened path.
    pub fn points(&self) -> usize {
        self.legs.len() + self.parts.max(1)
    }

    /// Number of subpaths.
    pub fn parts(&self) -> usize {
        self.parts
    }

    /// True for a single subpath that ends with a close.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// Position and tangent angle at `distance` pixels along the path; clamped to the path, NaN counts as 0.
    pub fn at(&self, distance: f64) -> Station {
        let distance = if distance.is_nan() {
            0.0
        } else {
            distance.clamp(0.0, self.length)
        };
        let after = self.legs.partition_point(|leg| leg.end <= distance);
        let Some(leg) = self.legs.get(after).or_else(|| self.legs.last()) else {
            return Station {
                spot: self.start,
                angle: 0.0,
            };
        };
        let size = leg.end - leg.begin;
        let t = if size > 0.0 {
            Maths::unit((distance - leg.begin) / size)
        } else {
            0.0
        };
        Station {
            spot: leg.from.toward(leg.to, t),
            angle: Maths::angle(leg.to.y - leg.from.y, leg.to.x - leg.from.x).to_degrees(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// Source of a progress value: a constant or one channel of a lane.
pub enum Feed {
    /// A constant value.
    Fixed(f64),
    /// Reads the given channel of the lane.
    Lane(Handle, u8),
}

impl Feed {
    fn finite(self) -> bool {
        match self {
            Feed::Fixed(value) => value.is_finite(),
            Feed::Lane(..) => true,
        }
    }

    fn lane(self) -> Option<Handle> {
        match self {
            Feed::Fixed(_) => None,
            Feed::Lane(lane, _) => Some(lane),
        }
    }

    fn read(self, lanes: &Lanes) -> Option<f64> {
        match self {
            Feed::Fixed(value) => Some(value),
            Feed::Lane(lane, channel) => lanes.read(lane, usize::from(channel)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
/// Moves a point along a path; writes x, y and angle (degrees) to channels 0 to 2 of `out`.
pub struct TrailSpec {
    /// Path to follow.
    pub path: Handle,
    /// Progress along the path, 0..1 of its length.
    pub progress: Feed,
    /// Lane that receives the position and angle.
    pub out: Handle,
    /// Added to the progress, as a fraction of the path length.
    pub offset: f64,
}

impl TrailSpec {
    /// Creates a trail with no offset.
    pub const fn new(path: Handle, progress: Feed, out: Handle) -> Self {
        Self {
            path,
            progress,
            out,
            offset: 0.0,
        }
    }

    /// Sets the progress offset, as a fraction of the path length.
    pub const fn shifted(mut self, offset: f64) -> Self {
        self.offset = offset;
        self
    }
}

#[derive(Clone, Copy, Debug)]
/// Morphs one path into another by blending resampled points.
pub struct MorphSpec {
    /// Path at progress 0.
    pub from: Handle,
    /// Path at progress 1.
    pub to: Handle,
    /// Blend amount, 0..1.
    pub progress: Feed,
    /// Number of points each path is resampled to.
    pub points: usize,
}

impl MorphSpec {
    /// Default number of sample points.
    pub const POINTS: usize = 64;

    /// Creates a morph with the default sample count.
    pub const fn new(from: Handle, to: Handle, progress: Feed) -> Self {
        Self {
            from,
            to,
            progress,
            points: Self::POINTS,
        }
    }

    /// Sets the number of sample points.
    pub const fn sampled(mut self, points: usize) -> Self {
        self.points = points;
        self
    }
}

#[derive(Clone, Copy, Debug)]
/// Stroke drawing: writes dash array and offset values for the visible span between `from` and `to`.
pub struct StrokeSpec {
    /// Total length of the stroked path, in pixels.
    pub length: f64,
    /// Scale applied to the length and gap.
    pub scale: f64,
    /// Start of the visible span, 0..1 of the length.
    pub from: Feed,
    /// End of the visible span, 0..1 of the length.
    pub to: Feed,
    /// Lane that receives the four dash values.
    pub out: Handle,
}

impl StrokeSpec {
    /// Creates a stroke starting at 0 with scale 1.
    pub const fn new(length: f64, to: Feed, out: Handle) -> Self {
        Self {
            length,
            scale: 1.0,
            from: Feed::Fixed(0.0),
            to,
            out,
        }
    }

    /// Sets where the visible span starts.
    pub const fn starting(mut self, from: Feed) -> Self {
        self.from = from;
        self
    }

    /// Sets the scale applied to the length and gap.
    pub const fn scaled(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }
}

#[derive(Debug)]
struct Trail {
    path: Handle,
    offset: f64,
}

impl Trail {
    const REACH: f64 = 1e9;

    fn place(&self, path: &Path, progress: f64) -> Station {
        let turn = (progress + self.offset).clamp(-Self::REACH, Self::REACH);
        let turn = if path.closed() {
            turn.rem_euclid(1.0)
        } else {
            Maths::unit(turn)
        };
        path.at(turn * path.length())
    }
}

#[derive(Debug)]
struct Morph {
    from: Vec<f64>,
    to: Vec<f64>,
    mixed: Vec<f64>,
}

impl Morph {
    const PROBES: usize = 64;
    const OVERSHOOT: f64 = 16.0;

    fn new(from: &Path, to: &Path, points: usize) -> Option<Morph> {
        if !(2..=Path::POINTS).contains(&points) || from.parts() > 1 || to.parts() > 1 {
            return None;
        }
        let closed = from.closed() && to.closed();
        let first = Self::sample(from, points, closed);
        let mut second = Self::sample(to, points, closed);
        if closed {
            Self::wind(&first, &mut second);
        } else if Self::cost(&first, &second, |index| points - 1 - index, 1)
            < Self::cost(&first, &second, |index| index, 1)
        {
            second.reverse();
        }
        let flat = |spots: &[Spot]| -> Vec<f64> {
            spots.iter().flat_map(|spot| [spot.x, spot.y]).collect()
        };
        let from = flat(&first);
        Some(Morph {
            mixed: from.clone(),
            from,
            to: flat(&second),
        })
    }

    fn sample(path: &Path, points: usize, closed: bool) -> Vec<Spot> {
        let steps = if closed { points } else { points - 1 };
        (0..points)
            .map(|index| path.at(path.length() * index as f64 / steps as f64).spot)
            .collect()
    }

    fn area(spots: &[Spot]) -> f64 {
        let home = spots[0];
        spots
            .iter()
            .zip(spots.iter().cycle().skip(1))
            .map(|(a, b)| (a.x - home.x) * (b.y - home.y) - (b.x - home.x) * (a.y - home.y))
            .sum()
    }

    fn cost(first: &[Spot], second: &[Spot], pair: impl Fn(usize) -> usize, stride: usize) -> f64 {
        (0..first.len())
            .step_by(stride)
            .map(|index| {
                let (a, b) = (first[index], second[pair(index)]);
                (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)
            })
            .sum()
    }

    fn wind(first: &[Spot], second: &mut [Spot]) {
        let count = second.len();
        if Self::area(first) * Self::area(second) < 0.0 {
            second[1..].reverse();
        }
        let stride = count.div_ceil(Self::PROBES);
        let mut best = (0, f64::INFINITY);
        for shift in 0..count {
            let cost = Self::cost(first, second, |index| (index + shift) % count, stride);
            if cost < best.1 {
                best = (shift, cost);
            }
        }
        second.rotate_left(best.0);
    }

    fn mix(&mut self, progress: f64) {
        let t = progress.clamp(-Self::OVERSHOOT, 1.0 + Self::OVERSHOOT);
        for ((mixed, from), to) in self.mixed.iter_mut().zip(&self.from).zip(&self.to) {
            *mixed = Maths::lerp(*from, *to, t);
        }
    }
}

#[derive(Debug)]
struct Stroke {
    length: f64,
    scale: f64,
}

impl Stroke {
    const LONGEST: f64 = 1e12;
    const WIDEST: f64 = 1e6;
    const GAP: f64 = 10.0;

    fn new(length: f64, scale: f64) -> Option<Stroke> {
        ((0.0..=Self::LONGEST).contains(&length) && scale > 0.0 && scale <= Self::WIDEST)
            .then_some(Stroke { length, scale })
    }

    fn dashes(&self, from: f64, to: f64) -> [f64; 4] {
        let low = Maths::unit(from.min(to));
        let high = Maths::unit(from.max(to));
        let size = self.length * self.scale;
        let dash = (high - low) * size;
        let spare = if low == 0.0 && high == 1.0 {
            0.0
        } else {
            Self::GAP * self.scale
        };
        [
            0.0 - low * size,
            dash,
            size - dash + spare,
            if low == high { 0.0 } else { 1.0 },
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
/// An axis-aligned rectangle, in pixels.
pub struct Block {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Horizontal size.
    pub width: f64,
    /// Vertical size.
    pub height: f64,
}

impl Block {
    /// Creates a block from position and size.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Block {
        Block {
            x,
            y,
            width,
            height,
        }
    }

    fn sound(&self) -> bool {
        let place = |value: f64| value.abs() <= Path::EXTENT;
        let size = |value: f64| (0.0..=Path::EXTENT).contains(&value);
        place(self.x) && place(self.y) && size(self.width) && size(self.height)
    }

    fn shares_line(&self, other: &Block) -> bool {
        let overlap = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
        overlap >= 0.5 * self.height.min(other.height)
    }

    fn union(&self, other: &Block) -> Block {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Block::new(
            x,
            y,
            (self.x + self.width).max(other.x + other.width) - x,
            (self.y + self.height).max(other.y + other.height) - y,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Order in which scrambled characters settle on their final letter.
pub enum Reveal {
    /// First character settles first.
    Left,
    /// Last character settles first.
    Right,
    /// Middle characters settle first, moving outward.
    Center,
    /// Shuffled order, determined by the seed.
    Random,
}

#[derive(Clone, Copy, Debug)]
/// Text scramble from `start` to `end`, with random characters shown in between.
pub struct ScrambleSpec<'a> {
    /// Text shown at progress 0.
    pub start: &'a str,
    /// Text shown at progress 1.
    pub end: &'a str,
    /// Characters the random glyphs are drawn from.
    pub pool: &'a str,
    /// Overall progress, 0..1.
    pub progress: Feed,
    /// Order in which characters settle.
    pub reveal: Reveal,
    /// Seed for glyph choice and random reveal order.
    pub seed: u32,
    /// Share of the progress range each character spends scrambling, in (0, 1].
    pub settle: f64,
    /// Number of glyph changes over the full progress range.
    pub churn: u32,
}

impl<'a> ScrambleSpec<'a> {
    /// Default glyph pool: letters, digits and a few symbols.
    pub const POOL: &'static str =
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!%#_";
    /// Default settle share.
    pub const SETTLE: f64 = 0.3;
    /// Default glyph change count.
    pub const CHURN: u32 = 30;

    /// Creates a scramble with the default pool, left reveal, seed 0 and default settle and churn.
    pub const fn new(start: &'a str, end: &'a str, progress: Feed) -> Self {
        Self {
            start,
            end,
            pool: Self::POOL,
            progress,
            reveal: Reveal::Left,
            seed: 0,
            settle: Self::SETTLE,
            churn: Self::CHURN,
        }
    }

    /// Sets the glyph pool.
    pub const fn drawn_from(mut self, pool: &'a str) -> Self {
        self.pool = pool;
        self
    }

    /// Sets the reveal order.
    pub const fn revealed(mut self, reveal: Reveal) -> Self {
        self.reveal = reveal;
        self
    }

    /// Sets the seed.
    pub const fn seeded(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// Sets the settle share and the glyph change count.
    pub const fn settling(mut self, settle: f64, churn: u32) -> Self {
        self.settle = settle;
        self.churn = churn;
        self
    }
}

#[derive(Debug)]
struct Scramble {
    start: Vec<char>,
    end: Vec<char>,
    pool: Vec<char>,
    ranks: Vec<u32>,
    seed: u32,
    settle: f64,
    churn: u32,
    text: String,
}

impl Scramble {
    const LIMIT: usize = 4096;
    const CHURN: u32 = 100_000;

    fn letters(text: &str) -> Option<Vec<char>> {
        let letters: Vec<char> = text.chars().take(Self::LIMIT + 1).collect();
        (letters.len() <= Self::LIMIT).then_some(letters)
    }

    fn new(spec: &ScrambleSpec<'_>) -> Option<Scramble> {
        let start = Self::letters(spec.start)?;
        let end = Self::letters(spec.end)?;
        let pool = Self::letters(spec.pool)?;
        if pool.is_empty() || !(spec.settle > 0.0 && spec.settle <= 1.0) || spec.churn > Self::CHURN
        {
            return None;
        }
        let count = start.len().max(end.len());
        Some(Scramble {
            ranks: Self::order(spec.reveal, count, spec.seed),
            text: String::with_capacity(count * char::MAX.len_utf8()),
            start,
            end,
            pool,
            seed: spec.seed,
            settle: spec.settle,
            churn: spec.churn,
        })
    }

    fn order(reveal: Reveal, count: usize, seed: u32) -> Vec<u32> {
        let last = count.saturating_sub(1) as u32;
        let mut ranks: Vec<u32> = (0..count as u32).collect();
        match reveal {
            Reveal::Left => {}
            Reveal::Right => ranks.reverse(),
            Reveal::Center => {
                let mut places = ranks.clone();
                places.sort_by_key(|place| (2 * place).abs_diff(last));
                for (rank, place) in places.into_iter().enumerate() {
                    ranks[place as usize] = rank as u32;
                }
            }
            Reveal::Random => Random::seeded(f64::from(seed)).shuffle(&mut ranks),
        }
        ranks
    }

    fn glyph(&self, index: usize, step: u32) -> char {
        let key =
            self.seed ^ (index as u32).wrapping_mul(0x9E37_79B1) ^ step.wrapping_mul(0x85EB_CA6B);
        let at = Random::seeded(f64::from(key)).pick(self.pool.len());
        self.pool[at.unwrap_or(0)]
    }

    fn show(&mut self, progress: f64) {
        let mut text = std::mem::take(&mut self.text);
        text.clear();
        if progress <= 0.0 {
            text.extend(&self.start);
        } else if progress >= 1.0 {
            text.extend(&self.end);
        } else {
            let gaps = self.ranks.len().saturating_sub(1).max(1);
            let spacing = (1.0 - self.settle) / gaps as f64;
            let step = (progress * f64::from(self.churn)) as u32;
            for (index, rank) in self.ranks.iter().enumerate() {
                let begin = f64::from(*rank) * spacing;
                let (start, end) = (self.start.get(index), self.end.get(index));
                let letter = if progress >= begin + self.settle {
                    end.copied()
                } else if progress < begin {
                    start.copied()
                } else {
                    let blank = [end, start]
                        .into_iter()
                        .flatten()
                        .find(|letter| letter.is_whitespace());
                    Some(blank.map_or_else(|| self.glyph(index, step), |letter| *letter))
                };
                text.extend(letter);
            }
        }
        self.text = text;
    }
}

#[derive(Debug, Default)]
/// Word boxes grouped into visual lines.
pub struct Lines {
    of: Vec<u32>,
    boxes: Vec<Block>,
}

impl Lines {
    /// Maximum number of words accepted.
    pub const WORDS: usize = 16_384;

    /// Groups consecutive word boxes that share a line; `None` if there are too many words or a box is out of range.
    pub fn group(words: &[Block]) -> Option<Lines> {
        if words.len() > Self::WORDS || !words.iter().all(Block::sound) {
            return None;
        }
        let mut lines = Lines::default();
        for word in words {
            match lines.boxes.last_mut() {
                Some(line) if line.shares_line(word) => *line = line.union(word),
                _ => lines.boxes.push(*word),
            }
            lines.of.push(lines.boxes.len() as u32 - 1);
        }
        Some(lines)
    }

    /// Line index of each word, in input order.
    pub fn of(&self) -> &[u32] {
        &self.of
    }

    /// Bounding box of each line, in pixels.
    pub fn boxes(&self) -> &[Block] {
        &self.boxes
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// A layout element for FLIP transitions, with its box in pixels.
pub struct Node {
    /// Identifier, unique within one layout.
    pub id: u32,
    /// Id of the parent node, if any.
    pub parent: Option<u32>,
    /// Box of the node.
    pub block: Block,
}

impl Node {
    /// Creates a node without a parent.
    pub const fn new(id: u32, block: Block) -> Node {
        Node {
            id,
            parent: None,
            block,
        }
    }

    /// Sets the parent node id.
    pub const fn within(mut self, parent: u32) -> Node {
        self.parent = Some(parent);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// Bit set describing how a node changed between two layouts.
pub struct Change(u8);

impl Change {
    /// No change.
    pub const NONE: Change = Change(0);
    /// Node exists only in the new layout.
    pub const ENTERED: Change = Change(1);
    /// Node exists only in the old layout.
    pub const LEFT: Change = Change(1 << 1);
    /// Position changed.
    pub const MOVED: Change = Change(1 << 2);
    /// Size changed.
    pub const RESIZED: Change = Change(1 << 3);
    /// Parent changed.
    pub const REPARENTED: Change = Change(1 << 4);

    /// True if every bit of `other` is set; false for `NONE`.
    pub fn contains(self, other: Change) -> bool {
        other.0 != 0 && self.0 & other.0 == other.0
    }

    fn with(self, other: Change, applies: bool) -> Change {
        if applies {
            Change(self.0 | other.0)
        } else {
            self
        }
    }

    fn between(before: &Node, after: &Node) -> Change {
        let (a, b) = (before.block, after.block);
        Change::NONE
            .with(Change::MOVED, a.x != b.x || a.y != b.y)
            .with(Change::RESIZED, a.width != b.width || a.height != b.height)
            .with(Change::REPARENTED, before.parent != after.parent)
    }
}

#[derive(Clone, Copy, Debug)]
/// FLIP layout transition between two node lists.
pub struct FlipSpec<'a> {
    /// Layout at progress 0.
    pub before: &'a [Node],
    /// Layout at progress 1.
    pub after: &'a [Node],
    /// Transition progress, 0..1.
    pub progress: Feed,
    /// Earlier flip whose current positions are the starting point, if any.
    pub previous: Option<Handle>,
}

impl<'a> FlipSpec<'a> {
    /// Creates a flip that starts from the `before` layout.
    pub const fn new(before: &'a [Node], after: &'a [Node], progress: Feed) -> Self {
        Self {
            before,
            after,
            progress,
            previous: None,
        }
    }

    /// Starts from the current positions of an earlier flip, for interrupted transitions.
    pub const fn continuing(mut self, previous: Handle) -> Self {
        self.previous = Some(previous);
        self
    }
}

#[derive(Clone, Copy, Debug)]
/// A node in a running flip, with its start, end and current box.
pub struct FlipNode {
    id: u32,
    change: Change,
    parent: Option<usize>,
    owner: Option<u32>,
    first: Block,
    last: Block,
    seen: Block,
}

impl FlipNode {
    /// Node identifier.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// How the node changed between the two layouts.
    pub fn change(&self) -> Change {
        self.change
    }

    /// Box at progress 0.
    pub fn first(&self) -> Block {
        self.first
    }

    /// Box at progress 1.
    pub fn last(&self) -> Block {
        self.last
    }

    /// Box at the most recently evaluated progress.
    pub fn seen(&self) -> Block {
        self.seen
    }
}

#[derive(Debug)]
struct Flip {
    nodes: Vec<FlipNode>,
    values: Vec<f64>,
}

impl Flip {
    const NODES: usize = 4096;
    const THIN: f64 = 1e-6;
    const OVERSHOOT: f64 = 16.0;

    fn index(nodes: &[Node]) -> Option<HashMap<u32, usize>> {
        if nodes.len() > Self::NODES || !nodes.iter().all(|node| node.block.sound()) {
            return None;
        }
        let mut index = HashMap::with_capacity(nodes.len());
        for (at, node) in nodes.iter().enumerate() {
            if index.insert(node.id, at).is_some() {
                return None;
            }
        }
        Self::rooted(nodes, &index).then_some(index)
    }

    fn rooted(nodes: &[Node], index: &HashMap<u32, usize>) -> bool {
        let mut marks = vec![0u8; nodes.len()];
        let mut trail = Vec::new();
        for start in 0..nodes.len() {
            let mut next = Some(start);
            while let Some(at) = next {
                match marks[at] {
                    0 => {
                        marks[at] = 1;
                        trail.push(at);
                        next = match nodes[at].parent {
                            Some(parent) => match index.get(&parent) {
                                Some(found) => Some(*found),
                                None => return false,
                            },
                            None => None,
                        };
                    }
                    1 => return false,
                    _ => next = None,
                }
            }
            for at in trail.drain(..) {
                marks[at] = 2;
            }
        }
        true
    }

    fn new(spec: &FlipSpec<'_>, previous: Option<&Flip>) -> Option<Flip> {
        let before = Self::index(spec.before)?;
        let after = Self::index(spec.after)?;
        let running: Vec<Node> = previous
            .into_iter()
            .flat_map(|flip| &flip.nodes)
            .filter(|node| !node.change.contains(Change::LEFT))
            .map(|node| Node {
                id: node.id,
                parent: node.owner,
                block: node.seen,
            })
            .collect();
        let current: HashMap<u32, usize> = running
            .iter()
            .enumerate()
            .map(|(at, node)| (node.id, at))
            .collect();
        let earlier = |id: u32| {
            current
                .get(&id)
                .map(|at| running[*at])
                .or_else(|| before.get(&id).map(|at| spec.before[*at]))
        };
        let mut nodes: Vec<FlipNode> = spec
            .after
            .iter()
            .map(|node| {
                let old = earlier(node.id);
                let first = old.map_or(node.block, |old| old.block);
                FlipNode {
                    id: node.id,
                    change: old.map_or(Change::ENTERED, |old| Change::between(&old, node)),
                    parent: node.parent.and_then(|parent| after.get(&parent).copied()),
                    owner: node.parent,
                    first,
                    last: node.block,
                    seen: first,
                }
            })
            .collect();
        let gone = spec
            .before
            .iter()
            .filter(|node| !current.contains_key(&node.id))
            .chain(&running)
            .filter(|node| !after.contains_key(&node.id));
        for node in gone {
            let block = earlier(node.id).map_or(node.block, |old| old.block);
            nodes.push(FlipNode {
                id: node.id,
                change: Change::LEFT,
                parent: None,
                owner: node.parent,
                first: block,
                last: block,
                seen: block,
            });
        }
        Some(Flip {
            values: vec![0.0; 4 * nodes.len()],
            nodes,
        })
    }

    fn ratio(part: f64, whole: f64) -> f64 {
        if whole < Self::THIN {
            1.0
        } else {
            part / whole
        }
    }

    fn play(&mut self, progress: f64) {
        let t = progress.clamp(-Self::OVERSHOOT, 1.0 + Self::OVERSHOOT);
        for node in &mut self.nodes {
            let (a, b) = (node.first, node.last);
            node.seen = Block::new(
                Maths::lerp(a.x, b.x, t),
                Maths::lerp(a.y, b.y, t),
                Maths::lerp(a.width, b.width, t).max(0.0),
                Maths::lerp(a.height, b.height, t).max(0.0),
            );
        }
        for (at, values) in self.values.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let node = self.nodes[at];
            let mut local = node.seen;
            if let Some(parent) = node.parent.map(|parent| self.nodes[parent]) {
                let wide = Self::ratio(parent.seen.width, parent.last.width).max(Self::THIN);
                let high = Self::ratio(parent.seen.height, parent.last.height).max(Self::THIN);
                local = Block::new(
                    parent.last.x + (local.x - parent.seen.x) / wide,
                    parent.last.y + (local.y - parent.seen.y) / high,
                    local.width / wide,
                    local.height / high,
                );
            }
            if t == 1.0 {
                local = node.last;
            }
            values.copy_from_slice(&[
                local.x - node.last.x,
                local.y - node.last.y,
                Self::ratio(local.width, node.last.width),
                Self::ratio(local.height, node.last.height),
            ]);
        }
    }
}

#[derive(Debug)]
enum Craft {
    Trail(Trail),
    Morph(Morph),
    Stroke(Stroke),
    Scramble(Scramble),
    Lines(Lines),
    Flip(Flip),
}

#[derive(Debug)]
/// A live form: a trail, morph, stroke, scramble, line split or flip, re-evaluated when its inputs change.
pub struct Form {
    craft: Craft,
    feeds: [Feed; 2],
    out: Option<Handle>,
    seen: Option<[u64; 2]>,
    revision: u64,
}

impl Form {
    const OUT_WIDTH: usize = 3;

    /// Counter that increases each time the form is re-evaluated.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Morph: interleaved x, y of the blended points. Flip: per node dx, dy, scale x, scale y. Empty otherwise.
    pub fn points(&self) -> &[f64] {
        match &self.craft {
            Craft::Morph(morph) => &morph.mixed,
            Craft::Flip(flip) => &flip.values,
            _ => &[],
        }
    }

    /// Current scramble text; empty for other forms.
    pub fn text(&self) -> &str {
        match &self.craft {
            Craft::Scramble(scramble) => &scramble.text,
            _ => "",
        }
    }

    /// Line grouping for a line-split form; `None` for other forms.
    pub fn lines(&self) -> Option<&Lines> {
        match &self.craft {
            Craft::Lines(lines) => Some(lines),
            _ => None,
        }
    }

    /// Nodes of a flip form; empty for other forms.
    pub fn nodes(&self) -> &[FlipNode] {
        match &self.craft {
            Craft::Flip(flip) => &flip.nodes,
            _ => &[],
        }
    }

    fn room(&self) -> usize {
        match &self.craft {
            Craft::Morph(morph) => morph.mixed.capacity(),
            Craft::Scramble(scramble) => scramble.text.capacity(),
            Craft::Flip(flip) => flip.values.capacity(),
            _ => 0,
        }
    }

    fn pending(&self, lanes: &Lanes) -> Option<[f64; 2]> {
        let inputs = [self.feeds[0].read(lanes)?, self.feeds[1].read(lanes)?];
        (self.seen != Some(inputs.map(f64::to_bits))).then_some(inputs)
    }

    fn evaluate(&mut self, paths: &Slots<Path>, lanes: &mut Lanes) {
        let Some(inputs) = self.pending(lanes) else {
            return;
        };
        let values = match &mut self.craft {
            Craft::Trail(trail) => paths.get(trail.path).map(|path| {
                let station = trail.place(path, inputs[0]);
                [station.spot.x, station.spot.y, station.angle, 0.0]
            }),
            Craft::Morph(morph) => {
                morph.mix(inputs[0]);
                None
            }
            Craft::Stroke(stroke) => Some(stroke.dashes(inputs[0], inputs[1])),
            Craft::Scramble(scramble) => {
                scramble.show(inputs[0]);
                None
            }
            Craft::Lines(_) => None,
            Craft::Flip(flip) => {
                flip.play(inputs[0]);
                None
            }
        };
        if let (Some(out), Some(values)) = (self.out, values) {
            for (channel, value) in values.into_iter().enumerate() {
                lanes.put(out, channel, value);
            }
        }
        self.seen = Some(inputs.map(f64::to_bits));
        self.revision += 1;
    }
}

#[derive(Clone, Copy, Debug)]
/// Commands accepted by the shapes layer.
pub enum FormCommand<'a> {
    /// Adds a path from SVG path text and a flattening tolerance in pixels.
    Path(&'a str, f64),
    /// Adds a path from absolute steps and a flattening tolerance in pixels.
    Steps(&'a [PathStep], f64),
    /// Removes a path.
    Discard(Handle),
    /// Adds a trail form.
    Trail(TrailSpec),
    /// Adds a morph form.
    Morph(MorphSpec),
    /// Adds a stroke form.
    Stroke(StrokeSpec),
    /// Adds a text scramble form.
    Scramble(&'a ScrambleSpec<'a>),
    /// Adds a line split form from word boxes.
    Lines(&'a [Block]),
    /// Adds a flip form.
    Flip(&'a FlipSpec<'a>),
    /// Removes a form.
    Remove(Handle),
}

impl FormCommand<'_> {
    /// Command name in the `area.verb` scheme, such as `path.add` or `form.trail`.
    pub fn name(&self) -> &'static str {
        match self {
            FormCommand::Path(..) | FormCommand::Steps(..) => "path.add",
            FormCommand::Discard(_) => "path.remove",
            FormCommand::Trail(_) => "form.trail",
            FormCommand::Morph(_) => "form.morph",
            FormCommand::Stroke(_) => "form.stroke",
            FormCommand::Scramble(_) => "form.scramble",
            FormCommand::Lines(_) => "form.lines",
            FormCommand::Flip(_) => "form.flip",
            FormCommand::Remove(_) => "form.remove",
        }
    }

    /// True if all numbers in the command are finite and counts are within limits.
    pub fn finite(&self) -> bool {
        match self {
            FormCommand::Path(_, tolerance) => tolerance.is_finite(),
            FormCommand::Steps(steps, tolerance) => {
                tolerance.is_finite()
                    && steps.len() <= Path::POINTS
                    && steps.iter().all(PathStep::finite)
            }
            FormCommand::Trail(spec) => spec.progress.finite() && spec.offset.is_finite(),
            FormCommand::Morph(spec) => spec.progress.finite(),
            FormCommand::Stroke(spec) => {
                spec.length.is_finite()
                    && spec.scale.is_finite()
                    && spec.from.finite()
                    && spec.to.finite()
            }
            FormCommand::Scramble(spec) => spec.progress.finite() && spec.settle.is_finite(),
            FormCommand::Lines(words) => {
                words.len() <= Lines::WORDS && words.iter().all(Block::sound)
            }
            FormCommand::Flip(spec) => {
                spec.progress.finite()
                    && [spec.before, spec.after].iter().all(|nodes| {
                        nodes.len() <= Flip::NODES && nodes.iter().all(|node| node.block.sound())
                    })
            }
            FormCommand::Discard(_) | FormCommand::Remove(_) => true,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Forms {
    paths: Slots<Path>,
    forms: Slots<Form>,
}

impl Forms {
    pub const PATHS: usize = 4096;
    pub const LIMIT: usize = 4096;

    pub(crate) const fn new() -> Self {
        Self {
            paths: Slots::new(Self::PATHS),
            forms: Slots::new(Self::LIMIT),
        }
    }

    pub(crate) fn dispatch(&mut self, command: FormCommand<'_>, lanes: &mut Lanes) -> Reply {
        match command {
            FormCommand::Path(text, tolerance) => self.keep(Path::parse(text, tolerance)),
            FormCommand::Steps(steps, tolerance) => self.keep(Path::build(steps, tolerance)),
            FormCommand::Discard(handle) => self.discard(handle),
            FormCommand::Trail(spec) => {
                if self.paths.get(spec.path).is_none() {
                    return Reply::UNKNOWN;
                }
                let craft = Craft::Trail(Trail {
                    path: spec.path,
                    offset: spec.offset,
                });
                let feeds = [spec.progress, Feed::Fixed(0.0)];
                self.admit(feeds, Some(spec.out), lanes, Some(craft))
            }
            FormCommand::Morph(spec) => {
                let (Some(from), Some(to)) = (self.paths.get(spec.from), self.paths.get(spec.to))
                else {
                    return Reply::UNKNOWN;
                };
                let feeds = [spec.progress, Feed::Fixed(0.0)];
                let craft = Morph::new(from, to, spec.points).map(Craft::Morph);
                self.admit(feeds, None, lanes, craft)
            }
            FormCommand::Stroke(spec) => {
                let feeds = [spec.from, spec.to];
                let craft = Stroke::new(spec.length, spec.scale).map(Craft::Stroke);
                self.admit(feeds, Some(spec.out), lanes, craft)
            }
            FormCommand::Scramble(spec) => {
                let feeds = [spec.progress, Feed::Fixed(0.0)];
                let craft = Scramble::new(spec).map(Craft::Scramble);
                self.admit(feeds, None, lanes, craft)
            }
            FormCommand::Lines(words) => {
                let feeds = [Feed::Fixed(0.0); 2];
                let craft = Lines::group(words).map(Craft::Lines);
                self.admit(feeds, None, lanes, craft)
            }
            FormCommand::Flip(spec) => self.flip(spec, lanes),
            FormCommand::Remove(handle) => match self.forms.remove(handle) {
                Some(_) => Reply::NONE,
                None => Reply::UNKNOWN,
            },
        }
    }

    fn flip(&mut self, spec: &FlipSpec<'_>, lanes: &mut Lanes) -> Reply {
        let previous = match spec.previous {
            Some(handle) => match self.forms.get(handle).map(|form| &form.craft) {
                Some(Craft::Flip(flip)) => Some(flip),
                Some(_) => return Reply::REJECTED,
                None => return Reply::UNKNOWN,
            },
            None => None,
        };
        let feeds = [spec.progress, Feed::Fixed(0.0)];
        let wiring = self.wiring(feeds, None, lanes);
        if !wiring.is_none() {
            return wiring;
        }
        let Some(flip) = Flip::new(spec, previous) else {
            return Reply::REJECTED;
        };
        if let Some(handle) = spec.previous {
            self.forms.remove(handle);
        }
        self.admit(feeds, None, lanes, Some(Craft::Flip(flip)))
    }

    fn keep(&mut self, path: Result<Path, Invalid>) -> Reply {
        match path.ok().and_then(|path| self.paths.insert(path)) {
            Some(handle) => Reply::created(handle.raw()),
            None => Reply::REJECTED,
        }
    }

    fn discard(&mut self, handle: Handle) -> Reply {
        let used = self.living().any(|form| match &form.craft {
            Craft::Trail(trail) => trail.path == handle,
            _ => false,
        });
        if used {
            return Reply::REJECTED;
        }
        match self.paths.remove(handle) {
            Some(_) => Reply::NONE,
            None => Reply::UNKNOWN,
        }
    }

    fn living(&self) -> impl Iterator<Item = &Form> {
        (0..self.forms.span()).filter_map(|index| self.forms.peek(index))
    }

    fn wiring(&self, feeds: [Feed; 2], out: Option<Handle>, lanes: &Lanes) -> Reply {
        for feed in feeds {
            if let Feed::Lane(lane, _) = feed {
                if lanes.kind(lane).is_none() {
                    return Reply::UNKNOWN;
                }
                if feed.read(lanes).is_none() {
                    return Reply::REJECTED;
                }
            }
        }
        if let Some(out) = out {
            let Some(kind) = lanes.kind(out) else {
                return Reply::UNKNOWN;
            };
            if kind.width() < Form::OUT_WIDTH {
                return Reply::REJECTED;
            }
        }
        let reads = |feeds: [Feed; 2], lane: Handle| feeds.iter().any(|f| f.lane() == Some(lane));
        let looped = out.is_some_and(|out| {
            reads(feeds, out)
                || self
                    .living()
                    .any(|form| form.out == Some(out) || reads(form.feeds, out))
        }) || self
            .living()
            .any(|form| form.out.is_some_and(|other| reads(feeds, other)));
        if looped { Reply::REJECTED } else { Reply::NONE }
    }

    fn admit(
        &mut self,
        feeds: [Feed; 2],
        out: Option<Handle>,
        lanes: &mut Lanes,
        craft: Option<Craft>,
    ) -> Reply {
        let wiring = self.wiring(feeds, out, lanes);
        if !wiring.is_none() {
            return wiring;
        }
        let Some(craft) = craft else {
            return Reply::REJECTED;
        };
        let form = Form {
            craft,
            feeds,
            out,
            seen: None,
            revision: 0,
        };
        let Some(handle) = self.forms.insert(form) else {
            return Reply::REJECTED;
        };
        if let Some(form) = self.forms.at_mut(handle.index() as usize) {
            form.evaluate(&self.paths, lanes);
        }
        Reply::created(handle.raw())
    }

    pub(crate) fn frame(&mut self, lanes: &mut Lanes) {
        for index in 0..self.forms.span() {
            if let Some(form) = self.forms.at_mut(index) {
                form.evaluate(&self.paths, lanes);
            }
        }
    }

    pub(crate) fn stale(&self, lanes: &Lanes) -> bool {
        self.living().any(|form| form.pending(lanes).is_some())
    }

    pub(crate) fn path(&self, handle: Handle) -> Option<&Path> {
        self.paths.get(handle)
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&Form> {
        self.forms.get(handle)
    }

    pub(crate) fn capacity(&self) -> usize {
        self.living().map(Form::room).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::{Kind, LaneCommand, Random};

    fn path(text: &str) -> Path {
        Path::parse(text, Path::TOLERANCE).unwrap_or_else(|_| panic!("Pfad {text}"))
    }

    fn near(actual: f64, expected: f64, relative: f64) {
        assert!(
            (actual - expected).abs() <= relative * expected.abs().max(1e-12),
            "{actual} statt {expected}"
        );
    }

    fn spot(station: Station, x: f64, y: f64, slack: f64) {
        assert!(
            (station.spot.x - x).abs() <= slack && (station.spot.y - y).abs() <= slack,
            "{station:?} statt {x}/{y}"
        );
    }

    struct Bench {
        lanes: Lanes,
        forms: Forms,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                lanes: Lanes::new(),
                forms: Forms::new(),
            }
        }

        fn lane(&mut self, width: u8, first: f64) -> Handle {
            let reply = self.lanes.dispatch(LaneCommand::Add {
                target: 0,
                property: 0,
                kind: Kind::Vector(width),
                start: [first, 0.0, 0.0, 0.0],
            });
            reply.handle().expect("Spur")
        }

        fn set(&mut self, lane: Handle, value: [f64; 4]) {
            self.lanes.dispatch(LaneCommand::Set(lane, value));
        }

        fn send(&mut self, command: FormCommand<'_>) -> Reply {
            if command.finite() {
                self.forms.dispatch(command, &mut self.lanes)
            } else {
                Reply::REJECTED
            }
        }

        fn make(&mut self, command: FormCommand<'_>) -> Handle {
            self.send(command).handle().expect("Form")
        }

        fn path(&mut self, text: &str) -> Handle {
            self.make(FormCommand::Path(text, Path::TOLERANCE))
        }

        fn frame(&mut self) {
            self.lanes.begin_frame();
            self.forms.frame(&mut self.lanes);
            self.lanes.end_frame();
        }

        fn value(&self, lane: Handle) -> [f64; 4] {
            self.lanes.value(lane).expect("Wert")
        }

        fn points(&self, form: Handle) -> Vec<f64> {
            self.forms.get(form).expect("Form").points().to_vec()
        }

        fn revision(&self, form: Handle) -> u64 {
            self.forms.get(form).expect("Form").revision()
        }
    }

    fn close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() <= 1e-9),
            "{actual:?} statt {expected:?}"
        );
    }

    #[test]
    fn trail_clamps_open_paths_and_wraps_closed_ones() {
        let mut bench = Bench::new();
        let open = bench.path("M0 0 H10");
        let closed = bench.path("M0 0 H10 V10 H0 Z");
        let progress = bench.lane(1, 0.5);
        let (a, b) = (bench.lane(3, 0.0), bench.lane(4, 0.0));
        let feed = Feed::Lane(progress, 0);
        bench.make(FormCommand::Trail(TrailSpec::new(open, feed, a)));
        bench.make(FormCommand::Trail(
            TrailSpec::new(closed, feed, b).shifted(0.3125),
        ));
        close(&bench.value(a), &[5.0, 0.0, 0.0, 0.0]);
        close(&bench.value(b), &[0.0, 7.5, -90.0, 0.0]);
        for (value, open_x, closed_at) in [
            (-0.5, 0.0, [0.0, 7.5, -90.0]),
            (2.0, 10.0, [10.0, 2.5, 90.0]),
            (1.125, 10.0, [10.0, 7.5, 90.0]),
            (-1.25, 0.0, [2.5, 0.0, 0.0]),
        ] {
            bench.set(progress, [value, 0.0, 0.0, 0.0]);
            bench.frame();
            close(&bench.value(a), &[open_x, 0.0, 0.0, 0.0]);
            close(
                &bench.value(b),
                &[closed_at[0], closed_at[1], closed_at[2], 0.0],
            );
        }
        for value in [1e308, -1e308] {
            bench.set(progress, [value, 0.0, 0.0, 0.0]);
            bench.frame();
            assert!(bench.value(b).iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn evaluators_work_only_on_change() {
        let mut bench = Bench::new();
        let path = bench.path("M0 0 H10");
        let progress = bench.lane(2, 0.0);
        let out = bench.lane(3, 7.0);
        let trail = bench.make(FormCommand::Trail(TrailSpec::new(
            path,
            Feed::Lane(progress, 0),
            out,
        )));
        assert_eq!(bench.revision(trail), 1);
        bench.frame();
        assert!(!bench.forms.stale(&bench.lanes));
        bench.frame();
        assert!(bench.lanes.changed().is_empty());
        bench.set(progress, [0.0, 3.0, 0.0, 0.0]);
        assert!(!bench.forms.stale(&bench.lanes));
        bench.set(progress, [0.5, 3.0, 0.0, 0.0]);
        assert!(bench.forms.stale(&bench.lanes));
        bench.frame();
        assert_eq!(bench.revision(trail), 2);
        assert!(bench.lanes.changed().contains(&out.index()));
        bench.lanes.dispatch(LaneCommand::Remove(progress));
        assert!(!bench.forms.stale(&bench.lanes));
        bench.frame();
        assert_eq!(bench.revision(trail), 2);
    }

    #[test]
    fn degenerate_shapes_stay_finite() {
        let mut bench = Bench::new();
        let dot = bench.path("M3 4");
        let line = bench.path("M0 0 H10");
        let corner = bench.path("M0 0 H10 L0 0");
        let progress = bench.lane(1, 0.5);
        let feed = Feed::Lane(progress, 0);
        let outs = [bench.lane(3, 0.0), bench.lane(3, 0.0), bench.lane(4, 0.0)];
        bench.make(FormCommand::Trail(TrailSpec::new(dot, feed, outs[0])));
        bench.make(FormCommand::Trail(TrailSpec::new(corner, feed, outs[1])));
        bench.make(FormCommand::Stroke(StrokeSpec::new(0.0, feed, outs[2])));
        let morphs = [(dot, dot), (dot, line), (line, line), (corner, dot)]
            .map(|(from, to)| bench.make(FormCommand::Morph(MorphSpec::new(from, to, feed))));
        let same = bench.points(morphs[2]);
        for value in [0.0, 0.5, 1.0, -3.0, 9.0, 1e308, -1e308] {
            bench.set(progress, [value, 0.0, 0.0, 0.0]);
            bench.frame();
            for out in outs {
                assert!(bench.value(out).iter().all(|v| v.is_finite()), "{value}");
            }
            for morph in morphs {
                assert!(bench.points(morph).iter().all(|v| v.is_finite()), "{value}");
            }
            close(&bench.points(morphs[2]), &same);
            close(&bench.value(outs[0])[..3], &[3.0, 4.0, 0.0]);
        }
        assert!(bench.points(morphs[0]).chunks(2).all(|p| p == [3.0, 4.0]));
    }

    #[test]
    fn morph_ends_exactly_and_aligns_start_and_winding() {
        let mut bench = Bench::new();
        let square = bench.path("M0 0 H10 V10 H0 Z");
        let turned = bench.path("M10 10 V0 H0 V10 Z");
        let shifted = bench.path("M110 10 H100 V0 H110 Z");
        let progress = bench.lane(1, 0.0);
        let feed = Feed::Lane(progress, 0);
        let same = bench.make(FormCommand::Morph(
            MorphSpec::new(square, turned, feed).sampled(40),
        ));
        let moved = bench.make(FormCommand::Morph(
            MorphSpec::new(square, shifted, feed).sampled(200),
        ));
        let start = bench.points(same);
        let origin = bench.points(moved);
        assert_eq!((start.len(), origin.len()), (80, 400));
        for value in [0.5, 1.0] {
            bench.set(progress, [value, 0.0, 0.0, 0.0]);
            bench.frame();
            close(&bench.points(same), &start);
            let expected: Vec<f64> = origin
                .iter()
                .enumerate()
                .map(|(index, v)| {
                    if index % 2 == 0 {
                        v + 100.0 * value
                    } else {
                        *v
                    }
                })
                .collect();
            close(&bench.points(moved), &expected);
        }
        let forward = bench.path("M0 0 H10");
        let backward = bench.path("M10 5 H0");
        let open = bench.make(FormCommand::Morph(
            MorphSpec::new(forward, backward, Feed::Fixed(1.0)).sampled(3),
        ));
        close(&bench.points(open), &[0.0, 5.0, 5.0, 5.0, 10.0, 5.0]);
        let far = bench.path("M1 7 L3 9");
        let near_end = bench.make(FormCommand::Morph(
            MorphSpec::new(forward, far, Feed::Fixed(0.0)).sampled(2),
        ));
        close(&bench.points(near_end), &[0.0, 0.0, 10.0, 0.0]);
    }

    #[test]
    fn morph_reuses_its_buffer() {
        let mut bench = Bench::new();
        let from = bench.path("M0 0 C0 50 50 50 50 0 Z");
        let to = bench.path("M0 0 H50 V50 H0 Z");
        let progress = bench.lane(1, 0.0);
        let morph = bench.make(FormCommand::Morph(
            MorphSpec::new(from, to, Feed::Lane(progress, 0)).sampled(256),
        ));
        let buffer = |bench: &Bench| {
            (
                bench.forms.get(morph).expect("Form").points().as_ptr(),
                bench.forms.capacity(),
            )
        };
        let before = buffer(&bench);
        for step in 0..1000 {
            bench.set(progress, [f64::from(step) / 1000.0, 0.0, 0.0, 0.0]);
            bench.frame();
        }
        assert_eq!(buffer(&bench), before);
        assert_eq!(bench.revision(morph), 1000);
        assert_eq!(bench.send(FormCommand::Discard(from)), Reply::NONE);
    }

    #[test]
    fn stroke_follows_the_reference_rule() {
        let mut bench = Bench::new();
        let ends = bench.lane(2, 0.0);
        let out = bench.lane(4, 0.0);
        bench.make(FormCommand::Stroke(
            StrokeSpec::new(1000.0, Feed::Lane(ends, 1), out).starting(Feed::Lane(ends, 0)),
        ));
        for (from, to, expected) in [
            (0.0, 0.0, [0.0, 0.0, 1010.0, 0.0]),
            (0.0, 0.5, [0.0, 500.0, 510.0, 1.0]),
            (0.25, 0.75, [-250.0, 500.0, 510.0, 1.0]),
            (0.0, 1.0, [0.0, 1000.0, 0.0, 1.0]),
            (1.0, 0.0, [0.0, 1000.0, 0.0, 1.0]),
            (0.5, 0.5, [-500.0, 0.0, 1010.0, 0.0]),
            (-4.0, 7.0, [0.0, 1000.0, 0.0, 1.0]),
        ] {
            bench.set(ends, [from, to, 0.0, 0.0]);
            bench.frame();
            close(&bench.value(out), &expected);
        }
        let scaled = bench.lane(3, 0.0);
        bench.make(FormCommand::Stroke(
            StrokeSpec::new(100.0, Feed::Fixed(0.5), scaled).scaled(2.0),
        ));
        close(&bench.value(scaled), &[0.0, 100.0, 120.0, 0.0]);
    }

    #[test]
    fn evaluators_reject_bad_wiring_and_values() {
        let mut bench = Bench::new();
        let path = bench.path("M0 0 H10");
        let two = bench.path("M0 0 H10 M0 5 H10");
        let progress = bench.lane(1, 0.0);
        let (out, other) = (bench.lane(3, 0.0), bench.lane(3, 0.0));
        let narrow = bench.lane(2, 0.0);
        let gone = bench.lane(3, 0.0);
        bench.lanes.dispatch(LaneCommand::Remove(gone));
        let ghost = bench.path("M0 0");
        bench.send(FormCommand::Discard(ghost));
        let feed = Feed::Lane(progress, 0);
        let trail = |path, feed, out| FormCommand::Trail(TrailSpec::new(path, feed, out));
        for (command, reply) in [
            (trail(ghost, feed, out), Reply::UNKNOWN),
            (trail(path, Feed::Lane(gone, 0), out), Reply::UNKNOWN),
            (trail(path, feed, gone), Reply::UNKNOWN),
            (trail(path, Feed::Lane(progress, 1), out), Reply::REJECTED),
            (trail(path, feed, narrow), Reply::REJECTED),
            (trail(path, Feed::Lane(out, 0), out), Reply::REJECTED),
            (trail(path, Feed::Fixed(f64::NAN), out), Reply::REJECTED),
            (
                FormCommand::Trail(TrailSpec::new(path, feed, out).shifted(f64::INFINITY)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Morph(MorphSpec::new(path, two, feed)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Morph(MorphSpec::new(path, path, feed).sampled(1)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Morph(MorphSpec::new(path, path, feed).sampled(Path::POINTS + 1)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Stroke(StrokeSpec::new(-1.0, feed, out)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Stroke(StrokeSpec::new(1.0, feed, out).scaled(0.0)),
                Reply::REJECTED,
            ),
            (
                FormCommand::Stroke(StrokeSpec::new(1e13, feed, out)),
                Reply::REJECTED,
            ),
            (FormCommand::Remove(ghost), Reply::UNKNOWN),
        ] {
            assert_eq!(bench.send(command), reply, "{command:?}");
        }
        let widest = bench.make(FormCommand::Morph(
            MorphSpec::new(path, path, feed).sampled(Path::POINTS),
        ));
        assert_eq!(bench.points(widest).len(), 2 * Path::POINTS);
        let first = bench.make(trail(path, feed, out));
        assert_eq!(bench.send(trail(path, feed, out)), Reply::REJECTED);
        assert_eq!(
            bench.send(trail(path, Feed::Lane(out, 0), other)),
            Reply::REJECTED
        );
        assert_eq!(bench.send(trail(path, feed, progress)), Reply::REJECTED);
        assert_eq!(bench.send(FormCommand::Discard(path)), Reply::REJECTED);
        assert_eq!(bench.send(FormCommand::Remove(first)), Reply::NONE);
        assert_eq!(bench.send(FormCommand::Remove(first)), Reply::UNKNOWN);
        assert_eq!(bench.send(FormCommand::Discard(path)), Reply::NONE);
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri")]
    fn evaluators_have_a_limit() {
        let mut bench = Bench::new();
        let progress = bench.lane(1, 0.0);
        let feed = Feed::Lane(progress, 0);
        for _ in 0..Forms::LIMIT {
            let out = bench.lane(3, 0.0);
            bench.make(FormCommand::Stroke(StrokeSpec::new(1.0, feed, out)));
        }
        let spare = bench.lane(3, 0.0);
        let one_more = FormCommand::Stroke(StrokeSpec::new(1.0, feed, spare));
        assert_eq!(bench.send(one_more), Reply::REJECTED);
    }

    fn text(bench: &Bench, form: Handle) -> String {
        bench.forms.get(form).expect("Form").text().to_owned()
    }

    #[test]
    fn scramble_runs_from_start_to_end_in_order() {
        let mut bench = Bench::new();
        let progress = bench.lane(1, 0.0);
        let feed = Feed::Lane(progress, 0);
        let spec = ScrambleSpec::new("alt", "neu \u{e4}\u{1f600}", feed)
            .drawn_from("#")
            .settling(0.25, 10);
        let form = bench.make(FormCommand::Scramble(&spec));
        assert_eq!(text(&bench, form), "alt");
        let at = |bench: &mut Bench, value: f64| {
            bench.set(progress, [value, 0.0, 0.0, 0.0]);
            bench.frame();
            text(bench, form)
        };
        assert_eq!(at(&mut bench, 0.1), "#lt");
        assert_eq!(at(&mut bench, 0.5), "ne# ");
        assert_eq!(at(&mut bench, 1.0), "neu \u{e4}\u{1f600}");
        assert_eq!(at(&mut bench, 7.0), "neu \u{e4}\u{1f600}");
        assert_eq!(at(&mut bench, -7.0), "alt");
        let left = Scramble::order(Reveal::Left, 5, 0);
        assert_eq!(left, [0, 1, 2, 3, 4]);
        assert_eq!(Scramble::order(Reveal::Right, 5, 0), [4, 3, 2, 1, 0]);
        assert_eq!(Scramble::order(Reveal::Center, 5, 0), [3, 1, 0, 2, 4]);
        assert_eq!(Scramble::order(Reveal::Center, 4, 0), [2, 0, 1, 3]);
        let mut random = Scramble::order(Reveal::Random, 50, 3);
        assert_ne!(random, Scramble::order(Reveal::Random, 50, 4));
        random.sort_unstable();
        assert_eq!(random, Scramble::order(Reveal::Left, 50, 0));
    }

    #[test]
    fn scramble_is_a_function_of_progress_and_keeps_its_buffer() {
        let mut bench = Bench::new();
        let progress = bench.lane(1, 0.0);
        let long = "\u{1f600}".repeat(Scramble::LIMIT);
        let spec = ScrambleSpec::new("ab cd", &long, Feed::Lane(progress, 0)).seeded(9);
        let form = bench.make(FormCommand::Scramble(&spec));
        let room = bench.forms.capacity();
        let address = bench.forms.get(form).expect("Form").text().as_ptr();
        let mut seen = Vec::new();
        for step in [0.2, 0.6, 0.9, 1.0, 0.0, 0.6, 0.2] {
            bench.set(progress, [step, 0.0, 0.0, 0.0]);
            bench.frame();
            seen.push(text(&bench, form));
        }
        assert_eq!((&seen[0], &seen[1]), (&seen[6], &seen[5]));
        assert_ne!(seen[0], seen[1]);
        assert_eq!(bench.forms.capacity(), room);
        assert_eq!(
            bench.forms.get(form).expect("Form").text().as_ptr(),
            address
        );
    }

    #[test]
    fn scramble_rejects_what_it_cannot_hold() {
        let mut bench = Bench::new();
        let feed = Feed::Fixed(0.5);
        let long = "x".repeat(Scramble::LIMIT + 1);
        let fine = ScrambleSpec::new("a", "b", feed);
        for spec in [
            ScrambleSpec::new(&long, "b", feed),
            ScrambleSpec::new("a", &long, feed),
            fine.drawn_from(""),
            fine.drawn_from(&long),
            fine.settling(0.0, 1),
            fine.settling(1.5, 1),
            fine.settling(f64::NAN, 1),
            fine.settling(0.5, Scramble::CHURN + 1),
        ] {
            assert_eq!(bench.send(FormCommand::Scramble(&spec)), Reply::REJECTED);
        }
        let empty = ScrambleSpec::new("", "", feed);
        let form = bench.make(FormCommand::Scramble(&empty));
        assert_eq!(text(&bench, form), "");
        bench.make(FormCommand::Scramble(&fine.settling(1.0, 0)));
    }

    #[test]
    fn lines_group_words_by_vertical_overlap() {
        let mut bench = Bench::new();
        let word = |x: f64, y: f64, height: f64| Block::new(x, y, 30.0, height);
        let words = [
            word(0.0, 0.0, 20.0),
            word(40.0, 2.0, 16.0),
            word(80.0, -6.0, 30.0),
            word(0.0, 24.0, 20.0),
            word(40.0, 30.0, 0.0),
            word(0.0, 60.0, 20.0),
        ];
        let form = bench.make(FormCommand::Lines(&words));
        let lines = bench.forms.get(form).and_then(Form::lines).expect("Zeilen");
        assert_eq!(lines.of(), [0, 0, 0, 1, 1, 2]);
        assert_eq!(lines.boxes()[0], Block::new(0.0, -6.0, 110.0, 30.0));
        assert!(!bench.forms.stale(&bench.lanes));
        let none = Lines::group(&[]).expect("leer");
        assert!(none.of().is_empty() && none.boxes().is_empty());
        let many = vec![Block::default(); Lines::WORDS + 1];
        assert!(Lines::group(&many).is_none());
        for bad in [
            Block::new(f64::NAN, 0.0, 1.0, 1.0),
            Block::new(0.0, 0.0, -1.0, 1.0),
            Block::new(0.0, 2e9, 1.0, 1.0),
            Block::new(0.0, 0.0, 1.0, f64::INFINITY),
        ] {
            assert_eq!(bench.send(FormCommand::Lines(&[bad])), Reply::REJECTED);
        }
    }

    fn block(x: f64, y: f64, width: f64, height: f64) -> Block {
        Block::new(x, y, width, height)
    }

    fn painted(nodes: &[FlipNode], values: &[f64], at: usize) -> Block {
        let mut area = nodes[at].last();
        let mut next = Some(at);
        while let Some(index) = next {
            let origin = nodes[index].last();
            let v = &values[4 * index..4 * index + 4];
            area = block(
                origin.x + v[0] + v[2] * (area.x - origin.x),
                origin.y + v[1] + v[3] * (area.y - origin.y),
                v[2] * area.width,
                v[3] * area.height,
            );
            next = nodes[index].parent;
        }
        area
    }

    fn matches(actual: Block, expected: Block) {
        close(
            &[actual.x, actual.y, actual.width, actual.height],
            &[expected.x, expected.y, expected.width, expected.height],
        );
    }

    fn shown(bench: &Bench, form: Handle, id: u32) -> Block {
        let flip = bench.forms.get(form).expect("Flip");
        let at = flip
            .nodes()
            .iter()
            .position(|n| n.id() == id)
            .expect("Knoten");
        painted(flip.nodes(), flip.points(), at)
    }

    fn family() -> ([Node; 4], [Node; 4]) {
        (
            [
                Node::new(1, block(0.0, 0.0, 100.0, 100.0)),
                Node::new(2, block(10.0, 10.0, 20.0, 20.0)).within(1),
                Node::new(3, block(12.0, 12.0, 4.0, 4.0)).within(2),
                Node::new(4, block(500.0, 0.0, 10.0, 10.0)),
            ],
            [
                Node::new(3, block(260.0, 130.0, 12.0, 4.0)).within(2),
                Node::new(1, block(200.0, 100.0, 400.0, 50.0)),
                Node::new(2, block(250.0, 120.0, 40.0, 30.0)).within(1),
                Node::new(5, block(0.0, 900.0, 10.0, 10.0)).within(1),
            ],
        )
    }

    #[test]
    fn flip_classifies_and_counter_scales_children() {
        let mut bench = Bench::new();
        let (before, after) = family();
        let progress = bench.lane(1, 0.0);
        let spec = FlipSpec::new(&before, &after, Feed::Lane(progress, 0));
        let flip = bench.make(FormCommand::Flip(&spec));
        let nodes = bench.forms.get(flip).expect("Flip").nodes().to_vec();
        assert_eq!(
            nodes.iter().map(FlipNode::id).collect::<Vec<_>>(),
            [3, 1, 2, 5, 4]
        );
        for node in &nodes[..3] {
            assert!(node.change().contains(Change::MOVED));
            assert!(!node.change().contains(Change::REPARENTED));
        }
        assert!(nodes[1].change().contains(Change::RESIZED));
        assert_eq!(nodes[3].change(), Change::ENTERED);
        assert_eq!(nodes[4].change(), Change::LEFT);
        for t in [0.0, 0.25, 0.5, 0.9, 1.0] {
            bench.set(progress, [t, 0.0, 0.0, 0.0]);
            bench.frame();
            for (id, old, new) in [
                (1, before[0], after[1]),
                (2, before[1], after[2]),
                (3, before[2], after[0]),
            ] {
                let (a, b) = (old.block, new.block);
                let mix = |x, y| Maths::lerp(x, y, t);
                matches(
                    shown(&bench, flip, id),
                    block(
                        mix(a.x, b.x),
                        mix(a.y, b.y),
                        mix(a.width, b.width),
                        mix(a.height, b.height),
                    ),
                );
            }
            matches(shown(&bench, flip, 4), before[3].block);
        }
        let rest = bench.points(flip);
        assert!(
            rest.chunks(4).all(|v| v == [0.0, 0.0, 1.0, 1.0]),
            "{rest:?}"
        );
        let moved = [Node::new(2, block(0.0, 0.0, 1.0, 1.0)), before[0]];
        let spec = FlipSpec::new(&before[..2], &moved, Feed::Fixed(1.0));
        let other = bench.make(FormCommand::Flip(&spec));
        let change = bench.forms.get(other).expect("Flip").nodes()[0].change();
        assert!(change.contains(Change::REPARENTED));
    }

    #[test]
    fn an_interrupted_flip_starts_where_it_is() {
        let mut bench = Bench::new();
        let (before, after) = family();
        let progress = bench.lane(1, 0.0);
        let feed = Feed::Lane(progress, 0);
        let first = bench.make(FormCommand::Flip(&FlipSpec::new(&before, &after, feed)));
        bench.set(progress, [0.4, 0.0, 0.0, 0.0]);
        bench.frame();
        let held: Vec<Block> = [1, 2, 3].map(|id| shown(&bench, first, id)).to_vec();
        bench.set(progress, [0.0; 4]);
        let target = [before[0], before[1], before[2]];
        let spec = FlipSpec::new(&[], &target, feed).continuing(first);
        let second = bench.make(FormCommand::Flip(&spec));
        assert!(bench.forms.get(first).is_none());
        for (id, expected) in [1, 2, 3].into_iter().zip(&held) {
            matches(shown(&bench, second, id), *expected);
        }
        let flip = bench.forms.get(second).expect("Flip");
        assert!(flip.nodes()[3..].iter().all(|n| n.change() == Change::LEFT));
        assert_eq!(flip.nodes().len(), 4);
        bench.set(progress, [1.0, 0.0, 0.0, 0.0]);
        bench.frame();
        matches(shown(&bench, second, 2), before[1].block);
    }

    #[test]
    fn flip_rejects_nonsense_and_survives_flat_boxes() {
        let mut bench = Bench::new();
        let unit = block(0.0, 0.0, 1.0, 1.0);
        let feed = Feed::Fixed(0.5);
        let one = [Node::new(1, unit)];
        let many: Vec<Node> = (0..=Flip::NODES as u32)
            .map(|id| Node::new(id, unit))
            .collect();
        let bad: [&[Node]; 6] = [
            &[Node::new(1, unit), Node::new(1, unit)],
            &[Node::new(1, unit).within(1)],
            &[Node::new(1, unit).within(2), Node::new(2, unit).within(1)],
            &[Node::new(1, unit).within(9)],
            &[Node::new(1, block(0.0, 0.0, -1.0, 1.0))],
            &many,
        ];
        let keep = bench.make(FormCommand::Flip(&FlipSpec::new(&one, &one, feed)));
        for nodes in bad {
            for spec in [
                FlipSpec::new(nodes, &one, feed),
                FlipSpec::new(&one, nodes, feed).continuing(keep),
            ] {
                assert_eq!(bench.send(FormCommand::Flip(&spec)), Reply::REJECTED);
                assert!(bench.forms.get(keep).is_some());
            }
        }
        let path = bench.path("M0 0 H1");
        let progress = bench.lane(1, 0.0);
        let out = bench.lane(3, 0.0);
        let trail = bench.make(FormCommand::Trail(TrailSpec::new(path, feed, out)));
        let spec = FlipSpec::new(&one, &one, feed);
        assert_eq!(
            bench.send(FormCommand::Flip(&spec.continuing(trail))),
            Reply::REJECTED
        );
        bench.send(FormCommand::Remove(keep));
        assert_eq!(
            bench.send(FormCommand::Flip(&spec.continuing(keep))),
            Reply::UNKNOWN
        );
        let flat = [
            Node::new(1, block(0.0, 0.0, 0.0, 1e-300)),
            Node::new(2, block(5.0, 5.0, 1e9, 1e-300)).within(1),
        ];
        let tall = [
            Node::new(1, block(-1e9, 1e9, 1e9, 1e9)),
            Node::new(2, block(1e9, -1e9, 0.0, 1e9)).within(1),
        ];
        for (from, to) in [(&flat, &tall), (&tall, &flat)] {
            let spec = FlipSpec::new(from, to, Feed::Lane(progress, 0));
            let flip = bench.make(FormCommand::Flip(&spec));
            for t in [0.0, 0.5, 1.0, -1e300, 1e300] {
                bench.set(progress, [t, 0.0, 0.0, 0.0]);
                bench.frame();
                assert!(bench.points(flip).iter().all(|v| v.is_finite()), "{t}");
            }
        }
    }

    #[test]
    fn line_circle_and_known_curves_have_their_length() {
        near(path("M0 0 L3 4").length(), 5.0, 1e-12);
        near(path("M0 0 C0 100 100 100 100 0").length(), 200.0, 1e-3);
        let parabola = (100.0 * 50_000f64.sqrt() + 5000.0 * (2.0 + 5f64.sqrt()).ln()) / 200.0;
        near(path("M0 0 Q50 100 100 0").length(), parabola, 1e-3);
        for radius in [1.0, 10.0, 100.0, 100_000.0] {
            let text = format!(
                "M {radius} 0 A {radius} {radius} 0 0 1 -{radius} 0 A {radius} {radius} 0 0 1 {radius} 0 Z"
            );
            let tolerance = (radius * 1e-4f64).max(Path::FINEST);
            let circle = Path::parse(&text, tolerance).expect("Kreis");
            near(circle.length(), TAU * radius, 1e-3);
            assert!(circle.closed() && circle.parts() == 1);
            let quarter = circle.at(0.25 * circle.length());
            spot(quarter, 0.0, radius, 2e-3 * radius);
            assert!((quarter.angle.abs() - 180.0).abs() < 2.0, "{quarter:?}");
        }
    }

    #[test]
    fn relative_and_absolute_forms_agree() {
        let absolute = path(
            "M10 10 L30 10 H50 V40 C60 40 70 50 70 60 S80 80 90 80 Q100 80 100 90 T120 100 A20 10 30 0 1 150 110 Z",
        );
        let relative = path(
            "m10,10 l20,0 h20 v30 c10,0 20,10 20,20 s10,20 20,20 q10,0 10,10 t20,10 a20,10 30 0130,10 z",
        );
        near(relative.length(), absolute.length(), 1e-12);
        assert_eq!(relative.points(), absolute.points());
        for step in 0..=50 {
            let at = absolute.length() * f64::from(step) / 50.0;
            let (a, b) = (absolute.at(at), relative.at(at));
            spot(b, a.spot.x, a.spot.y, 1e-9);
        }
        let implicit = path("M0 0 10 0 10 10");
        near(implicit.length(), 20.0, 1e-12);
        near(path("m1 1 2 0 0 2").length(), 4.0, 1e-12);
        near(path("M.5.5L1.5.5").length(), 1.0, 1e-12);
        near(path("M0 0L1e1-0").length(), 10.0, 1e-12);
    }

    #[test]
    fn smooth_commands_reflect_the_last_control() {
        let smooth = path("M0 0 C0 10 10 10 10 0 S20 -10 20 0");
        let spelled = path("M0 0 C0 10 10 10 10 0 C10 -10 20 -10 20 0");
        near(smooth.length(), spelled.length(), 1e-12);
        let smooth = path("M0 0 Q5 10 10 0 T20 0");
        let spelled = path("M0 0 Q5 10 10 0 Q15 -10 20 0");
        near(smooth.length(), spelled.length(), 1e-12);
        let lone = path("M0 0 L10 0 S20 10 30 0");
        let spelled = path("M0 0 L10 0 C10 0 20 10 30 0");
        near(lone.length(), spelled.length(), 1e-12);
        let broken = path("M0 0 Q5 10 10 0 L11 0 T20 0");
        let spelled = path("M0 0 Q5 10 10 0 L11 0 Q11 0 20 0");
        near(broken.length(), spelled.length(), 1e-12);
    }

    #[test]
    fn arcs_follow_flags_and_correct_radii() {
        for (flags, middle) in [("0 1", (10.0, -10.0)), ("0 0", (10.0, 10.0))] {
            let arc = path(&format!("M0 0 A10 10 0 {flags} 20 0"));
            spot(arc.at(0.5 * arc.length()), middle.0, middle.1, 0.02);
        }
        let short = path("M10 0 A10 10 0 0 1 0 10");
        let long = path("M10 0 A10 10 0 1 1 0 10");
        near(long.length(), 3.0 * short.length(), 1e-3);
        let grown = path("M0 0 A1 1 0 0 1 20 0");
        near(grown.length(), 10.0 * std::f64::consts::PI, 1e-3);
        near(path("M0 0 A0 5 0 0 1 3 4").length(), 5.0, 1e-12);
        assert_eq!(path("M3 4 A5 5 0 0 1 3 4").length(), 0.0);
    }

    #[test]
    fn large_arcs_keep_the_tolerance() {
        let radius = 100_000.0;
        let arc = Path::parse("M100000 0 A100000 100000 0 0 1 0 100000", 1.0).expect("Bogen");
        for step in 0..=500 {
            let station = arc.at(arc.length() * f64::from(step) / 500.0);
            let off = (station.spot.x.hypot(station.spot.y) - radius).abs();
            assert!(off <= 2.0, "{off} neben dem Kreis");
        }
    }

    #[test]
    fn subpaths_jump_without_length_and_close_returns_home() {
        let two = path("M0 0 L10 0 M100 0 L110 0");
        near(two.length(), 20.0, 1e-12);
        assert_eq!((two.parts(), two.points(), two.closed()), (2, 4, false));
        spot(two.at(10.0), 100.0, 0.0, 1e-12);
        spot(two.at(9.999), 9.999, 0.0, 1e-9);
        let square = path("M0 0 H10 V10 H0 Z");
        near(square.length(), 40.0, 1e-12);
        assert!(square.closed());
        assert!(path("M0 0 H10 V10 H0 Z M5 5").closed());
        spot(square.at(35.0), 0.0, 5.0, 1e-12);
        near(square.at(35.0).angle, -90.0, 1e-12);
        assert!(!path("M0 0 H10 V10 H0 Z L5 5").closed());
        spot(path("M0 0 H10 Z l0 5").at(25.0), 0.0, 5.0, 1e-12);
    }

    #[test]
    fn degenerate_paths_have_a_start_and_no_nan() {
        for text in ["M5 6", "M5 6 L5 6 Z", "M5 6 C5 6 5 6 5 6", "M5 6 M7 8"] {
            let dot = path(text);
            assert_eq!(dot.length(), 0.0, "{text}");
            for distance in [-1.0, 0.0, 1.0, f64::NAN, f64::INFINITY] {
                let station = dot.at(distance);
                assert_eq!((station.spot, station.angle), (Spot::new(5.0, 6.0), 0.0));
            }
        }
        let loop_back = path("M0 0 C100 0 -100 0 0 0");
        assert!(loop_back.length() > 50.0 && loop_back.at(1.0).angle.is_finite());
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri, der Fuzz deckt den Parser ab")]
    fn bad_text_numbers_and_limits_are_rejected() {
        for text in [
            "",
            "  ",
            "L0 0",
            "0 0",
            ",M0 0",
            "M0 0,",
            "M0",
            "M0 0 L1",
            "M0 0 X1 1",
            "M0 0,L1 1",
            "M0 0 Z 1 1",
            "M0,,0",
            "M0 0 L1e999 0",
            "M0 0 L1e10 0",
            "M nan 0",
            "M inf 0",
            "M0 0 A1 1 0 2 0 3 3",
            "M0 0 A1 1 0 0 3 3",
            "M0 0 L1ee 2",
            "M0 0 L . 2",
        ] {
            assert!(Path::parse(text, 0.01).is_err(), "{text:?} angenommen");
        }
        for tolerance in [0.0, -1.0, 1e-7, 1e7, f64::NAN, f64::INFINITY] {
            assert!(Path::parse("M0 0 L1 1", tolerance).is_err(), "{tolerance}");
        }
        assert!(Path::parse("M0 0 C0 1e9 1e9 1e9 1e9 0", Path::FINEST).is_err());
        assert!(Path::build(&[], 0.1).is_err());
        assert!(Path::build(&[PathStep::Line(Spot::default())], 0.1).is_err());
        assert!(
            Path::build(
                &[
                    PathStep::Move(Spot::default()),
                    PathStep::Line(Spot::new(f64::NAN, 0.0))
                ],
                0.1
            )
            .is_err()
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri")]
    fn no_path_exceeds_the_point_limit() {
        let mut steps = vec![PathStep::Move(Spot::default())];
        for index in 1..Path::POINTS {
            steps.push(PathStep::Line(Spot::new(index as f64, 0.0)));
        }
        let full = Path::build(&steps, 0.1).expect("genau an der Grenze");
        assert_eq!(full.points(), Path::POINTS);
        steps.push(PathStep::Line(Spot::new(-1.0, 0.0)));
        assert!(Path::build(&steps, 0.1).is_err());
        let text = format!("M0 0{}", " 1 1 0 0".repeat(Path::POINTS / 2));
        assert!(Path::parse(&text, 0.1).is_err());
        let (mut most, mut refused) = (0, 0);
        for curves in (20..=400).step_by(20) {
            let wavy = format!("M0 0{}", " c0 90 90 90 90 0".repeat(curves));
            match Path::parse(&wavy, 2e-3) {
                Ok(path) => most = most.max(path.points()),
                Err(_) => refused += 1,
            }
        }
        assert!(
            most > Path::POINTS / 2 && most <= Path::POINTS && refused > 0,
            "{most} Punkte, {refused} abgewiesen"
        );
        assert!(Path::parse(&" ".repeat(Path::TEXT + 1), 0.1).is_err());
    }

    #[test]
    #[cfg_attr(miri, ignore = "zu langsam unter Miri, der Fuzz deckt den Parser ab")]
    fn flattening_stays_within_the_tolerance() {
        let mut random = Random::seeded(7.0);
        for _ in 0..200 {
            let mut draw = || Spot::new(random.unit() * 200.0, random.unit() * 200.0);
            let curve = Cubic {
                points: [draw(), draw(), draw(), draw()],
            };
            let [a, b, c, d] = curve.points;
            let flat =
                Path::build(&[PathStep::Move(a), PathStep::Cubic(b, c, d)], 0.5).expect("Kurve");
            let mut dense = 0.0;
            let mut last = a;
            for step in 1..=4000 {
                let t = f64::from(step) / 4000.0;
                let (ab, bc, cd) = (a.toward(b, t), b.toward(c, t), c.toward(d, t));
                let next = ab.toward(bc, t).toward(bc.toward(cd, t), t);
                dense += last.span(next);
                last = next;
                if step % 40 == 0 {
                    let gap = flat
                        .legs
                        .iter()
                        .map(|leg| next.offside(leg.from, leg.to))
                        .fold(f64::INFINITY, f64::min);
                    assert!(gap <= 0.5 + 1e-9, "Abstand {gap}");
                }
            }
            near(flat.length(), dense, 5e-3);
        }
    }
}
