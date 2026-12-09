//! Scrolling: root and nested scrollers, the smooth-scroll engine, snap, scroll-linked watches and layers.
//! Builds on the foundation and is the only source of scroll state.

use crate::base::{
    Animate, Countdown, Cue, Detents, Easing, Gap, Handle, Invalid, Maths, Motion, Reply, Rubber,
    Slots, Spill, Step, Tracker,
};
use std::vec::Drain;

/// Scroll axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Vertical axis (y).
    Vertical,
    /// Horizontal axis (x).
    Horizontal,
}

impl Axis {
    fn of_delta(dx: f64, dy: f64) -> Self {
        if dx.abs() >= dy.abs() {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }

    /// Returns `horizontal` for the horizontal axis and `vertical` for the vertical axis.
    pub fn pick(self, horizontal: f64, vertical: f64) -> f64 {
        match self {
            Axis::Horizontal => horizontal,
            Axis::Vertical => vertical,
        }
    }
}

/// Which gesture directions an engine reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gestures {
    /// Only vertical gestures.
    Vertical,
    /// Only horizontal gestures.
    Horizontal,
    /// Both directions.
    Both,
}

impl Gestures {
    fn along(axis: Axis) -> Self {
        match axis {
            Axis::Vertical => Gestures::Vertical,
            Axis::Horizontal => Gestures::Horizontal,
        }
    }
}

/// Size of the viewport and of the scrollable content, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dimensions {
    /// Viewport width in pixels.
    pub width: f64,
    /// Viewport height in pixels.
    pub height: f64,
    /// Total scrollable content width in pixels.
    pub scroll_width: f64,
    /// Total scrollable content height in pixels.
    pub scroll_height: f64,
}

impl Dimensions {
    /// Builds dimensions from viewport size and scrollable content size, all in pixels.
    pub const fn new(width: f64, height: f64, scroll_width: f64, scroll_height: f64) -> Self {
        Self {
            width,
            height,
            scroll_width,
            scroll_height,
        }
    }

    /// Maximum scroll position on `axis`: content size minus viewport size, in pixels.
    pub fn limit(&self, axis: Axis) -> f64 {
        axis.pick(
            self.scroll_width - self.width,
            self.scroll_height - self.height,
        )
    }

    fn finite(&self) -> bool {
        let size = |value: f64| (value + 0.0).to_bits() < f64::INFINITY.to_bits();
        size(self.width) && size(self.height) && size(self.scroll_width) && size(self.scroll_height)
    }
}

/// Unit of a wheel delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaMode {
    /// Delta is in pixels.
    Pixel,
    /// Delta is in lines (one line is 100/6 pixels).
    Line,
    /// Delta is in viewport pages.
    Page,
}

impl DeltaMode {
    const LINE_HEIGHT: f64 = 100.0 / 6.0;

    fn multiplier(self, size: f64) -> f64 {
        match self {
            DeltaMode::Pixel => 1.0,
            DeltaMode::Line => Self::LINE_HEIGHT,
            DeltaMode::Page => size,
        }
    }
}

/// A raw user input event fed to the scroll engines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// Mouse wheel or trackpad delta.
    Wheel {
        /// Horizontal delta.
        dx: f64,
        /// Vertical delta.
        dy: f64,
        /// Unit of the deltas: pixels, lines or pages.
        mode: DeltaMode,
        /// The control key was held (pinch-zoom on trackpads).
        ctrl: bool,
    },
    /// A touch begins at a point.
    TouchStart {
        /// Horizontal position in pixels.
        x: f64,
        /// Vertical position in pixels.
        y: f64,
    },
    /// The touch moves to a point.
    TouchMove {
        /// Horizontal position in pixels.
        x: f64,
        /// Vertical position in pixels.
        y: f64,
        /// The host may still prevent the native scroll for this move.
        cancelable: bool,
    },
    /// The touch ends; the last move delta is used for inertia.
    TouchEnd,
}

impl Input {
    /// Pixel-mode wheel input with Ctrl released.
    pub const fn wheel(dx: f64, dy: f64) -> Self {
        Input::Wheel {
            dx,
            dy,
            mode: DeltaMode::Pixel,
            ctrl: false,
        }
    }

    fn finite(&self) -> bool {
        match *self {
            Input::Wheel { dx, dy, .. } => dx.is_finite() && dy.is_finite(),
            Input::TouchStart { x, y } | Input::TouchMove { x, y, .. } => {
                x.is_finite() && y.is_finite()
            }
            Input::TouchEnd => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Wheel,
    TouchStart,
    TouchMove,
    TouchEnd,
}

impl Phase {
    fn touch(self) -> bool {
        self != Phase::Wheel
    }
}

#[derive(Clone, Copy, Debug)]
struct Gesture {
    dx: f64,
    dy: f64,
    x: f64,
    y: f64,
    phase: Phase,
    ctrl: bool,
    cancelable: bool,
}

impl Gesture {
    fn finite(&self) -> bool {
        self.dx.is_finite() && self.dy.is_finite()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct VirtualScroll {
    touch_x: f64,
    touch_y: f64,
    last_dx: f64,
    last_dy: f64,
    wheel_multiplier: f64,
    touch_multiplier: f64,
}

impl VirtualScroll {
    fn new(wheel_multiplier: f64, touch_multiplier: f64) -> Self {
        Self {
            wheel_multiplier,
            touch_multiplier,
            ..Self::default()
        }
    }

    fn seed(&mut self, other: &VirtualScroll) {
        self.touch_x = other.touch_x;
        self.touch_y = other.touch_y;
        self.last_dx = other.last_dx;
        self.last_dy = other.last_dy;
    }

    fn read(&mut self, input: Input, viewport: (f64, f64)) -> Gesture {
        match input {
            Input::Wheel { dx, dy, mode, ctrl } => Gesture {
                dx: dx * mode.multiplier(viewport.0) * self.wheel_multiplier,
                dy: dy * mode.multiplier(viewport.1) * self.wheel_multiplier,
                x: 0.0,
                y: 0.0,
                phase: Phase::Wheel,
                ctrl,
                cancelable: true,
            },
            Input::TouchStart { x, y } => {
                self.touch_x = x;
                self.touch_y = y;
                self.last_dx = 0.0;
                self.last_dy = 0.0;
                Gesture {
                    dx: 0.0,
                    dy: 0.0,
                    x,
                    y,
                    phase: Phase::TouchStart,
                    ctrl: false,
                    cancelable: true,
                }
            }
            Input::TouchMove { x, y, cancelable } => {
                let dx = -(x - self.touch_x) * self.touch_multiplier;
                let dy = -(y - self.touch_y) * self.touch_multiplier;
                self.touch_x = x;
                self.touch_y = y;
                self.last_dx = dx;
                self.last_dy = dy;
                Gesture {
                    dx,
                    dy,
                    x,
                    y,
                    phase: Phase::TouchMove,
                    ctrl: false,
                    cancelable,
                }
            }
            Input::TouchEnd => Gesture {
                dx: self.last_dx,
                dy: self.last_dy,
                x: self.touch_x,
                y: self.touch_y,
                phase: Phase::TouchEnd,
                ctrl: false,
                cancelable: true,
            },
        }
    }
}

/// Snapshot of one nested scrollable element on the pointer path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer {
    /// Caller-chosen identifier of the element, also used as the nested scope id.
    pub id: u64,
    /// Bit set of the `PREVENT*`, `OVERFLOW_*`, `OVERSCROLL_AUTO_*` and `EDITABLE` flags.
    pub bits: u16,
    /// Scrollable content width in pixels.
    pub scroll_width: f64,
    /// Scrollable content height in pixels.
    pub scroll_height: f64,
    /// Visible width in pixels.
    pub client_width: f64,
    /// Visible height in pixels.
    pub client_height: f64,
    /// Current horizontal scroll offset in pixels.
    pub scroll_left: f64,
    /// Current vertical scroll offset in pixels.
    pub scroll_top: f64,
}

impl Layer {
    /// The element opts out of smooth scrolling in every direction.
    pub const PREVENT: u16 = 1;
    /// The element opts out of vertical smooth scrolling.
    pub const PREVENT_VERTICAL: u16 = 1 << 1;
    /// The element opts out of horizontal smooth scrolling.
    pub const PREVENT_HORIZONTAL: u16 = 1 << 2;
    /// The element opts out of smooth scrolling for touch input.
    pub const PREVENT_TOUCH: u16 = 1 << 3;
    /// The element opts out of smooth scrolling for wheel input.
    pub const PREVENT_WHEEL: u16 = 1 << 4;
    /// The element scrolls horizontally (overflow-x allows it).
    pub const OVERFLOW_X: u16 = 1 << 5;
    /// The element scrolls vertically (overflow-y allows it).
    pub const OVERFLOW_Y: u16 = 1 << 6;
    /// The element lets horizontal overscroll chain to its parent.
    pub const OVERSCROLL_AUTO_X: u16 = 1 << 7;
    /// The element lets vertical overscroll chain to its parent.
    pub const OVERSCROLL_AUTO_Y: u16 = 1 << 8;
    /// The element is an editable control.
    pub const EDITABLE: u16 = 1 << 9;

    fn has(&self, bit: u16) -> bool {
        self.bits & bit != 0
    }

    fn prevented(&self, axis: Axis, phase: Phase) -> bool {
        self.has(Self::PREVENT)
            || (axis == Axis::Vertical && self.has(Self::PREVENT_VERTICAL))
            || (axis == Axis::Horizontal && self.has(Self::PREVENT_HORIZONTAL))
            || (phase.touch() && self.has(Self::PREVENT_TOUCH))
            || (!phase.touch() && self.has(Self::PREVENT_WHEEL))
    }

    fn scrollable(&self, axis: Axis) -> bool {
        match axis {
            Axis::Horizontal => self.has(Self::OVERFLOW_X) && self.scroll_width > self.client_width,
            Axis::Vertical => self.has(Self::OVERFLOW_Y) && self.scroll_height > self.client_height,
        }
    }

    pub(crate) fn scrolls(&self, dx: f64, dy: f64) -> bool {
        if !(self.scrollable(Axis::Horizontal) || self.scrollable(Axis::Vertical)) {
            return false;
        }
        let axis = Axis::of_delta(dx, dy);
        let (scroll, max, delta, overscroll) = match axis {
            Axis::Horizontal => (
                Maths::round(self.scroll_left),
                Maths::round(self.scroll_width - self.client_width),
                dx,
                self.has(Self::OVERSCROLL_AUTO_X),
            ),
            Axis::Vertical => (
                Maths::round(self.scroll_top),
                Maths::round(self.scroll_height - self.client_height),
                dy,
                self.has(Self::OVERSCROLL_AUTO_Y),
            ),
        };
        if !overscroll && (scroll >= max || scroll <= 0.0) {
            return true;
        }
        let will_scroll = if delta > 0.0 {
            scroll < max
        } else {
            scroll > 0.0
        };
        will_scroll && self.scrollable(axis)
    }

    fn orientation(&self) -> Axis {
        if self.scrollable(Axis::Horizontal) && !self.scrollable(Axis::Vertical) {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }
    }

    fn dimensions(&self) -> Dimensions {
        Dimensions::new(
            self.client_width,
            self.client_height,
            self.scroll_width,
            self.scroll_height,
        )
    }

    pub(crate) fn finite(&self) -> bool {
        self.dimensions().finite() && self.scroll_left.is_finite() && self.scroll_top.is_finite()
    }
}

/// A text selection, given by the positions of its two handles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Selection {
    /// Start handle x position in pixels.
    pub start_x: f64,
    /// Start handle y position in pixels.
    pub start_y: f64,
    /// End handle x position in pixels.
    pub end_x: f64,
    /// End handle y position in pixels.
    pub end_y: f64,
}

impl Selection {
    const HANDLE_RADIUS: f64 = 40.0;

    fn grabs(&self, x: f64, y: f64) -> bool {
        Maths::length(x - self.start_x, y - self.start_y) <= Self::HANDLE_RADIUS
            || Maths::length(x - self.end_x, y - self.end_y) <= Self::HANDLE_RADIUS
    }

    fn finite(&self) -> bool {
        self.start_x.is_finite()
            && self.start_y.is_finite()
            && self.end_x.is_finite()
            && self.end_y.is_finite()
    }
}

/// Stateless URL helpers for anchor links.
pub struct Url;

impl Url {
    fn parts(url: &str) -> Option<(&str, &str, &str)> {
        let (_, rest) = url.split_once("://")?;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..end];
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let tail = &rest[end..];
        let (before, hash) = tail.find('#').map_or((tail, ""), |at| tail.split_at(at));
        let path = before.split('?').next().unwrap_or("");
        Some((host, if path.is_empty() { "/" } else { path }, hash))
    }

    /// Returns the `#fragment` of `href` when it points to the same page as `current`, otherwise `None`. A bare `#` yields `None`.
    pub fn anchor<'a>(current: &str, href: &'a str) -> Option<&'a str> {
        let hash = &href[href.find('#')?..];
        if hash.len() <= 1 {
            return None;
        }
        let (_, host, path) = Self::resolve(current, current)?;
        let (_, link_host, link_path) = Self::resolve(current, href)?;
        (host == link_host && path == link_path).then_some(hash)
    }

    fn scheme(url: &str) -> Option<&str> {
        let (scheme, _) = url.split_once(':')?;
        let mut bytes = scheme.bytes();
        (bytes.next().is_some_and(|byte| byte.is_ascii_alphabetic())
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')))
        .then_some(scheme)
    }

    fn web(scheme: &str) -> bool {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    }

    fn cleaned(href: &str) -> String {
        href.trim_matches(|character: char| character <= ' ')
            .chars()
            .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
            .map(|character| if character == '\\' { '/' } else { character })
            .collect()
    }

    fn origin<'a>(scheme: &str, host: &'a str) -> &'a str {
        let port = if scheme.eq_ignore_ascii_case("http") {
            ":80"
        } else if scheme.eq_ignore_ascii_case("https") {
            ":443"
        } else {
            ""
        };
        if port.is_empty() {
            host
        } else {
            host.strip_suffix(port).unwrap_or(host)
        }
    }

    fn normalized(path: &str) -> String {
        let mut segments: Vec<&str> = Vec::new();
        for segment in path.split('/').skip(1) {
            match segment {
                "." => {}
                ".." => {
                    segments.pop();
                }
                _ => segments.push(segment),
            }
        }
        if path.ends_with("/.") || path.ends_with("/..") {
            segments.push("");
        }
        format!("/{}", segments.join("/"))
    }

    fn resolve(current: &str, href: &str) -> Option<(String, String, String)> {
        let current = Self::cleaned(current);
        let href = Self::cleaned(href);
        let href = href.as_str();
        let scheme = Self::scheme(&current).filter(|scheme| Self::web(scheme))?;
        let (host, path, _) = Self::parts(&current)?;
        let joined = if Self::scheme(href).is_some() {
            href.to_string()
        } else if let Some(rest) = href.strip_prefix("//") {
            format!("{scheme}://{rest}")
        } else if href.starts_with('/') {
            format!("{scheme}://{host}{href}")
        } else if href.is_empty() || href.starts_with('#') || href.starts_with('?') {
            format!("{scheme}://{host}{path}{href}")
        } else {
            let folder = &path[..path.rfind('/').map_or(0, |at| at + 1)];
            format!("{scheme}://{host}{folder}{href}")
        };
        let link_scheme = Self::scheme(&joined)
            .filter(|scheme| Self::web(scheme))?
            .to_ascii_lowercase();
        let (link_host, link_path, _) = Self::parts(&joined)?;
        let link_host = Self::origin(&link_scheme, link_host).to_ascii_lowercase();
        Some((link_scheme, link_host, Self::normalized(link_path)))
    }

    /// True when `href` stays on the same host but targets a different scheme or path than `current`.
    pub fn leaves_page(current: &str, href: &str) -> bool {
        match (
            Self::resolve(current, current),
            Self::resolve(current, href),
        ) {
            (Some((scheme, host, path)), Some((link_scheme, link_host, link_path))) => {
                host == link_host && (scheme != link_scheme || path != link_path)
            }
            _ => false,
        }
    }

    /// Percent-decodes `text`; `None` on a malformed escape or when the bytes are not valid UTF-8.
    pub fn decode(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'%' {
                let hex = bytes.get(index + 1..index + 3)?;
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let high = (hex[0] as char).to_digit(16)? as u8;
                let low = (hex[1] as char).to_digit(16)? as u8;
                decoded.push(high << 4 | low);
                index += 3;
            } else {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
        String::from_utf8(decoded).ok()
    }
}

/// Bit set describing an engine state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags(u8);

impl Flags {
    /// Automatic start and stop on overflow is on.
    pub const AUTO_TOGGLE: Flags = Flags(1);
    /// The engine is stopped.
    pub const STOPPED: Flags = Flags(1 << 1);
    /// The engine is locked.
    pub const LOCKED: Flags = Flags(1 << 2);
    /// A scroll is in progress, native or smooth.
    pub const SCROLLING: Flags = Flags(1 << 3);
    /// A smooth scroll is in progress.
    pub const SMOOTH: Flags = Flags(1 << 4);

    /// True when every bit of `other` is set.
    pub fn contains(self, other: Flags) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) fn with(self, other: Flags, on: bool) -> Flags {
        if on { Flags(self.0 | other.0) } else { self }
    }
}

/// Opaque tag attached to a scroll request and echoed in its signals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserData {
    /// No data.
    #[default]
    Empty,
    /// The request came from the snap controller.
    Snap,
    /// Caller-defined value.
    Custom(u64),
}

/// What drives the current scroll motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scrolling {
    /// No scroll in progress.
    Idle,
    /// Scrolling by the host's native scrolling.
    Native,
    /// Scrolling by the engine's smooth animation.
    Smooth,
}

/// How nested scrollable elements are handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nesting {
    /// Nested elements are left to the host.
    Off,
    /// Nested elements scroll natively.
    Native,
    /// Nested elements get their own smooth engine.
    Smooth,
}

/// Measurements of an element used as a scroll target, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Element {
    /// Element position relative to the viewport.
    pub position: f64,
    /// Scroll margin of the element.
    pub margin: f64,
    /// Scroll padding of the container.
    pub padding: f64,
    /// Offset of the wrapper, subtracted when the engine is contained.
    pub wrapper: f64,
}

/// Where a scroll request goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// An absolute scroll position in pixels.
    Value(f64),
    /// The start (position 0).
    Start,
    /// The end (the scroll limit).
    End,
    /// An element's measured position.
    Element(Element),
}

impl Target {
    /// Maps `top`, `left`, `start`, `#` to `Start` and `bottom`, `right`, `end` to `End`; other text gives `None`.
    pub fn keyword(text: &str) -> Option<Target> {
        match text {
            "top" | "left" | "start" | "#" => Some(Target::Start),
            "bottom" | "right" | "end" => Some(Target::End),
            _ => None,
        }
    }

    /// Resolves an anchor hash to a target: keyword first, then the found element, then `#top` as `Start`; `None` otherwise.
    pub fn anchor(hash: &str, found: Option<Element>) -> Option<Target> {
        Self::keyword(hash)
            .or(found.map(Target::Element))
            .or((hash == "#top").then_some(Target::Start))
    }

    fn finite(&self) -> bool {
        match *self {
            Target::Value(value) => value.is_finite(),
            Target::Start | Target::End => true,
            Target::Element(element) => {
                element.position.is_finite()
                    && element.margin.is_finite()
                    && element.padding.is_finite()
                    && element.wrapper.is_finite()
            }
        }
    }
}

/// Parameters of a scroll-to request.
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// Pixels added to the resolved target position.
    pub offset: f64,
    /// Jump without animation.
    pub immediate: bool,
    /// Lock the engine until the animation ends.
    pub lock: bool,
    /// Run even while the engine is stopped or locked.
    pub force: bool,
    /// True for calls from code, false for user-driven motion.
    pub programmatic: bool,
    /// Animation parameters; unset parts fall back to the engine's motion for programmatic requests.
    pub motion: Motion,
    /// Identifier echoed in start, complete and interrupted signals.
    pub id: Option<u32>,
    /// Tag echoed in the signals of this request.
    pub data: UserData,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            offset: 0.0,
            immediate: false,
            lock: false,
            force: false,
            programmatic: true,
            motion: Motion::default(),
            id: None,
            data: UserData::Empty,
        }
    }
}

impl Request {
    fn finite(&self) -> bool {
        self.offset.is_finite() && self.motion.finite()
    }
}

/// Model of touch inertia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inertia {
    /// Inertia derived from touch velocity with an exponent.
    #[default]
    Lenis,
    /// Fixed-duration inertia.
    Timed,
}

/// Configuration of an engine.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Wheel input is smoothed by the engine.
    pub smooth_wheel: bool,
    /// Touch input is smoothed by the engine.
    pub sync_touch: bool,
    /// Interpolation factor for synced touch motion.
    pub sync_touch_lerp: f64,
    /// Exponent applied to touch velocity for inertia; must be positive.
    pub touch_inertia_exponent: f64,
    /// Touch inertia model.
    pub inertia: Inertia,
    /// Default animation parameters for programmatic scrolls.
    pub motion: Motion,
    /// Scrolling wraps around at the ends.
    pub infinite: bool,
    /// Scroll axis.
    pub orientation: Axis,
    /// Gesture directions the engine reacts to.
    pub gestures: Gestures,
    /// Multiplier applied to touch deltas.
    pub touch_multiplier: f64,
    /// Multiplier applied to wheel deltas.
    pub wheel_multiplier: f64,
    /// Allows scrolling past the content when the host does.
    pub overscroll: bool,
    /// Rubber band at the ends; `None` turns it off.
    pub rubber: Option<Rubber>,
    /// The engine scrolls inside a container, not the page.
    pub contained: bool,
    /// The host drives frames automatically.
    pub auto_raf: bool,
    /// Stop and start automatically when the content overflow changes.
    pub auto_toggle: bool,
    /// Handling of nested scrollable elements.
    pub allow_nested: Nesting,
    /// Request used for anchor clicks; `None` leaves anchors to the host.
    pub anchors: Option<Request>,
    /// Stop inertia when a link navigates to another page.
    pub stop_inertia_on_navigate: bool,
    /// Honor the reduced-motion preference.
    pub respect_reduced_motion: bool,
    /// Apply iOS touch quirks such as selection handle dragging.
    pub ios: bool,
    /// Pixel grid for positions; 0 turns snapping to pixels off.
    pub pixel: f64,
    /// Grid in pixels for landing positions and limit of the shown offset; 0 turns it off.
    pub glide: f64,
    /// Braking strength of the scroll animation.
    pub brake: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self::new(Axis::Vertical)
    }
}

impl Options {
    /// Default options for the given orientation.
    pub fn new(orientation: Axis) -> Self {
        Self {
            smooth_wheel: true,
            sync_touch: false,
            sync_touch_lerp: 0.075,
            touch_inertia_exponent: 1.7,
            inertia: Inertia::Lenis,
            motion: Motion::damped(0.1),
            infinite: false,
            orientation,
            gestures: match orientation {
                Axis::Vertical => Gestures::Vertical,
                Axis::Horizontal => Gestures::Both,
            },
            touch_multiplier: 1.0,
            wheel_multiplier: 1.0,
            overscroll: true,
            rubber: None,
            contained: false,
            auto_raf: false,
            auto_toggle: false,
            allow_nested: Nesting::Off,
            anchors: None,
            stop_inertia_on_navigate: false,
            respect_reduced_motion: true,
            ios: false,
            pixel: 0.0,
            glide: 0.0,
            brake: 8.0,
        }
    }

    fn finite(&self) -> bool {
        self.pixel.is_finite()
            && self.pixel >= 0.0
            && self.glide.is_finite()
            && self.glide >= 0.0
            && self.brake.is_finite()
            && self.brake >= 0.0
            && self.sync_touch_lerp.is_finite()
            && self.sync_touch_lerp >= 0.0
            && self.touch_inertia_exponent.is_finite()
            && self.touch_inertia_exponent > 0.0
            && self.touch_multiplier.is_finite()
            && self.wheel_multiplier.is_finite()
            && self.motion.finite()
            && self.anchors.as_ref().is_none_or(Request::finite)
    }
}

/// A notification emitted by an engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// The scroll position changed.
    Scroll,
    /// Native scroll position to write, in pixels.
    SetScroll(f64),
    /// Raw input delta seen by the engine.
    Virtual {
        /// Horizontal delta.
        dx: f64,
        /// Vertical delta.
        dy: f64,
    },
    /// A smooth scroll with an id or data started.
    Start {
        /// Id given with the request, if any.
        id: Option<u32>,
        /// User data given with the request.
        data: UserData,
    },
    /// A smooth scroll with an id or data completed.
    Complete {
        /// Id given with the request, if any.
        id: Option<u32>,
        /// User data given with the request.
        data: UserData,
    },
    /// A smooth scroll with an id or data was interrupted.
    Interrupted {
        /// Id given with the request, if any.
        id: Option<u32>,
        /// User data given with the request.
        data: UserData,
    },
    /// Scrolling ended.
    ScrollEnd,
    /// The state flags changed.
    Flags(Flags),
    /// The engine asks the host to clip (true) or release (false) overflow.
    Overflow(bool),
    /// A snap scroll to this index and position started.
    SnapStart {
        /// Index of the snap point.
        index: usize,
        /// Scroll position of the snap point in pixels.
        value: f64,
    },
    /// A snap scroll to this index and position completed.
    SnapComplete {
        /// Index of the snap point.
        index: usize,
        /// Scroll position of the snap point in pixels.
        value: f64,
    },
    /// Offset in pixels between the native and the shown position.
    Shift(f64),
    /// Rubber band displacement in pixels.
    Stretch(f64),
}

#[derive(Clone, Copy, Debug)]
struct Flight {
    programmatic: bool,
    id: Option<u32>,
    data: UserData,
    open: bool,
}

#[derive(Debug, Default)]
struct Band {
    ride: Animate,
    raw: f64,
    shown: f64,
    told: f64,
    side: f64,
    aim: Option<f64>,
    held: bool,
}

impl Band {
    const FASTEST: f64 = 1e6;

    fn pull(&mut self, rubber: Rubber, excess: f64) {
        self.ride.stop();
        self.raw = Maths::clamp(-Rubber::WIDEST, self.raw + excess, Rubber::WIDEST);
        self.shown = rubber.stretch(self.raw, 0.0, 0.0);
    }

    fn give(&mut self, rubber: Rubber, delta: f64) -> f64 {
        if self.raw == 0.0 || delta == 0.0 || (delta > 0.0) == (self.raw > 0.0) {
            return delta;
        }
        let rest = self.raw + delta;
        if rest != 0.0 && (rest > 0.0) != (self.raw > 0.0) {
            self.pull(rubber, -self.raw);
            return rest;
        }
        self.pull(rubber, delta);
        0.0
    }

    fn grab(&mut self, rubber: Rubber) {
        self.held = true;
        self.ride.stop();
        self.raw = rubber.relax(self.shown, 0.0, 0.0);
    }

    fn release(&mut self) {
        self.held = false;
        self.recoil(0.0);
    }

    fn kick(&mut self, rubber: Rubber, velocity: f64) {
        self.raw = 0.0;
        self.shown = 0.0;
        let carried = Maths::clamp(-Self::FASTEST, velocity, Self::FASTEST);
        self.recoil(carried * rubber.factor());
    }

    fn recoil(&mut self, velocity: f64) {
        let lead = if self.shown != 0.0 {
            self.shown
        } else {
            velocity
        };
        if lead == 0.0 || !lead.is_finite() {
            return;
        }
        self.side = Maths::sign(lead);
        self.ride
            .fling(self.shown, 0.0, velocity, Motion::spring(Rubber::recoil()));
    }

    fn advance(&mut self, rubber: Rubber, seconds: f64) {
        if seconds <= 0.0 {
            return;
        }
        let Some(step) = self.ride.advance(seconds) else {
            return;
        };
        let value = Maths::clamp(-rubber.reach(), step.value, rubber.reach());
        if step.completed || value * self.side <= 0.0 {
            self.ride.stop();
            self.shown = 0.0;
        } else {
            self.shown = value;
        }
        self.raw = rubber.relax(self.shown, 0.0, 0.0);
    }

    fn clear(&mut self) {
        *self = Self {
            told: self.told,
            ..Self::default()
        };
    }
}

#[derive(Clone, Copy, Debug)]
enum Outcome {
    Reply(Reply),
    Adopt(usize),
}

/// One smooth scroll engine for a single axis.
#[derive(Debug)]
pub struct Engine {
    options: Options,
    dimensions: Dimensions,
    input: VirtualScroll,
    animate: Animate,
    settle: Countdown,
    flight: Flight,
    outbox: Vec<Signal>,
    layer: Option<u64>,
    adopted: bool,
    flags: Option<Flags>,
    user_data: UserData,
    scrolling: Scrolling,
    stopped: bool,
    locked: bool,
    manually_locked: bool,
    touching: bool,
    reduced_motion: bool,
    prevent_native: bool,
    scrollend_due: bool,
    dragging_selection: bool,
    time: f64,
    velocity: f64,
    last_velocity: f64,
    span_ms: f64,
    tracker: Tracker,
    direction: f64,
    target: f64,
    animated: f64,
    actual: f64,
    wanted: f64,
    shift: f64,
    moved: bool,
    band: Band,
}

impl Engine {
    const SETTLE_MS: f64 = 400.0;
    const GLIDE_LEAST: f64 = 0.001;

    fn build(options: Options, dimensions: Dimensions, actual: f64, layer: Option<u64>) -> Self {
        let mut options = options;
        options.motion = options.motion.settled();
        Self {
            input: VirtualScroll::new(options.wheel_multiplier, options.touch_multiplier),
            options,
            dimensions,
            animate: Animate::with_pixel(options.pixel).braking(options.brake),
            settle: Countdown::new(Self::SETTLE_MS),
            flight: Flight {
                programmatic: true,
                id: None,
                data: UserData::Empty,
                open: false,
            },
            outbox: Vec::with_capacity(8),
            layer,
            adopted: false,
            flags: None,
            user_data: UserData::Empty,
            scrolling: Scrolling::Idle,
            stopped: false,
            locked: false,
            manually_locked: false,
            touching: false,
            reduced_motion: false,
            prevent_native: false,
            scrollend_due: false,
            dragging_selection: false,
            time: 0.0,
            velocity: 0.0,
            last_velocity: 0.0,
            span_ms: 0.0,
            tracker: Tracker::default(),
            direction: 0.0,
            target: actual,
            animated: actual,
            actual,
            wanted: actual,
            shift: 0.0,
            moved: false,
            band: Band::default(),
        }
    }

    fn adopt(&self, layer: &Layer, gesture: Gesture) -> Engine {
        let orientation = layer.orientation();
        let options = Options {
            orientation,
            gestures: Gestures::along(orientation),
            infinite: false,
            anchors: None,
            auto_toggle: false,
            stop_inertia_on_navigate: false,
            auto_raf: false,
            contained: true,
            rubber: None,
            ..self.options
        };
        let position = orientation.pick(layer.scroll_left, layer.scroll_top);
        let mut child = Engine::build(options, layer.dimensions(), position, Some(layer.id));
        child.adopted = true;
        child.reduced_motion = self.reduced_motion;
        if gesture.phase.touch() {
            child.input.seed(&self.input);
        }
        child
    }

    /// The options this engine runs with.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Identifier of the nested layer this engine belongs to; `None` for the root.
    pub fn layer(&self) -> Option<u64> {
        self.layer
    }

    /// Current viewport and content dimensions.
    pub fn dimensions(&self) -> Dimensions {
        self.dimensions
    }

    /// Maximum scroll position in pixels along the engine's axis; 0 when the content fits the viewport.
    pub fn limit(&self) -> f64 {
        self.dimensions.limit(self.options.orientation).max(0.0)
    }

    /// Current scroll position in pixels; wrapped into the range when infinite.
    pub fn scroll(&self) -> f64 {
        let limit = self.limit();
        if self.options.infinite && limit > 0.0 {
            Maths::modulo(self.animated, limit)
        } else {
            self.animated
        }
    }

    /// Scroll position divided by the limit, 0..1; 1 when there is nothing to scroll.
    pub fn progress(&self) -> f64 {
        let limit = self.limit();
        if limit == 0.0 {
            1.0
        } else {
            self.scroll() / limit
        }
    }

    /// Position in pixels the engine is heading to.
    pub fn target(&self) -> f64 {
        self.target
    }

    /// Current animated position in pixels.
    pub fn animated(&self) -> f64 {
        self.animated
    }

    /// Last native position in pixels reported by the host.
    pub fn actual(&self) -> f64 {
        self.actual
    }

    /// Offset in pixels between the native and the shown position.
    pub fn shift(&self) -> f64 {
        self.shift
    }

    /// Distance in pixels moved in the last frame.
    pub fn velocity(&self) -> f64 {
        self.velocity
    }

    /// Rubber band displacement in pixels.
    pub fn stretch(&self) -> f64 {
        self.band.shown
    }

    /// Velocity in pixels per millisecond; 0 before the first frame.
    pub fn speed(&self) -> f64 {
        if self.span_ms > 0.0 {
            self.velocity / self.span_ms
        } else {
            0.0
        }
    }

    /// Velocity of the frame before the last one.
    pub fn last_velocity(&self) -> f64 {
        self.last_velocity
    }

    /// Sign of the last movement: -1, 0 or 1.
    pub fn direction(&self) -> f64 {
        self.direction
    }

    /// Time of the last frame in milliseconds.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// What drives the current motion.
    pub fn scrolling(&self) -> Scrolling {
        self.scrolling
    }

    /// True while a smooth scroll is in progress.
    pub fn is_smooth(&self) -> bool {
        self.scrolling == Scrolling::Smooth
    }

    /// True when the engine scrolls horizontally.
    pub fn is_horizontal(&self) -> bool {
        self.options.orientation == Axis::Horizontal
    }

    /// True while the engine is stopped.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// True while the engine is locked, by a request or by `Lock`.
    pub fn is_locked(&self) -> bool {
        self.locked || self.manually_locked
    }

    /// True while a touch is held on the surface.
    pub fn is_touching(&self) -> bool {
        self.touching
    }

    /// Tag of the request in flight.
    pub fn user_data(&self) -> UserData {
        self.user_data
    }

    /// Current state as a bit set.
    pub fn flags(&self) -> Flags {
        Flags::default()
            .with(Flags::AUTO_TOGGLE, self.options.auto_toggle)
            .with(Flags::STOPPED, self.stopped)
            .with(Flags::LOCKED, self.is_locked())
            .with(Flags::SCROLLING, self.scrolling != Scrolling::Idle)
            .with(Flags::SMOOTH, self.scrolling == Scrolling::Smooth)
    }

    /// True while the engine has pending animation or timers and needs another frame.
    pub fn needs_frame(&self) -> bool {
        self.animate.is_running()
            || self.settle.armed()
            || self.scrollend_due
            || self.prevent_native
            || self.shift != 0.0
            || self.band.ride.is_running()
    }

    fn sync_flags(&mut self) {
        let flags = self.flags();
        if self.flags != Some(flags) {
            self.flags = Some(flags);
            self.outbox.push(Signal::Flags(flags));
        }
    }

    fn prefers_reduced_motion(&self) -> bool {
        self.options.respect_reduced_motion && self.reduced_motion
    }

    fn reduce(&mut self, reduce: bool) {
        self.reduced_motion = reduce;
        if self.prefers_reduced_motion() {
            self.slacken();
        }
    }

    fn rubber(&self) -> Option<Rubber> {
        self.options.rubber.filter(|_| {
            !self.options.infinite && !self.prefers_reduced_motion() && self.limit() > 0.0
        })
    }

    fn tell_stretch(&mut self) {
        if self.band.shown != self.band.told {
            self.band.told = self.band.shown;
            self.outbox.push(Signal::Stretch(self.band.shown));
        }
    }

    fn slacken(&mut self) {
        if self.band.aim.is_some() && self.animate.is_running() {
            let to = self.landing(self.target);
            self.animate.retarget(self.animate.value(), to);
        }
        self.band.clear();
        self.tell_stretch();
    }

    fn emit(&mut self) {
        self.outbox.push(Signal::Scroll);
    }

    fn abandon(&mut self) {
        let Flight { id, data, open, .. } = self.flight;
        self.flight.open = false;
        if open && (id.is_some() || data != UserData::Empty) {
            self.outbox.push(Signal::Interrupted { id, data });
        }
    }

    fn announce(&mut self, completed: bool, id: Option<u32>, data: UserData) {
        if id.is_none() && data == UserData::Empty {
            return;
        }
        self.outbox.push(if completed {
            Signal::Complete { id, data }
        } else {
            Signal::Start { id, data }
        });
    }

    fn set_scroll(&mut self, value: f64) {
        let pixel = self.options.pixel;
        let snapped = self.bounded((value / pixel).round() * pixel);
        let value = if pixel > 0.0 && snapped.is_finite() {
            snapped
        } else {
            value
        };
        if value == self.actual {
            return;
        }
        self.actual = value;
        self.wanted = value;
        self.moved = true;
        self.outbox.push(Signal::SetScroll(value));
    }

    fn shown(&mut self, value: f64) {
        let reach = self.options.glide;
        if reach <= 0.0 {
            return;
        }
        let rest = value - self.wanted;
        let size = rest.abs();
        self.set_shift(if size < Self::GLIDE_LEAST || size > reach {
            0.0
        } else {
            rest
        });
    }

    fn set_shift(&mut self, rest: f64) {
        if rest == self.shift {
            return;
        }
        self.shift = rest;
        self.outbox.push(Signal::Shift(rest));
    }

    fn landing(&self, value: f64) -> f64 {
        let grid = self.options.glide;
        if grid <= 0.0 || self.options.infinite {
            return value;
        }
        let landed = Maths::clamp(0.0, (value / grid).round() * grid, self.limit().max(0.0));
        if landed.is_finite() { landed } else { value }
    }

    fn internal_reset(&mut self) {
        self.abandon();
        self.locked = false;
        self.scrolling = Scrolling::Idle;
        self.animated = self.actual;
        self.target = self.actual;
        self.velocity = 0.0;
        self.last_velocity = 0.0;
        self.animate.stop();
        self.band.aim = None;
    }

    fn reset(&mut self) {
        self.internal_reset();
        self.slacken();
        self.emit();
    }

    fn start(&mut self) {
        if !self.stopped {
            return;
        }
        if self.options.auto_toggle {
            self.outbox.push(Signal::Overflow(false));
            return;
        }
        self.internal_start();
    }

    fn internal_start(&mut self) {
        if !self.stopped {
            return;
        }
        self.internal_reset();
        self.stopped = false;
        self.emit();
    }

    fn stop(&mut self) {
        if self.stopped {
            return;
        }
        if self.options.auto_toggle {
            self.outbox.push(Signal::Overflow(true));
            return;
        }
        self.internal_stop();
    }

    fn internal_stop(&mut self) {
        if self.stopped {
            return;
        }
        self.internal_reset();
        self.slacken();
        self.stopped = true;
        self.emit();
    }

    fn overflow(&mut self, clipped: bool) {
        if !self.options.auto_toggle {
            return;
        }
        if clipped {
            self.internal_stop();
        } else {
            self.internal_start();
        }
    }

    fn lock(&mut self) {
        self.manually_locked = true;
    }

    fn unlock(&mut self) {
        self.manually_locked = false;
        self.locked = false;
    }

    fn pointer(&mut self, button: u16) {
        if button == 1 {
            self.internal_reset();
        }
    }

    fn bounded(&self, value: f64) -> f64 {
        if self.options.infinite {
            value
        } else {
            Maths::clamp(0.0, value, self.limit())
        }
    }

    fn resize(&mut self, dimensions: Dimensions) {
        self.dimensions = dimensions;
        self.band.aim = None;
        if !self.band.held {
            self.slacken();
        }
        let position = self.bounded(self.actual);
        self.animated = position;
        self.target = position;
        if self.animate.is_running() {
            let to = self.bounded(self.animate.to());
            self.animate
                .retarget(self.bounded(self.animate.value()), to);
            if !self.flight.programmatic {
                self.target = to;
            }
        }
        if position != self.actual {
            self.set_scroll(position);
        }
        self.emit();
    }

    fn measure(&mut self, dimensions: Dimensions) {
        let before = self.limit();
        self.dimensions = dimensions;
        if self.limit() != before {
            self.resize(dimensions);
        }
    }

    fn frame(&mut self, last: f64, time: f64) {
        self.time = time;
        if time > last {
            self.span_ms = time - last;
        }
        self.prevent_native = false;
        self.moved = false;
        if self.scrollend_due {
            self.scrollend_due = false;
            self.outbox.push(Signal::ScrollEnd);
        }
        let delta_time = ((time - last) * 0.001).max(0.0);
        if let Some(rubber) = self.options.rubber {
            self.band.advance(rubber, delta_time);
        }
        if let Some(step) = self.animate.advance(delta_time) {
            self.update(step);
        }
        if self.options.inertia == Inertia::Timed {
            self.tracker.push(time, [self.animated, 0.0]);
        }
        if self.settle.fire(time) {
            self.settled();
        }
        if !self.moved {
            self.set_shift(0.0);
        }
        self.tell_stretch();
    }

    fn arrive(&mut self, step: Step) -> Step {
        let (Some(rubber), Some(over)) = (self.options.rubber, self.band.aim) else {
            return step;
        };
        let heading = Maths::sign(over);
        let bound = if heading > 0.0 { self.limit() } else { 0.0 };
        if (step.value - bound) * heading < 0.0 {
            return step;
        }
        let velocity = if self.animate.is_running() {
            self.animate.velocity()
        } else {
            (step.value - self.animated) / (self.span_ms.max(Gap::FRAME_MS) * 0.001)
        };
        self.band.kick(rubber, velocity);
        Step {
            value: bound,
            completed: true,
        }
    }

    fn update(&mut self, step: Step) {
        let step = self.arrive(step);
        self.scrolling = Scrolling::Smooth;
        self.last_velocity = self.velocity;
        self.velocity = step.value - self.animated;
        self.direction = Maths::sign(self.velocity);
        self.animated = step.value;
        self.set_scroll(self.scroll());
        if self.flight.programmatic {
            self.target = step.value;
        }
        if !step.completed {
            self.emit();
            return;
        }
        self.flight.open = false;
        self.internal_reset();
        self.emit();
        self.announce(true, self.flight.id, self.flight.data);
        self.user_data = UserData::Empty;
        self.scrollend_due = true;
        self.prevent_native = true;
    }

    fn native_scroll(&mut self, value: f64) {
        self.settle.clear();
        self.actual = value;
        if self.prevent_native {
            self.prevent_native = false;
            if self.scrolling == Scrolling::Native {
                self.settle.arm();
            }
            return;
        }
        if self.scrolling == Scrolling::Smooth {
            return;
        }
        let last = self.animated;
        self.animated = value;
        self.target = value;
        self.last_velocity = self.velocity;
        self.velocity = self.animated - last;
        self.direction = Maths::sign(self.velocity);
        if !self.stopped {
            self.scrolling = Scrolling::Native;
        }
        self.emit();
        self.settle.arm();
    }

    fn settled(&mut self) {
        if self.scrolling == Scrolling::Smooth {
            return;
        }
        if self.scrolling == Scrolling::Idle && self.velocity == 0.0 {
            return;
        }
        self.last_velocity = self.velocity;
        self.velocity = 0.0;
        self.tracker.reset();
        self.scrolling = Scrolling::Idle;
        self.emit();
    }

    fn navigate(&mut self) {
        if self.options.stop_inertia_on_navigate {
            self.internal_reset();
        }
    }

    fn handle(
        &mut self,
        gesture: Gesture,
        path: &[Layer],
        selection: Option<Selection>,
        propagation_stopped: bool,
    ) -> Outcome {
        let (dx, dy) = (gesture.dx, gesture.dy);
        self.outbox.push(Signal::Virtual { dx, dy });
        if gesture.ctrl || propagation_stopped {
            if gesture.phase == Phase::TouchEnd {
                self.touching = false;
                if self.band.held {
                    self.band.release();
                }
            }
            return Outcome::Reply(Reply::NONE);
        }
        let is_touch = gesture.phase.touch();
        let is_wheel = !is_touch;
        if let Some(rubber) = self.rubber() {
            match gesture.phase {
                Phase::TouchStart => self.band.grab(rubber),
                Phase::TouchEnd => self.band.release(),
                Phase::Wheel if self.band.held => self.band.release(),
                Phase::Wheel | Phase::TouchMove => {}
            }
        }
        if is_touch && self.options.ios {
            if gesture.phase == Phase::TouchStart {
                self.dragging_selection =
                    selection.is_some_and(|selection| selection.grabs(gesture.x, gesture.y));
            }
            if self.dragging_selection {
                if gesture.phase == Phase::TouchEnd {
                    self.dragging_selection = false;
                }
                return Outcome::Reply(Reply::NONE);
            }
        }
        self.touching = matches!(gesture.phase, Phase::TouchStart | Phase::TouchMove);
        if gesture.phase == Phase::TouchStart {
            self.tracker.reset();
        }
        let is_tap = dx == 0.0 && dy == 0.0;
        if self.options.sync_touch
            && gesture.phase == Phase::TouchStart
            && is_tap
            && !self.stopped
            && !self.is_locked()
        {
            self.internal_reset();
            return Outcome::Reply(Reply::NONE);
        }
        let is_unknown = match self.options.gestures {
            Gestures::Vertical => dy == 0.0,
            Gestures::Horizontal => dx == 0.0,
            Gestures::Both => false,
        };
        let smooth_nested = self.options.allow_nested == Nesting::Smooth;
        if is_tap || (is_unknown && !smooth_nested) {
            return Outcome::Reply(Reply::NONE);
        }
        let orientation = Axis::of_delta(dx, dy);
        if self.adopted && orientation != self.options.orientation {
            return Outcome::Reply(Reply::NONE);
        }
        let nests = self.options.allow_nested != Nesting::Off;
        let found = path.iter().position(|layer| {
            layer.prevented(orientation, gesture.phase) || (nests && layer.scrolls(dx, dy))
        });
        if let Some(index) = found {
            let smooth_input =
                (is_wheel && self.options.smooth_wheel) || (is_touch && self.options.sync_touch);
            let adoptable = smooth_nested
                && smooth_input
                && !path[index..]
                    .iter()
                    .any(|layer| layer.prevented(orientation, gesture.phase))
                && !path[index].has(Layer::EDITABLE);
            return if adoptable {
                Outcome::Adopt(index)
            } else {
                Outcome::Reply(Reply::NONE)
            };
        }
        if is_unknown {
            return Outcome::Reply(Reply::NONE);
        }
        Outcome::Reply(self.smooth(gesture, is_touch))
    }

    fn smooth(&mut self, gesture: Gesture, is_touch: bool) -> Reply {
        let (dx, dy) = (gesture.dx, gesture.dy);
        let is_smooth =
            (self.options.sync_touch && is_touch) || (self.options.smooth_wheel && !is_touch);
        let is_native_pan = !is_smooth && gesture.phase == Phase::TouchMove && !gesture.cancelable;
        if self.stopped || (self.is_locked() && !is_native_pan) {
            return if gesture.cancelable {
                Reply::PREVENT
            } else {
                Reply::NONE
            };
        }
        if !is_smooth {
            self.scrolling = Scrolling::Native;
            self.locked = false;
            self.animate.stop();
            self.band.aim = None;
            self.settle.arm();
            return Reply::STOP;
        }
        let mut delta = match self.options.gestures {
            Gestures::Vertical => dy,
            Gestures::Horizontal => dx,
            Gestures::Both => {
                if dy.abs() > dx.abs() {
                    dy
                } else {
                    dx
                }
            }
        };
        let mut reply = Reply::NONE;
        let limit = self.limit();
        let edge_delta = if self.adopted { delta } else { dy };
        let inside = self.options.contained
            && limit > 0.0
            && ((self.animated > 0.0 && self.animated < limit)
                || (self.animated == 0.0 && edge_delta > 0.0)
                || (self.animated == limit && edge_delta < 0.0));
        if !self.options.overscroll || self.options.infinite || inside {
            reply = reply.with(Reply::STOP);
        }
        if gesture.cancelable {
            reply = reply.with(Reply::PREVENT);
        }
        let is_sync = is_touch && self.options.sync_touch;
        let has_inertia = gesture.phase == Phase::TouchEnd;
        if has_inertia {
            let speed = match self.options.inertia {
                Inertia::Lenis => self.velocity,
                Inertia::Timed => self.tracker.velocity(self.time)[0] * Gap::FRAME_MS,
            };
            delta =
                Maths::sign(delta) * Maths::power(speed.abs(), self.options.touch_inertia_exponent);
        }
        let motion = if is_sync {
            Motion::damped(if has_inertia {
                self.options.sync_touch_lerp
            } else {
                1.0
            })
        } else {
            self.options.motion
        };
        if let Some(rubber) = self.rubber() {
            if self.band.held {
                delta = self.band.give(rubber, delta);
            } else if has_inertia && delta * self.band.shown > 0.0 {
                delta = 0.0;
            }
            if delta == 0.0 && (self.band.held || self.band.shown != 0.0 || self.band.aim.is_some())
            {
                return reply;
            }
        }
        if !(self.target + delta).is_finite() {
            return reply;
        }
        let request = Request {
            programmatic: false,
            motion,
            ..Request::default()
        };
        match self.rubber() {
            Some(rubber) => self.strain(rubber, delta, request),
            None => self.scroll_to(Target::Value(self.target + delta), request),
        }
        reply
    }

    fn strain(&mut self, rubber: Rubber, delta: f64, request: Request) {
        let limit = self.limit();
        let wanted = self.target + delta;
        let bound = Maths::clamp(0.0, wanted, limit);
        let excess = wanted - bound;
        if excess == 0.0 {
            self.scroll_to(Target::Value(wanted), request);
            return;
        }
        if self.band.held {
            self.band.pull(rubber, excess);
        } else if let Some(over) = self.band.aim.filter(|over| over * excess > 0.0) {
            self.overshoot(bound, over + excess);
            return;
        } else if self.animated == bound && self.target == bound {
            self.band.raw = rubber.relax(self.band.shown, 0.0, 0.0);
            self.band.pull(rubber, excess);
            self.band.recoil(0.0);
            return;
        }
        self.scroll_to(Target::Value(wanted), request);
        if !self.band.held && self.animate.is_running() && self.target == bound {
            self.overshoot(bound, excess);
        }
    }

    fn overshoot(&mut self, bound: f64, over: f64) {
        let over = Maths::clamp(-Rubber::WIDEST, over, Rubber::WIDEST);
        self.band.aim = Some(over);
        self.animate.retarget(self.animate.value(), bound + over);
    }

    fn scroll_to(&mut self, target: Target, request: Request) {
        let mut motion = if request.programmatic {
            request.motion.or(self.options.motion)
        } else {
            request.motion
        };
        let mut immediate = request.immediate;
        if self.prefers_reduced_motion() {
            if request.programmatic {
                immediate = true;
            } else {
                motion = Motion::damped(1.0);
            }
        }
        if (self.stopped || self.locked) && !request.force {
            return;
        }
        let limit = self.limit();
        let mut offset = request.offset;
        let mut value = match target {
            Target::Value(value) => value,
            Target::Start => 0.0,
            Target::End => limit,
            Target::Element(element) => {
                if self.options.contained {
                    offset -= element.wrapper;
                }
                element.position + self.animated - element.margin - element.padding
            }
        };
        value += offset;
        if self.options.infinite {
            if request.programmatic {
                let scroll = self.scroll();
                self.animated = scroll;
                self.target = scroll;
                let distance = value - self.animated;
                if distance > limit / 2.0 {
                    value -= limit;
                } else if distance < -limit / 2.0 {
                    value += limit;
                }
            }
        } else {
            value = Maths::clamp(0.0, value, limit);
        }
        if !value.is_finite() {
            return;
        }
        let aimed = self.band.aim.take().is_some();
        if value == self.target {
            if aimed && self.animate.is_running() {
                self.animate
                    .retarget(self.animate.value(), self.landing(value));
            } else if self.animate.is_running() && self.animate.to() != self.landing(value) {
                self.internal_reset();
                self.emit();
            }
            self.announce(false, request.id, request.data);
            self.announce(true, request.id, request.data);
            return;
        }
        self.user_data = request.data;
        if immediate {
            let value = self.landing(value);
            self.animated = value;
            self.target = value;
            self.set_scroll(self.scroll());
            self.internal_reset();
            self.prevent_native = true;
            self.emit();
            self.announce(true, request.id, request.data);
            self.user_data = UserData::Empty;
            self.scrollend_due = true;
            return;
        }
        if !request.programmatic {
            self.target = value;
        }
        self.animate
            .start(self.animated, self.landing(value), motion.settled());
        if request.lock {
            self.locked = true;
        }
        self.scrolling = Scrolling::Smooth;
        self.abandon();
        self.announce(false, request.id, request.data);
        self.flight = Flight {
            programmatic: request.programmatic,
            id: request.id,
            data: request.data,
            open: true,
        };
    }
}

/// Snapping strictness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapKind {
    /// Always settles on a snap point.
    Mandatory,
    /// Settles only within the threshold of a snap point.
    Proximity,
    /// Moves one snap point per gesture.
    Lock,
}

/// Maximum distance to a snap point for a snap to happen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Threshold {
    /// One viewport size.
    Viewport,
    /// A percentage of the viewport size.
    Percent(f64),
    /// A distance in pixels.
    Absolute(f64),
}

/// Configuration of the snap controller.
#[derive(Clone, Copy, Debug)]
pub struct SnapOptions {
    /// Snapping strictness.
    pub kind: SnapKind,
    /// Animation parameters of snap scrolls.
    pub motion: Motion,
    /// Distance within which snapping applies.
    pub threshold: Threshold,
    /// Quiet time in milliseconds after a gesture before snapping.
    pub debounce: f64,
    /// Snap at the end of touch inertia instead of waiting for the debounce.
    pub landing: bool,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self {
            kind: SnapKind::Proximity,
            motion: Motion::default(),
            threshold: Threshold::Percent(50.0),
            debounce: 500.0,
            landing: false,
        }
    }
}

impl SnapOptions {
    fn finite(&self) -> bool {
        let threshold = match self.threshold {
            Threshold::Viewport => true,
            Threshold::Percent(amount) | Threshold::Absolute(amount) => {
                amount.is_finite() && amount >= 0.0
            }
        };
        threshold && self.motion.finite() && self.debounce.is_finite() && self.debounce >= 0.0
    }
}

/// Reference point along a size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    /// The start (0).
    Start,
    /// The middle.
    Center,
    /// The end (the full size).
    End,
    /// The start, and the position is clamped to at least 0.
    Min,
    /// The end, and the position is clamped to at most the scroll limit.
    Max,
    /// A percentage of the size.
    Percent(f64),
    /// A distance in pixels from the start.
    Pixels(f64),
}

/// Arithmetic applied to a reference point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Offset {
    /// No change.
    #[default]
    None,
    /// Adds pixels.
    Plus(f64),
    /// Subtracts pixels.
    Minus(f64),
    /// Multiplies by a factor.
    Times(f64),
}

/// A reference point on an element or its container.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Reference point.
    pub side: Side,
    /// Offset applied to the reference point.
    pub offset: Offset,
}

impl Mark {
    /// A mark at `side` without an offset.
    pub const fn at(side: Side) -> Self {
        Self {
            side,
            offset: Offset::None,
        }
    }

    /// The mark with `offset` applied.
    pub const fn shifted(mut self, offset: Offset) -> Self {
        self.offset = offset;
        self
    }

    fn resolve(&self, size: f64) -> f64 {
        let base = match self.side {
            Side::Start | Side::Min => 0.0,
            Side::Center => size / 2.0,
            Side::End | Side::Max => size,
            Side::Percent(percent) => size * percent / 100.0,
            Side::Pixels(pixels) => pixels,
        };
        match self.offset {
            Offset::None => base,
            Offset::Plus(amount) => base + amount,
            Offset::Minus(amount) => base - amount,
            Offset::Times(factor) => base * factor,
        }
    }

    fn finite(&self) -> bool {
        let side = match self.side {
            Side::Percent(value) | Side::Pixels(value) => value.is_finite(),
            _ => true,
        };
        let offset = match self.offset {
            Offset::None => true,
            Offset::Plus(value) | Offset::Minus(value) | Offset::Times(value) => value.is_finite(),
        };
        side && offset
    }
}

/// Pair of marks that meet at a scroll position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// Mark on the container (viewport).
    pub container: Mark,
    /// Mark on the target.
    pub target: Mark,
}

impl Edge {
    /// Edge pairing the `container` side with the `target` side.
    pub const fn new(container: Side, target: Side) -> Self {
        Self {
            container: Mark::at(container),
            target: Mark::at(target),
        }
    }

    /// Scroll position in pixels at which the marks coincide, for a target at `start` with `size`, in a viewport of `viewport`; `Min` and `Max` clamp to 0 and `limit`.
    pub fn position(&self, start: f64, size: f64, viewport: f64, limit: f64) -> f64 {
        let mut position = start + self.target.resolve(size) - self.container.resolve(viewport);
        let marked = |side: Side| self.container.side == side || self.target.side == side;
        if marked(Side::Min) {
            position = position.max(0.0);
        }
        if marked(Side::Max) {
            position = position.min(limit);
        }
        position
    }

    fn finite(&self) -> bool {
        self.container.finite() && self.target.finite()
    }
}

/// Alignment of an element in the viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// Element start meets viewport start.
    Start,
    /// Element center meets viewport center.
    Center,
    /// Element end meets viewport end.
    End,
}

/// Bounding box of a snap element, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapRect {
    /// Top edge.
    pub top: f64,
    /// Left edge.
    pub left: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl SnapRect {
    fn value(&self, align: Align, axis: Axis, viewport: (f64, f64)) -> f64 {
        let edge = match align {
            Align::Start => Edge::new(Side::Start, Side::Start),
            Align::Center => Edge::new(Side::Center, Side::Center),
            Align::End => Edge::new(Side::End, Side::End),
        };
        edge.position(
            axis.pick(self.left, self.top),
            axis.pick(self.width, self.height),
            axis.pick(viewport.0, viewport.1),
            f64::INFINITY,
        )
    }

    fn finite(&self) -> bool {
        self.top.is_finite()
            && self.left.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }
}

#[derive(Clone, Debug)]
struct SnapElement {
    id: u32,
    rect: SnapRect,
    aligns: Vec<Align>,
}

/// Controller that settles scrolling on snap points.
#[derive(Debug)]
pub struct Snap {
    options: SnapOptions,
    points: Vec<(u32, f64)>,
    elements: Vec<SnapElement>,
    values: Vec<f64>,
    origins: Vec<(u32, usize)>,
    key: Option<(Axis, f64, f64)>,
    current: Option<i64>,
    stopped: bool,
    timer: Countdown,
    last: Option<Gesture>,
    pending: (usize, f64),
    active: (usize, f64),
    next_id: u32,
}

impl Snap {
    /// Largest number of snap points.
    pub const LIMIT: usize = 4096;

    fn new(options: SnapOptions) -> Self {
        Self {
            options,
            points: Vec::new(),
            elements: Vec::new(),
            values: Vec::new(),
            origins: Vec::new(),
            key: None,
            current: None,
            stopped: false,
            timer: Countdown::new(options.debounce),
            last: None,
            pending: (0, 0.0),
            active: (0, 0.0),
            next_id: 0,
        }
    }

    /// The snap options.
    pub fn options(&self) -> &SnapOptions {
        &self.options
    }

    /// Index of the current snap point, if one was chosen.
    pub fn current(&self) -> Option<usize> {
        self.current.map(|index| index as usize)
    }

    /// True while snapping is stopped.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Number of snap points, counting each alignment of each element.
    pub fn len(&self) -> usize {
        self.points.len()
            + self
                .elements
                .iter()
                .map(|element| element.aligns.len())
                .sum::<usize>()
    }

    /// True when there are no snap points.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn issue(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    fn reindexed(&mut self, change: impl FnOnce(&mut Self) -> bool) -> bool {
        let basis = self.key;
        let value = self
            .current
            .filter(|_| basis.is_some())
            .and_then(|index| self.values.get(index as usize).copied());
        if !change(self) {
            return false;
        }
        self.key = None;
        self.current = None;
        if let (Some(value), Some((axis, width, height))) = (value, basis) {
            self.refresh(axis, (width, height));
            self.current = self
                .values
                .iter()
                .position(|candidate| *candidate == value)
                .map(|index| index as i64);
        }
        true
    }

    fn add(&mut self, value: f64) -> Option<u32> {
        if self.len() >= Self::LIMIT {
            return None;
        }
        let id = self.issue();
        self.reindexed(|snap| {
            snap.points.push((id, value));
            true
        });
        Some(id)
    }

    fn add_element(&mut self, rect: SnapRect, aligns: &[Align]) -> Option<u32> {
        if self.len() + aligns.len().max(1) > Self::LIMIT {
            return None;
        }
        let id = self.issue();
        self.reindexed(|snap| {
            snap.elements.push(SnapElement {
                id,
                rect,
                aligns: if aligns.is_empty() {
                    vec![Align::Start]
                } else {
                    aligns.to_vec()
                },
            });
            true
        });
        Some(id)
    }

    fn update(&mut self, id: u32, rect: SnapRect) -> bool {
        self.reindexed(|snap| snap.replace(id, rect))
    }

    fn replace(&mut self, id: u32, rect: SnapRect) -> bool {
        match self.elements.iter_mut().find(|element| element.id == id) {
            Some(element) => {
                element.rect = rect;
                true
            }
            None => false,
        }
    }

    fn remove(&mut self, id: u32) -> bool {
        self.reindexed(|snap| {
            let before = snap.points.len() + snap.elements.len();
            snap.points.retain(|point| point.0 != id);
            snap.elements.retain(|element| element.id != id);
            before != snap.points.len() + snap.elements.len()
        })
    }

    fn refresh(&mut self, axis: Axis, viewport: (f64, f64)) {
        let key = Some((axis, viewport.0, viewport.1));
        if self.key == key {
            return;
        }
        self.key = key;
        let kept = self
            .current
            .and_then(|index| self.origins.get(index as usize).copied());
        let mut placed: Vec<(f64, (u32, usize))> = self
            .points
            .iter()
            .map(|point| (point.1, (point.0, 0)))
            .collect();
        for element in &self.elements {
            for (slot, &align) in element.aligns.iter().enumerate() {
                placed.push((
                    element.rect.value(align, axis, viewport).ceil(),
                    (element.id, slot),
                ));
            }
        }
        placed.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.values.clear();
        self.origins.clear();
        for (value, origin) in placed {
            self.values.push(value);
            self.origins.push(origin);
        }
        if let Some(origin) = kept {
            self.current = self
                .origins
                .iter()
                .position(|candidate| *candidate == origin)
                .map(|index| index as i64);
        }
    }

    fn threshold(&self, axis: Axis, viewport: (f64, f64)) -> f64 {
        if self.options.kind == SnapKind::Mandatory {
            return f64::INFINITY;
        }
        let size = axis.pick(viewport.0, viewport.1);
        match self.options.threshold {
            Threshold::Percent(percent) => percent / 100.0 * size,
            Threshold::Absolute(amount) => amount,
            Threshold::Viewport => size,
        }
    }

    fn record(&mut self, gesture: Gesture) {
        self.last = Some(gesture);
        self.timer.arm();
    }

    fn go_to(&mut self, index: i64, engine: &mut Engine, viewport: (f64, f64)) {
        self.refresh(engine.options.orientation, viewport);
        if self.values.is_empty() {
            return;
        }
        if engine.stopped || engine.locked {
            return;
        }
        let current = index.clamp(0, self.values.len() as i64 - 1);
        self.current = Some(current);
        let value = self.values[current as usize];
        self.pending = (current as usize, value);
        engine.scroll_to(
            Target::Value(value),
            Request {
                motion: self.options.motion,
                lock: self.options.kind == SnapKind::Lock,
                data: UserData::Snap,
                ..Request::default()
            },
        );
    }

    fn step(&mut self, by: i64, engine: &mut Engine, viewport: (f64, f64)) {
        self.refresh(engine.options.orientation, viewport);
        self.go_to(self.current.unwrap_or(0) + by, engine, viewport);
    }

    fn decide(&mut self, engine: &mut Engine, viewport: (f64, f64)) {
        let Some(gesture) = self.last else {
            return;
        };
        if self.stopped || gesture.phase == Phase::TouchMove {
            return;
        }
        if self.options.kind == SnapKind::Lock && engine.user_data == UserData::Snap {
            return;
        }
        let axis = engine.options.orientation;
        let delta = axis.pick(gesture.dx, gesture.dy);
        let scroll = (engine.scroll() + delta).ceil();
        self.settle_on(scroll, delta, engine, viewport);
    }

    fn lands(&self, gesture: Gesture, engine: &Engine) -> bool {
        self.options.landing
            && !self.stopped
            && gesture.phase == Phase::TouchEnd
            && engine.scrolling == Scrolling::Smooth
            && engine.animate.is_running()
    }

    fn land(&mut self, gesture: Gesture, engine: &mut Engine, viewport: (f64, f64)) {
        self.timer.clear();
        let delta = engine.options.orientation.pick(gesture.dx, gesture.dy);
        let scroll = if self.options.kind == SnapKind::Lock {
            engine.scroll() + delta
        } else {
            engine.target
        };
        self.settle_on(scroll.ceil(), delta, engine, viewport);
    }

    fn settle_on(&mut self, scroll: f64, delta: f64, engine: &mut Engine, viewport: (f64, f64)) {
        let axis = engine.options.orientation;
        self.refresh(axis, viewport);
        if self.values.is_empty() {
            return;
        }
        let (previous, exact, next) = Detents::around(&self.values, scroll);
        let distance = |index: Option<usize>| {
            index.map_or(f64::INFINITY, |index| (scroll - self.values[index]).abs())
        };
        let chosen = if self.options.kind == SnapKind::Lock {
            if delta > 0.0 {
                next
            } else if delta < 0.0 {
                previous
            } else {
                None
            }
        } else if exact.is_some() {
            exact
        } else if distance(previous) < distance(next) {
            previous
        } else {
            next
        };
        let Some(index) = chosen else {
            return;
        };
        if distance(Some(index)) <= self.threshold(axis, viewport) {
            self.go_to(index as i64, engine, viewport);
        }
    }
}

/// Which engine a command addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The root engine.
    Root,
    /// The nested engine of the layer with this id.
    Nested(u64),
}

/// Which engine produced an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The root engine.
    Root,
    /// The nested engine of the layer with this id.
    Nested(u64),
    /// The snap controller.
    Snap,
}

/// An event with its origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEvent {
    /// Origin of the event.
    pub source: Source,
    /// The signal itself.
    pub signal: Signal,
}

/// Commands of the scroll area.
#[derive(Clone, Copy, Debug)]
pub enum ScrollCommand<'a> {
    /// Raw input and the layers under the pointer.
    Input(Input, &'a [Layer]),
    /// Scroll to a target with a request.
    ScrollTo(Scope, Target, Request),
    /// The host reports a native scroll position in pixels.
    NativeScroll(Scope, f64),
    /// The host reports the currently shown position in pixels; used for the glide offset.
    Shown(Scope, f64),
    /// New dimensions; position and animation are clamped to them.
    Resize(Scope, Dimensions),
    /// New dimensions; applied like `Resize` only when the scroll limit changes.
    Measure(Scope, Dimensions),
    /// Viewport width and height in pixels.
    Viewport(f64, f64),
    /// Starts a stopped engine.
    Start(Scope),
    /// Stops an engine.
    Stop(Scope),
    /// Locks an engine against scroll requests.
    Lock(Scope),
    /// Unlocks an engine.
    Unlock(Scope),
    /// Resets motion to the current native position.
    Reset(Scope),
    /// Sets the reduced-motion preference.
    ReducedMotion(bool),
    /// Sets or clears the current text selection.
    Selection(Option<Selection>),
    /// Reports whether overflow is clipped; used with auto toggle.
    Overflow(bool),
    /// A pointer button press, with the layers under the pointer; button 1 resets motion.
    Pointer(u16, &'a [Layer]),
    /// A click on links: current URL and link targets.
    Click(&'a str, &'a [&'a str]),
    /// Scrolls to an anchor target; rejected when anchors are off.
    Anchor(Target),
    /// Removes the nested engine of the layer with this id.
    Detach(u64),
    /// Creates the snap controller, replacing an existing one.
    SnapInit(SnapOptions),
    /// Adds a snap point at a position in pixels; the reply carries its id.
    SnapAdd(f64),
    /// Adds an element with its alignments; the reply carries its id.
    SnapAddElement(SnapRect, &'a [Align]),
    /// Updates the rectangle of the snap element with this id.
    SnapUpdate(u32, SnapRect),
    /// Removes the snap point or element with this id.
    SnapRemove(u32),
    /// Goes to the snap point with this index, clamped to the range.
    SnapGoTo(i64),
    /// Goes to the next snap point.
    SnapNext,
    /// Goes to the previous snap point.
    SnapPrevious,
    /// Resumes snapping.
    SnapStart,
    /// Pauses snapping.
    SnapStop,
}

impl ScrollCommand<'_> {
    /// Command name in `bereich.verb` form, for example `scroll.to`.
    pub fn name(&self) -> &'static str {
        match self {
            ScrollCommand::Input(..) => "scroll.input",
            ScrollCommand::ScrollTo(..) => "scroll.to",
            ScrollCommand::NativeScroll(..) => "scroll.native",
            ScrollCommand::Shown(..) => "scroll.shown",
            ScrollCommand::Resize(..) => "scroll.resize",
            ScrollCommand::Measure(..) => "scroll.measure",
            ScrollCommand::Viewport(..) => "scroll.viewport",
            ScrollCommand::Start(_) => "scroll.start",
            ScrollCommand::Stop(_) => "scroll.stop",
            ScrollCommand::Lock(_) => "scroll.lock",
            ScrollCommand::Unlock(_) => "scroll.unlock",
            ScrollCommand::Reset(_) => "scroll.reset",
            ScrollCommand::ReducedMotion(_) => "motion.reduce",
            ScrollCommand::Selection(_) => "selection.set",
            ScrollCommand::Overflow(_) => "overflow.set",
            ScrollCommand::Pointer(..) => "pointer.down",
            ScrollCommand::Click(..) => "link.click",
            ScrollCommand::Anchor(_) => "anchor.go",
            ScrollCommand::Detach(_) => "nested.detach",
            ScrollCommand::SnapInit(_) => "snap.init",
            ScrollCommand::SnapAdd(_) => "snap.add",
            ScrollCommand::SnapAddElement(..) => "snap.element",
            ScrollCommand::SnapUpdate(..) => "snap.update",
            ScrollCommand::SnapRemove(_) => "snap.remove",
            ScrollCommand::SnapGoTo(_) => "snap.go",
            ScrollCommand::SnapNext => "snap.next",
            ScrollCommand::SnapPrevious => "snap.previous",
            ScrollCommand::SnapStart => "snap.start",
            ScrollCommand::SnapStop => "snap.stop",
        }
    }

    pub(crate) fn finite(&self) -> bool {
        match self {
            ScrollCommand::Input(input, path) => input.finite() && path.iter().all(Layer::finite),
            ScrollCommand::ScrollTo(_, target, request) => target.finite() && request.finite(),
            ScrollCommand::NativeScroll(_, value)
            | ScrollCommand::Shown(_, value)
            | ScrollCommand::SnapAdd(value) => value.is_finite(),
            ScrollCommand::Resize(_, dimensions) | ScrollCommand::Measure(_, dimensions) => {
                dimensions.finite()
            }
            ScrollCommand::Viewport(width, height) => width.is_finite() && height.is_finite(),
            ScrollCommand::Selection(selection) => selection.as_ref().is_none_or(Selection::finite),
            ScrollCommand::Pointer(_, path) => path.iter().all(Layer::finite),
            ScrollCommand::Anchor(target) => target.finite(),
            ScrollCommand::SnapInit(options) => options.finite(),
            ScrollCommand::SnapAddElement(rect, _) | ScrollCommand::SnapUpdate(_, rect) => {
                rect.finite()
            }
            _ => true,
        }
    }
}

#[derive(Debug)]
struct Nest {
    engine: Engine,
    adopter: Option<u64>,
    used: u64,
}

#[derive(Debug)]
pub(crate) struct Scrollers {
    root: Engine,
    nested: Vec<Nest>,
    snap: Option<Snap>,
    outbox: Vec<ScrollEvent>,
    viewport: Option<(f64, f64)>,
    selection: Option<Selection>,
    resync: bool,
    clock: Option<f64>,
    interval: f64,
    anchor: String,
    pushing: bool,
    pushed: bool,
    uses: u64,
}

impl Scrollers {
    const INTERVAL_MIN_MS: f64 = 4.0;
    pub const NESTED_LIMIT: usize = 64;

    pub fn new(options: Options, dimensions: Dimensions, actual: f64) -> Result<Self, Invalid> {
        if !options.finite() {
            return Err(Invalid("options contain non-finite numbers"));
        }
        if !dimensions.finite() {
            return Err(Invalid("dimensions contain non-finite numbers"));
        }
        if !actual.is_finite() {
            return Err(Invalid("start position is not finite"));
        }
        let mut world = Self {
            root: Engine::build(options, dimensions, actual, None),
            nested: Vec::new(),
            snap: None,
            outbox: Vec::with_capacity(16),
            viewport: None,
            selection: None,
            resync: false,
            clock: None,
            interval: Gap::FRAME_MS,
            anchor: String::new(),
            pushing: false,
            pushed: false,
            uses: 0,
        };
        world.collect();
        Ok(world)
    }

    pub fn dispatch(&mut self, command: ScrollCommand<'_>) -> Reply {
        let watch = self.watching();
        let reply = self.run(command);
        self.settle(watch);
        reply
    }

    pub fn frame(&mut self, time: f64) -> Reply {
        if !time.is_finite() {
            return Reply::REJECTED;
        }
        if self.pushed || self.pushing {
            if !self.pushing {
                self.root.scrollend_due = true;
            }
            self.pushed = std::mem::take(&mut self.pushing);
        }
        let watch = self.watching();
        self.tick(time);
        self.settle(watch);
        Reply::NONE
    }

    fn watching(&self) -> bool {
        !self.resync && !self.animating()
    }

    fn settle(&mut self, watch: bool) {
        if watch && self.animating() {
            self.resync = true;
        }
        self.collect();
    }

    pub(crate) fn push(&mut self, delta: [f64; 2]) -> [f64; 2] {
        let axis = self.root.options.orientation;
        let amount = axis.pick(delta[0], delta[1]);
        if amount == 0.0 || !amount.is_finite() {
            return [0.0, 0.0];
        }
        let before = self.root.animated();
        self.dispatch(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(before + amount),
            Request {
                immediate: true,
                ..Request::default()
            },
        ));
        self.root.scrollend_due = false;
        let moved = self.root.animated() - before;
        self.pushing |= moved != 0.0;
        let limit = self.root.limit();
        let moved = if self.root.options.infinite && limit > 0.0 {
            Maths::wrap(moved, -limit / 2.0, limit / 2.0)
        } else {
            moved
        };
        [axis.pick(moved, 0.0), axis.pick(0.0, moved)]
    }

    pub fn drain(&mut self) -> Drain<'_, ScrollEvent> {
        self.outbox.drain(..)
    }

    pub(crate) fn spill(&mut self, spill: &mut Spill) {
        spill.trim(&mut self.outbox);
    }

    pub fn root(&self) -> &Engine {
        &self.root
    }

    pub fn nested(&self, id: u64) -> Option<&Engine> {
        self.slot(id).map(|slot| &self.nested[slot].engine)
    }

    pub fn nested_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.nested.iter().filter_map(|nest| nest.engine.layer)
    }

    pub fn snap(&self) -> Option<&Snap> {
        self.snap.as_ref()
    }

    pub fn anchor(&self) -> &str {
        &self.anchor
    }

    pub fn viewport(&self) -> (f64, f64) {
        let root = self.root.dimensions();
        self.viewport.unwrap_or((root.width, root.height))
    }

    pub fn needs_frame(&self) -> bool {
        self.root.needs_frame()
            || self.pushed
            || self.nested.iter().any(|nest| nest.engine.needs_frame())
            || self.snap.as_ref().is_some_and(|snap| snap.timer.armed())
    }

    fn animating(&self) -> bool {
        self.root.animate.is_running()
            || self
                .nested
                .iter()
                .any(|nest| nest.engine.animate.is_running())
    }

    fn slot(&self, id: u64) -> Option<usize> {
        self.nested
            .iter()
            .position(|nest| nest.engine.layer == Some(id))
    }

    fn owner(&self, layer: Option<u64>) -> &Engine {
        layer
            .and_then(|id| self.slot(id))
            .map_or(&self.root, |slot| &self.nested[slot].engine)
    }

    fn scoped(&mut self, scope: Scope) -> Option<&mut Engine> {
        match scope {
            Scope::Root => Some(&mut self.root),
            Scope::Nested(id) => {
                let slot = self.slot(id)?;
                Some(&mut self.nested[slot].engine)
            }
        }
    }

    fn with(&mut self, scope: Scope, action: impl FnOnce(&mut Engine)) -> Reply {
        match self.scoped(scope) {
            Some(engine) => {
                action(engine);
                Reply::NONE
            }
            None => Reply::UNKNOWN,
        }
    }

    fn resnap(&mut self) {
        let viewport = self.viewport();
        let axis = self.root.options.orientation;
        if let Some(snap) = self.snap.as_mut() {
            snap.refresh(axis, viewport);
        }
    }

    fn with_snap(
        &mut self,
        action: impl FnOnce(&mut Snap, &mut Engine, (f64, f64)) -> Reply,
    ) -> Reply {
        let viewport = self.viewport();
        match self.snap.as_mut() {
            Some(snap) => action(snap, &mut self.root, viewport),
            None => Reply::UNKNOWN,
        }
    }

    fn run(&mut self, command: ScrollCommand<'_>) -> Reply {
        match command {
            ScrollCommand::Input(input, path) => self.input(input, path),
            ScrollCommand::ScrollTo(scope, target, request) => {
                self.with(scope, |engine| engine.scroll_to(target, request))
            }
            ScrollCommand::NativeScroll(scope, value) => {
                self.with(scope, |engine| engine.native_scroll(value))
            }
            ScrollCommand::Shown(scope, value) => self.with(scope, |engine| engine.shown(value)),
            ScrollCommand::Resize(scope, dimensions) => {
                let reply = self.with(scope, |engine| engine.resize(dimensions));
                self.resnap();
                reply
            }
            ScrollCommand::Measure(scope, dimensions) => {
                let reply = self.with(scope, |engine| engine.measure(dimensions));
                self.resnap();
                reply
            }
            ScrollCommand::Viewport(width, height) => {
                self.viewport = Some((width, height));
                self.resnap();
                Reply::NONE
            }
            ScrollCommand::Start(scope) => self.with(scope, Engine::start),
            ScrollCommand::Stop(scope) => self.with(scope, Engine::stop),
            ScrollCommand::Lock(scope) => self.with(scope, Engine::lock),
            ScrollCommand::Unlock(scope) => self.with(scope, Engine::unlock),
            ScrollCommand::Reset(scope) => self.with(scope, Engine::reset),
            ScrollCommand::ReducedMotion(reduce) => {
                self.root.reduce(reduce);
                for nest in &mut self.nested {
                    nest.engine.reduce(reduce);
                }
                Reply::NONE
            }
            ScrollCommand::Selection(selection) => {
                self.selection = selection;
                Reply::NONE
            }
            ScrollCommand::Overflow(clipped) => {
                self.root.overflow(clipped);
                Reply::NONE
            }
            ScrollCommand::Pointer(button, path) => {
                for layer in path {
                    if let Some(slot) = self.slot(layer.id) {
                        self.nested[slot].engine.pointer(button);
                    }
                }
                self.root.pointer(button);
                Reply::NONE
            }
            ScrollCommand::Click(current, links) => self.click(current, links),
            ScrollCommand::Anchor(target) => match self.root.options.anchors {
                Some(request) => {
                    self.root.scroll_to(target, request);
                    Reply::NONE
                }
                None => Reply::REJECTED,
            },
            ScrollCommand::Detach(id) => self.detach(id),
            ScrollCommand::SnapInit(options) => {
                if self.root.flight.open && self.root.flight.data == UserData::Snap {
                    self.root.reset();
                }
                let mut snap = Snap::new(options);
                snap.next_id = self.snap.as_ref().map_or(0, |old| old.next_id);
                self.snap = Some(snap);
                Reply::NONE
            }
            ScrollCommand::SnapAdd(value) => self.with_snap(|snap, _, _| {
                snap.add(value)
                    .map_or(Reply::REJECTED, |id| Reply::created(u64::from(id)))
            }),
            ScrollCommand::SnapAddElement(rect, aligns) => self.with_snap(|snap, _, _| {
                snap.add_element(rect, aligns)
                    .map_or(Reply::REJECTED, |id| Reply::created(u64::from(id)))
            }),
            ScrollCommand::SnapUpdate(id, rect) => self.with_snap(|snap, _, _| {
                if snap.update(id, rect) {
                    Reply::NONE
                } else {
                    Reply::UNKNOWN
                }
            }),
            ScrollCommand::SnapRemove(id) => self.with_snap(|snap, _, _| {
                if snap.remove(id) {
                    Reply::NONE
                } else {
                    Reply::UNKNOWN
                }
            }),
            ScrollCommand::SnapGoTo(index) => self.with_snap(|snap, engine, viewport| {
                snap.go_to(index, engine, viewport);
                Reply::NONE
            }),
            ScrollCommand::SnapNext => self.with_snap(|snap, engine, viewport| {
                snap.step(1, engine, viewport);
                Reply::NONE
            }),
            ScrollCommand::SnapPrevious => self.with_snap(|snap, engine, viewport| {
                snap.step(-1, engine, viewport);
                Reply::NONE
            }),
            ScrollCommand::SnapStart => self.with_snap(|snap, _, _| {
                snap.stopped = false;
                Reply::NONE
            }),
            ScrollCommand::SnapStop => self.with_snap(|snap, _, _| {
                snap.stopped = true;
                Reply::NONE
            }),
        }
    }

    fn input(&mut self, input: Input, path: &[Layer]) -> Reply {
        let mut reply = Reply::NONE;
        for index in 0..path.len() {
            if let Some(slot) = self.slot(path[index].id) {
                let stopped = reply.contains(Reply::STOP);
                reply = reply.with(self.route(Some(slot), input, &path[..index], stopped));
            }
        }
        let stopped = reply.contains(Reply::STOP);
        reply.with(self.route(None, input, path, stopped))
    }

    fn route(&mut self, slot: Option<usize>, input: Input, path: &[Layer], stopped: bool) -> Reply {
        let viewport = self.viewport();
        let selection = self.selection;
        self.uses += 1;
        if let Some(slot) = slot {
            self.nested[slot].used = self.uses;
        }
        let engine = match slot {
            Some(slot) => &mut self.nested[slot].engine,
            None => &mut self.root,
        };
        let gesture = engine.input.read(input, viewport);
        if !gesture.finite() {
            return Reply::REJECTED;
        }
        let mut owner = engine.layer;
        let mut outcome = engine.handle(gesture, path, selection, stopped);
        engine.tell_stretch();
        if slot.is_none()
            && let Some(snap) = self.snap.as_mut()
        {
            snap.record(gesture);
            if matches!(outcome, Outcome::Reply(_)) && snap.lands(gesture, engine) {
                snap.land(gesture, engine, viewport);
            }
        }
        let mut scope = path;
        loop {
            let index = match outcome {
                Outcome::Reply(reply) => return reply,
                Outcome::Adopt(index) => index,
            };
            let layer = scope[index];
            if self.slot(layer.id).is_some() {
                return Reply::NONE;
            }
            if self.nested.len() >= Self::NESTED_LIMIT && !self.evict() {
                return Reply::REJECTED;
            }
            let mut child = self.owner(owner).adopt(&layer, gesture);
            scope = &scope[..index];
            outcome = child.handle(gesture, scope, selection, false);
            self.uses += 1;
            self.nested.push(Nest {
                engine: child,
                adopter: owner,
                used: self.uses,
            });
            owner = Some(layer.id);
        }
    }

    fn tick(&mut self, time: f64) {
        let mut last = self.clock.unwrap_or(time);
        self.clock = Some(time);
        let gap = time - last;
        let resync = self.resync;
        self.resync = false;
        if resync && gap > Gap::LONGEST_MS {
            last = time - self.interval;
        } else if gap > 0.0 {
            self.interval = gap.clamp(Self::INTERVAL_MIN_MS, Gap::LONGEST_MS);
        }
        self.root.frame(last, time);
        for nest in &mut self.nested {
            nest.engine.frame(last, time);
        }
        let viewport = self.viewport();
        if let Some(snap) = self.snap.as_mut()
            && snap.timer.fire(time)
        {
            snap.decide(&mut self.root, viewport);
        }
    }

    fn click(&mut self, current: &str, links: &[&str]) -> Reply {
        if self.root.options.anchors.is_some() {
            let decoded = links
                .iter()
                .filter_map(|link| Url::anchor(current, link))
                .find_map(Url::decode);
            if let Some(decoded) = decoded {
                self.anchor = decoded;
                return Reply::ANCHOR;
            }
        }
        if links.iter().any(|link| Url::leaves_page(current, link)) {
            self.root.navigate();
        }
        Reply::NONE
    }

    fn evict(&mut self) -> bool {
        let victim = self
            .nested
            .iter()
            .filter(|nest| !nest.engine.needs_frame() && !nest.engine.touching)
            .filter(|nest| {
                !self
                    .nested
                    .iter()
                    .any(|other| other.adopter.is_some() && other.adopter == nest.engine.layer)
            })
            .min_by_key(|nest| nest.used)
            .and_then(|nest| nest.engine.layer);
        victim.is_some_and(|id| self.detach(id) != Reply::UNKNOWN)
    }

    fn detach(&mut self, id: u64) -> Reply {
        if self.slot(id).is_none() {
            return Reply::UNKNOWN;
        }
        let mut doomed = vec![id];
        let mut grown = true;
        while grown {
            grown = false;
            for nest in &self.nested {
                let layer = nest.engine.layer.unwrap_or_default();
                if nest
                    .adopter
                    .is_some_and(|adopter| doomed.contains(&adopter))
                    && !doomed.contains(&layer)
                {
                    doomed.push(layer);
                    grown = true;
                }
            }
        }
        self.nested.retain(|nest| {
            !nest
                .engine
                .layer
                .is_some_and(|layer| doomed.contains(&layer))
        });
        Reply::NONE
    }

    fn collect(&mut self) {
        self.root.sync_flags();
        for signal in self.root.outbox.drain(..) {
            self.outbox.push(ScrollEvent {
                source: Source::Root,
                signal,
            });
            let Some(snap) = self.snap.as_mut() else {
                continue;
            };
            let announced = match signal {
                Signal::Start {
                    data: UserData::Snap,
                    ..
                } => {
                    snap.active = snap.pending;
                    let (index, value) = snap.active;
                    Some(Signal::SnapStart { index, value })
                }
                Signal::Complete {
                    data: UserData::Snap,
                    ..
                } => {
                    let (index, value) = snap.active;
                    Some(Signal::SnapComplete { index, value })
                }
                _ => None,
            };
            if let Some(signal) = announced {
                self.outbox.push(ScrollEvent {
                    source: Source::Snap,
                    signal,
                });
            }
        }
        for nest in &mut self.nested {
            nest.engine.sync_flags();
            let source = Source::Nested(nest.engine.layer.unwrap_or_default());
            self.outbox.extend(
                nest.engine
                    .outbox
                    .drain(..)
                    .map(|signal| ScrollEvent { source, signal }),
            );
        }
    }
}

/// How a watch's progress is derived from the scroll position.
#[derive(Clone, Copy, Debug, Default)]
pub enum Coupling {
    /// No progress is reported.
    Off,
    /// Progress follows the raw value.
    #[default]
    Direct,
    /// Progress follows the raw value with smoothing.
    Smooth(Motion),
    /// Progress is the raw value passed through an easing.
    Eased(Easing),
}

/// Definition of a scroll-linked watch.
#[derive(Clone, Copy, Debug)]
pub struct WatchSpec {
    /// Engine whose scroll position is watched.
    pub scope: Scope,
    /// Start position of the watched range in pixels.
    pub start: f64,
    /// Size of the watched range in pixels.
    pub size: f64,
    /// Edge pairing at which the watch is entered.
    pub enter: Edge,
    /// Edge pairing at which the watch is left.
    pub leave: Edge,
    /// How progress is derived.
    pub coupling: Coupling,
    /// Finish after the first pass.
    pub once: bool,
    /// Group number used to pause or discard watches together.
    pub group: u32,
}

impl WatchSpec {
    /// A watch on the root scroll over a range at `start` with `size` pixels, direct coupling.
    pub const fn new(start: f64, size: f64) -> Self {
        Self {
            scope: Scope::Root,
            start,
            size,
            enter: Edge::new(Side::End, Side::Start),
            leave: Edge::new(Side::Start, Side::End),
            coupling: Coupling::Direct,
            once: false,
            group: 0,
        }
    }

    fn finite(&self) -> bool {
        let coupling = match self.coupling {
            Coupling::Off | Coupling::Direct => true,
            Coupling::Smooth(motion) => motion.finite(),
            Coupling::Eased(easing) => easing.standalone(),
        };
        self.start.is_finite()
            && self.size.is_finite()
            && self.size >= 0.0
            && self.enter.finite()
            && self.leave.finite()
            && coupling
    }
}

/// What a watch drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    /// Scrubs the clip with the progress.
    Clip(Handle),
    /// Plays a cue on each of: enter forward, leave forward, enter backward, leave backward.
    Cues(Handle, [Cue; 4]),
    /// Writes the progress into a lane channel.
    Lane {
        /// Lane that receives the value.
        lane: Handle,
        /// Channel of the lane.
        channel: u8,
        /// Value written at progress 0.
        from: f64,
        /// Value written at progress 1.
        to: f64,
    },
}

impl Link {
    fn finite(&self) -> bool {
        match self {
            Link::Lane { from, to, .. } => from.is_finite() && to.is_finite(),
            Link::Clip(_) | Link::Cues(..) => true,
        }
    }

    fn order(&self, signal: WatchSignal) -> Option<WatchOrder> {
        match (*self, signal) {
            (Link::Clip(clip), WatchSignal::Progress(progress)) => {
                Some(WatchOrder::Scrub(clip, progress))
            }
            (
                Link::Lane {
                    lane,
                    channel,
                    from,
                    to,
                },
                WatchSignal::Progress(progress),
            ) => Some(WatchOrder::Put(
                lane,
                channel,
                Maths::lerp(from, to, progress),
            )),
            (Link::Cues(clip, cues), signal) => {
                let at = match signal {
                    WatchSignal::Enter { backward: false } => 0,
                    WatchSignal::Leave { backward: false } => 1,
                    WatchSignal::Enter { backward: true } => 2,
                    WatchSignal::Leave { backward: true } => 3,
                    _ => return None,
                };
                (cues[at] != Cue::None).then_some(WatchOrder::Cue(clip, cues[at]))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum WatchOrder {
    Scrub(Handle, f64),
    Cue(Handle, Cue),
    Put(Handle, u8, f64),
}

/// Commands of the watch area.
#[derive(Clone, Copy, Debug)]
pub enum WatchCommand<'a> {
    /// Adds a watch from a spec.
    Add(&'a WatchSpec),
    /// Updates the start and size of a watch, in pixels.
    Update(Handle, f64, f64),
    /// Removes a watch.
    Remove(Handle),
    /// Sets or clears the link of a watch.
    Link(Handle, Option<Link>),
}

impl WatchCommand<'_> {
    /// Command name in `bereich.verb` form, for example `watch.add`.
    pub fn name(&self) -> &'static str {
        match self {
            WatchCommand::Add(_) => "watch.add",
            WatchCommand::Update(..) => "watch.update",
            WatchCommand::Remove(_) => "watch.remove",
            WatchCommand::Link(..) => "watch.link",
        }
    }

    /// True when all numbers in the command are valid.
    pub fn finite(&self) -> bool {
        match self {
            WatchCommand::Add(spec) => spec.finite(),
            WatchCommand::Update(_, start, size) => {
                start.is_finite() && size.is_finite() && *size >= 0.0
            }
            WatchCommand::Remove(_) => true,
            WatchCommand::Link(_, link) => link.is_none_or(|link| link.finite()),
        }
    }
}

/// A notification emitted by a watch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WatchSignal {
    /// The range was entered.
    Enter {
        /// Crossed while scrolling backward.
        backward: bool,
    },
    /// The range was left.
    Leave {
        /// Crossed while scrolling backward.
        backward: bool,
    },
    /// Progress changed to this value, 0..1.
    Progress(f64),
    /// Smoothed progress has caught up with the raw value.
    SyncComplete,
    /// A one-shot watch finished.
    Done,
}

/// A watch signal with its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WatchEvent {
    /// Handle of the watch.
    pub watch: Handle,
    /// The signal.
    pub signal: WatchSignal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Zone {
    Before,
    Inside,
    After,
}

/// A scroll-linked range with enter, leave and progress.
#[derive(Debug)]
pub struct Watch {
    id: Handle,
    spec: WatchSpec,
    animate: Animate,
    scale: f64,
    zone: Zone,
    from: f64,
    distance: f64,
    raw: f64,
    shown: Option<f64>,
    seen: Option<[f64; 3]>,
    backward: bool,
    syncing: bool,
    paused: bool,
    done: bool,
    link: Option<Link>,
}

impl Watch {
    const WIDEST: f64 = 1e7;

    /// Shown progress, 0..1; 0 before the first value.
    pub fn progress(&self) -> f64 {
        self.shown.unwrap_or(0.0)
    }

    /// Raw progress before easing or smoothing.
    pub fn raw(&self) -> f64 {
        self.raw
    }

    /// Scroll positions in pixels where the range starts and ends.
    pub fn span(&self) -> (f64, f64) {
        (self.from, self.from + self.distance)
    }

    /// True while the scroll position is inside the range.
    pub fn is_inside(&self) -> bool {
        self.zone == Zone::Inside
    }

    /// True after a one-shot watch has finished.
    pub fn is_done(&self) -> bool {
        self.done
    }

    fn live(&self) -> bool {
        !self.paused && !self.done
    }

    fn view(&self, scroll: &Scrollers) -> Option<[f64; 3]> {
        let engine = match self.spec.scope {
            Scope::Root => Some(scroll.root()),
            Scope::Nested(id) => scroll.nested(id),
        }?;
        let axis = engine.options.orientation;
        let dimensions = engine.dimensions();
        Some([
            engine.scroll(),
            axis.pick(dimensions.width, dimensions.height),
            engine.limit(),
        ])
    }

    fn pixel(&self, scroll: &Scrollers) -> f64 {
        let pixel = scroll.root().options.pixel;
        if pixel > 0.0 { pixel } else { 1.0 }
    }

    fn pending(&self, scroll: &Scrollers) -> bool {
        self.live()
            && (self.animate.is_running()
                || self
                    .view(scroll)
                    .is_some_and(|view| self.seen != Some(view)))
    }

    fn measure(&mut self, view: [f64; 3]) {
        let [_, viewport, limit] = view;
        let spec = &self.spec;
        let from = spec.enter.position(spec.start, spec.size, viewport, limit);
        let to = spec.leave.position(spec.start, spec.size, viewport, limit);
        let usable = |value: f64| if value.is_finite() { value } else { 0.0 };
        self.from = usable(from);
        self.distance = usable(to - from).max(0.0);
    }

    fn emit(&self, outbox: &mut Vec<WatchEvent>, signal: WatchSignal) {
        outbox.push(WatchEvent {
            watch: self.id,
            signal,
        });
    }

    fn cross(&mut self, position: f64, outbox: &mut Vec<WatchEvent>) {
        let end = self.from + self.distance;
        let zone = if position < self.from {
            Zone::Before
        } else if self.distance > 0.0 && position <= end {
            Zone::Inside
        } else {
            Zone::After
        };
        let before = self.zone;
        self.zone = zone;
        if zone > before {
            if before == Zone::Before {
                self.emit(outbox, WatchSignal::Enter { backward: false });
            }
            if zone == Zone::After {
                self.emit(outbox, WatchSignal::Leave { backward: false });
            }
        } else if zone < before {
            if before == Zone::After {
                self.emit(outbox, WatchSignal::Enter { backward: true });
            }
            if zone == Zone::Before {
                self.emit(outbox, WatchSignal::Leave { backward: true });
            }
        }
    }

    fn follow(&mut self, motion: Motion, seconds: f64, pixel: f64) -> f64 {
        let scale = self.distance.min(Self::WIDEST);
        if scale <= 0.0 || self.shown.is_none() {
            self.animate.stop();
            return self.raw;
        }
        if scale != self.scale {
            self.scale = scale;
            self.animate.stop();
        }
        let goal = self.raw * scale;
        if self.animate.is_running() {
            if goal != self.animate.to() {
                let value = self.animate.value();
                self.animate.retarget(value, goal);
            }
        } else {
            let value = Maths::unit(self.progress()) * scale;
            if (goal - value).abs() < pixel / 2.0 {
                return self.raw;
            }
            self.animate.start(value, goal, motion.settled());
            self.syncing = true;
        }
        let Some(step) = self.animate.advance(seconds) else {
            return self.raw;
        };
        if step.completed || (goal - step.value).abs() < pixel / 2.0 {
            self.animate.stop();
            return self.raw;
        }
        Maths::ratio(step.value, scale)
    }

    fn evaluate(&mut self, view: [f64; 3], seconds: f64, pixel: f64, outbox: &mut Vec<WatchEvent>) {
        let position = view[0];
        self.seen = Some(view);
        self.raw = if self.distance > 0.0 {
            Maths::ratio(position - self.from, self.distance)
        } else if position < self.from {
            0.0
        } else {
            1.0
        };
        self.cross(position, outbox);
        let next = match self.spec.coupling {
            Coupling::Off => None,
            Coupling::Direct => Some(self.raw),
            Coupling::Eased(easing) => Some(easing.apply(self.raw)),
            Coupling::Smooth(motion) => Some(self.follow(motion, seconds, pixel)),
        };
        if let Some(next) = next.filter(|next| next.is_finite())
            && self.shown != Some(next)
        {
            self.shown = Some(next);
            self.emit(outbox, WatchSignal::Progress(next));
        }
        let resting = !self.animate.is_running();
        if self.syncing && resting {
            self.syncing = false;
            self.emit(outbox, WatchSignal::SyncComplete);
        }
        if self.spec.once && self.zone == Zone::After && resting {
            self.done = true;
            self.emit(outbox, WatchSignal::Done);
        }
    }
}

#[derive(Debug)]
pub(crate) struct Watches {
    watches: Slots<Watch>,
    order: Vec<u32>,
    outbox: Vec<WatchEvent>,
    orders: Vec<WatchOrder>,
    gap: Gap,
}

impl Watches {
    pub const LIMIT: usize = 4096;
    const SIGNALS: usize = 5;

    pub const fn new() -> Self {
        Self {
            watches: Slots::new(Self::LIMIT),
            order: Vec::new(),
            outbox: Vec::new(),
            orders: Vec::new(),
            gap: Gap::new(),
        }
    }

    pub(crate) fn dispatch(&mut self, command: WatchCommand<'_>) -> Reply {
        match command {
            WatchCommand::Add(spec) => {
                let watch = Watch {
                    id: Handle::from_raw(0),
                    spec: *spec,
                    animate: Animate::default(),
                    scale: 0.0,
                    zone: Zone::Before,
                    from: 0.0,
                    distance: 0.0,
                    raw: 0.0,
                    shown: None,
                    seen: None,
                    backward: false,
                    syncing: false,
                    paused: false,
                    done: false,
                    link: None,
                };
                let Some(handle) = self.watches.insert(watch) else {
                    return Reply::REJECTED;
                };
                if let Some(watch) = self.watches.at_mut(handle.index() as usize) {
                    watch.id = handle;
                }
                self.order.push(handle.index());
                let room = self.order.len() * Self::SIGNALS;
                self.outbox.reserve(room.saturating_sub(self.outbox.len()));
                self.orders.reserve(room.saturating_sub(self.orders.len()));
                Reply::created(handle.raw())
            }
            WatchCommand::Update(handle, start, size) => {
                let Some(index) = self.watches.slot(handle) else {
                    return Reply::UNKNOWN;
                };
                if let Some(watch) = self.watches.at_mut(index) {
                    watch.spec.start = start;
                    watch.spec.size = size;
                    watch.seen = None;
                    watch.done = false;
                }
                Reply::NONE
            }
            WatchCommand::Link(handle, link) => {
                let Some(index) = self.watches.slot(handle) else {
                    return Reply::UNKNOWN;
                };
                if let Some(watch) = self.watches.at_mut(index) {
                    watch.link = link;
                    watch.shown = None;
                    watch.seen = None;
                    watch.done = false;
                }
                Reply::NONE
            }
            WatchCommand::Remove(handle) => match self.watches.remove(handle) {
                Some(_) => {
                    self.order.retain(|index| *index != handle.index());
                    Reply::NONE
                }
                None => Reply::UNKNOWN,
            },
        }
    }

    pub(crate) fn pause(&mut self, group: u32, paused: bool) {
        for index in 0..self.watches.span() {
            if let Some(watch) = self.watches.at_mut(index)
                && watch.spec.group == group
            {
                watch.paused = paused;
                watch.seen = None;
            }
        }
    }

    pub(crate) fn discard(&mut self, group: u32) {
        for index in 0..self.watches.span() {
            let member = self
                .watches
                .peek(index)
                .is_some_and(|watch| watch.spec.group == group);
            if let Some(handle) = self.watches.handle(index).filter(|_| member) {
                self.dispatch(WatchCommand::Remove(handle));
            }
        }
    }

    pub(crate) fn frame(&mut self, time: f64, scroll: &Scrollers) {
        if !time.is_finite() {
            return;
        }
        let seconds = self.gap.elapsed(time) * 0.001;
        if self.order.is_empty() {
            return;
        }
        let mut sorted = true;
        let mut previous = f64::NEG_INFINITY;
        for index in &self.order {
            let Some(watch) = self.watches.at_mut(*index as usize) else {
                continue;
            };
            if let Some(view) = watch.view(scroll) {
                watch.backward = watch.seen.is_some_and(|seen| view[0] < seen[0]);
                if watch.seen != Some(view) {
                    watch.measure(view);
                }
            }
            sorted &= previous <= watch.from;
            previous = watch.from;
        }
        if !sorted {
            let watches = &self.watches;
            self.order.sort_unstable_by(|a, b| {
                let from = |index: &u32| watches.peek(*index as usize).map_or(0.0, |w| w.from);
                from(a).total_cmp(&from(b)).then(a.cmp(b))
            });
        }
        let count = self.order.len();
        for backward in [false, true] {
            for step in 0..count {
                let at = if backward { count - 1 - step } else { step };
                let Some(watch) = self.watches.at_mut(self.order[at] as usize) else {
                    continue;
                };
                if watch.backward != backward || !watch.live() {
                    continue;
                }
                if let Some(view) = watch
                    .view(scroll)
                    .filter(|view| watch.animate.is_running() || watch.seen != Some(*view))
                {
                    let pixel = watch.pixel(scroll);
                    let first = self.outbox.len();
                    watch.evaluate(view, seconds, pixel, &mut self.outbox);
                    if let Some(link) = watch.link {
                        let fresh = self.outbox[first..].iter();
                        self.orders
                            .extend(fresh.filter_map(|event| link.order(event.signal)));
                    }
                }
            }
        }
    }

    pub(crate) fn needs_frame(&self, scroll: &Scrollers) -> bool {
        (0..self.watches.span()).any(|index| {
            self.watches
                .peek(index)
                .is_some_and(|watch| watch.pending(scroll))
        })
    }

    pub(crate) fn get(&self, handle: Handle) -> Option<&Watch> {
        self.watches.get(handle)
    }

    pub(crate) fn capacity(&self) -> usize {
        self.outbox.capacity() + self.order.capacity() + self.orders.capacity()
    }

    pub(crate) fn orders(&mut self) -> Drain<'_, WatchOrder> {
        self.orders.drain(..)
    }

    pub(crate) fn drain(&mut self) -> Drain<'_, WatchEvent> {
        self.outbox.drain(..)
    }

    pub(crate) fn spill(&mut self, spill: &mut Spill) {
        spill.trim(&mut self.outbox);
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    struct Bench {
        world: World,
        now: f64,
    }

    impl Bench {
        fn new(options: Options) -> Self {
            Self::sized(options, Dimensions::new(800.0, 1000.0, 800.0, 11000.0))
        }

        fn sized(options: Options, dimensions: Dimensions) -> Self {
            let mut world = World::new(options, dimensions, 0.0).expect("valid options");
            world.drain().for_each(drop);
            Self { world, now: 0.0 }
        }

        fn send<'a>(&mut self, command: impl Into<Command<'a>>) -> Reply {
            let reply = self.world.dispatch(command);
            self.world.drain().for_each(drop);
            reply
        }

        fn touch(&mut self, input: Input, path: &[Layer]) -> Reply {
            self.send(ScrollCommand::Input(input, path))
        }

        fn finger(y: f64) -> Input {
            Input::TouchMove {
                x: 0.0,
                y,
                cancelable: true,
            }
        }

        fn frames(&mut self, count: usize) {
            for _ in 0..count {
                self.now += 1000.0 / 60.0;
                self.send(Command::Frame(self.now));
            }
        }

        fn root(&self) -> &Engine {
            self.world.root()
        }

        fn quiet(&mut self) {
            for _ in 0..2000 {
                if !self.world.needs_frame() {
                    return;
                }
                self.frames(1);
            }
        }

        fn current(&self) -> Option<usize> {
            self.world.snap().and_then(Snap::current)
        }
    }

    #[test]
    fn a_refused_snap_step_keeps_the_index() {
        let mut bench = Bench::new(Options::default());
        bench.send(ScrollCommand::SnapInit(SnapOptions {
            kind: SnapKind::Lock,
            ..SnapOptions::default()
        }));
        for point in [0.0, 1000.0, 2000.0, 3000.0] {
            bench.send(ScrollCommand::SnapAdd(point));
        }
        bench.send(ScrollCommand::SnapNext);
        assert!(bench.root().is_locked());
        bench.send(ScrollCommand::SnapNext);
        assert_eq!(bench.current(), Some(1));
        bench.quiet();
        assert_eq!(bench.root().animated(), 1000.0);
        bench.send(ScrollCommand::SnapNext);
        bench.quiet();
        assert_eq!(bench.root().animated(), 2000.0);
        assert_eq!(bench.current(), Some(2));
        bench.send(ScrollCommand::Stop(Scope::Root));
        bench.send(ScrollCommand::SnapGoTo(0));
        assert_eq!(bench.current(), Some(2));
    }

    #[test]
    fn the_snap_index_follows_its_point_through_a_viewport_change() {
        let mut bench = Bench::new(Options::default());
        bench.send(ScrollCommand::SnapInit(SnapOptions::default()));
        bench.send(ScrollCommand::Viewport(800.0, 800.0));
        bench.send(ScrollCommand::SnapAdd(1000.0));
        bench.send(ScrollCommand::SnapAdd(2000.0));
        bench.send(ScrollCommand::SnapAddElement(
            SnapRect {
                top: 1000.0,
                left: 0.0,
                width: 800.0,
                height: 1000.0,
            },
            &[Align::Center],
        ));
        bench.send(ScrollCommand::SnapGoTo(1));
        bench.quiet();
        assert_eq!(bench.root().animated(), 1100.0);
        bench.send(ScrollCommand::Viewport(800.0, 1400.0));
        assert_eq!(bench.current(), Some(0));
        bench.send(ScrollCommand::SnapNext);
        bench.quiet();
        assert_eq!(bench.root().animated(), 1000.0);
    }

    #[test]
    fn an_idle_nested_area_makes_room_when_the_limit_is_reached() {
        let mut bench = Bench::new(Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        });
        for id in 1..=70_u64 {
            let area = Layer {
                id,
                ..panel(2000.0, 500.0)
            };
            let reply = bench.send(ScrollCommand::Input(Input::wheel(0.0, 50.0), &[area]));
            assert!(!reply.contains(Reply::REJECTED), "Fläche {id}");
            bench.quiet();
        }
        let ids: Vec<u64> = bench.world.nested_ids().collect();
        assert_eq!(ids.len(), World::NESTED_LIMIT);
        assert!(!ids.contains(&1) && !ids.contains(&6), "{ids:?}");
        assert!(ids.contains(&7) && ids.contains(&70), "{ids:?}");
    }

    fn panel(scroll_height: f64, scroll_top: f64) -> Layer {
        Layer {
            id: 1,
            bits: Layer::OVERFLOW_Y | Layer::OVERSCROLL_AUTO_Y,
            scroll_width: 500.0,
            scroll_height,
            client_width: 500.0,
            client_height: 500.0,
            scroll_left: 0.0,
            scroll_top,
        }
    }

    #[test]
    fn a_fractional_nested_end_hands_the_wheel_on() {
        let end = panel(2000.4, 1500.4);
        assert!(!end.scrolls(0.0, 100.0));
        assert!(end.scrolls(0.0, -100.0));
        let mut bench = Bench::new(Options {
            allow_nested: Nesting::Smooth,
            ..Options::default()
        });
        bench.send(ScrollCommand::Input(Input::wheel(0.0, 100.0), &[end]));
        assert_eq!(bench.root().target(), 100.0);
        assert_eq!(bench.world.nested_ids().count(), 0);
        let middle = panel(2000.4, 700.0);
        assert!(middle.scrolls(0.0, 100.0));
    }

    #[test]
    fn stop_or_lock_during_a_touch_lets_the_touch_end() {
        let rubber = Options {
            sync_touch: true,
            rubber: Rubber::new(0.5, 100.0),
            ..Options::default()
        };
        for command in [
            ScrollCommand::Stop(Scope::Root),
            ScrollCommand::Lock(Scope::Root),
        ] {
            let mut bench = Bench::new(rubber);
            bench.touch(Input::TouchStart { x: 0.0, y: 500.0 }, &[]);
            bench.touch(Bench::finger(400.0), &[]);
            bench.send(command);
            bench.touch(Bench::finger(300.0), &[]);
            bench.touch(Input::TouchEnd, &[]);
            assert!(!bench.root().is_touching(), "{command:?}");
            assert!(!bench.root().band.held, "{command:?}");
        }
    }

    #[test]
    fn a_touch_ending_inside_a_nested_area_releases_the_root() {
        let mut bench = Bench::new(Options {
            sync_touch: true,
            rubber: Rubber::new(0.5, 100.0),
            allow_nested: Nesting::Smooth,
            ..Options::default()
        });
        let inner = panel(2000.0, 700.0);
        bench.send(ScrollCommand::Input(Input::wheel(0.0, 10.0), &[inner]));
        assert_eq!(bench.world.nested_ids().count(), 1);
        bench.touch(Input::TouchStart { x: 0.0, y: 500.0 }, &[inner]);
        assert!(
            bench
                .touch(Bench::finger(400.0), &[inner])
                .contains(Reply::STOP)
        );
        bench.frames(1);
        bench.touch(Input::TouchEnd, &[inner]);
        assert!(!bench.root().is_touching());
        assert!(!bench.root().band.held);
    }

    #[test]
    fn progress_is_full_when_the_content_fits_the_viewport() {
        let bench = Bench::sized(
            Options::default(),
            Dimensions::new(800.0, 1000.0, 800.0, 600.0),
        );
        assert_eq!(bench.root().progress(), 1.0);
        assert_eq!(bench.root().limit(), 0.0);
    }
}
