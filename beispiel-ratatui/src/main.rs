use std::io;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ruanim::base::{Invalid, Kind};
use ruanim::prelude::{ClipCommand, Command, Easing, Handle, LaneCommand, ScrollCommand, World};
use ruanim::scroll::{Dimensions, Options, Request, Scope, Target};
use ruanim::tween::{ClipSpec, Key, Playback, Stagger, TrackSpec};

struct Demo {
    world: World,
    lanes: Vec<Handle>,
    goal: f64,
    size: (u16, u16),
}

impl Demo {
    const ROWS: u32 = 200;
    const BARS: u32 = 5;
    const BAR_CELLS: usize = 20;
    const PANEL_WIDTH: u16 = 36;
    const STAGGER_MS: f64 = 150.0;
    const BAR_MS: f64 = 900.0;
    const PAGE_ROWS: f64 = 10.0;
    const STEP_ROWS: f64 = 3.0;

    fn new(width: u16, height: u16) -> Result<Self, Invalid> {
        let page = Self::page(width, height);
        let mut world = World::new(Options::default(), page, 0.0)?;
        let lanes: Vec<Handle> = (0..Self::BARS)
            .filter_map(|target| {
                world
                    .dispatch(LaneCommand::Add {
                        target,
                        property: 0,
                        kind: Kind::Scalar,
                        start: [0.0; 4],
                    })
                    .id()
                    .map(Handle::from_raw)
            })
            .collect();
        let keys = [Key::to(100.0)];
        let tracks = [TrackSpec::new(&lanes, &keys)
            .lasting(Self::BAR_MS)
            .after(Stagger::step(Self::STAGGER_MS))
            .eased(Easing::named("outQuad").unwrap_or(Easing::Linear))];
        world.dispatch(ClipCommand::Create(&ClipSpec {
            tracks: &tracks,
            playback: Playback::default(),
        }));
        Ok(Self {
            world,
            lanes,
            goal: 0.0,
            size: (width, height),
        })
    }

    fn page(width: u16, height: u16) -> Dimensions {
        let view = f64::from(Self::list_rows(height));
        Dimensions::new(
            f64::from(width),
            view,
            f64::from(width),
            f64::from(Self::ROWS),
        )
    }

    fn list_rows(height: u16) -> u16 {
        height.saturating_sub(2).max(1)
    }

    fn fit(&mut self, width: u16, height: u16) {
        if self.size == (width, height) {
            return;
        }
        self.size = (width, height);
        self.world.dispatch(ScrollCommand::Resize(
            Scope::Root,
            Self::page(width, height),
        ));
        self.go(0.0);
    }

    fn go(&mut self, rows: f64) {
        let limit = self.world.root().limit();
        self.goal = (self.goal + rows).clamp(0.0, limit);
        self.world.dispatch(ScrollCommand::ScrollTo(
            Scope::Root,
            Target::Value(self.goal),
            Request::default(),
        ));
    }

    fn goto(&mut self, goal: f64) {
        self.goal = 0.0;
        self.go(goal);
    }

    fn frame(&mut self, time: f64) {
        self.world.dispatch(Command::Frame(time));
    }

    fn animating(&self) -> bool {
        self.world.needs_frame()
    }

    fn top_row(&self) -> u32 {
        self.world.root().scroll().round().max(0.0) as u32
    }

    fn bar_cells(&self, lane: Handle) -> usize {
        let value = self.world.lanes().value(lane).map_or(0.0, |value| value[0]);
        let share = (value / 100.0).clamp(0.0, 1.0);
        (share * Self::BAR_CELLS as f64).round() as usize
    }

    fn percent(&self, lane: Handle) -> u32 {
        let value = self.world.lanes().value(lane).map_or(0.0, |value| value[0]);
        value.clamp(0.0, 100.0).round() as u32
    }

    fn list_lines(&self, rows: u16) -> Vec<Line<'static>> {
        let top = self.top_row();
        (top..Self::ROWS.min(top.saturating_add(u32::from(rows))))
            .map(|row| Line::from(format!("Row {row:03}  smooth scrolled by RuAnim")))
            .collect()
    }

    fn bar_lines(&self) -> Vec<Line<'static>> {
        self.lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let filled = self.bar_cells(*lane);
                Line::from(vec![
                    Span::raw(format!("Bar {} ", index + 1)),
                    Span::styled("█".repeat(filled), Style::new().fg(Color::Cyan)),
                    Span::raw("·".repeat(Self::BAR_CELLS - filled)),
                    Span::raw(format!(" {:>3}%", self.percent(*lane))),
                ])
            })
            .collect()
    }

    fn render(&self, frame: &mut Frame) {
        let [list, panel] = Layout::horizontal([
            Constraint::Min(Self::PANEL_WIDTH),
            Constraint::Length(Self::PANEL_WIDTH),
        ])
        .areas(frame.area());
        self.render_list(frame, list);
        self.render_panel(frame, panel);
    }

    fn render_list(&self, frame: &mut Frame, area: Rect) {
        let title = format!(
            " List  {:.1} / {:.0} ",
            self.world.root().scroll(),
            self.world.root().limit()
        );
        let block = Block::bordered().title(title);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(self.list_lines(inner.height)), inner);
    }

    fn render_panel(&self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered().title(" Stagger clip ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(self.bar_lines()), inner);
    }
}

struct Runner {
    demo: Demo,
    started: Instant,
}

impl Runner {
    const TICK: Duration = Duration::from_millis(16);

    fn new(width: u16, height: u16) -> Result<Self, Invalid> {
        Ok(Self {
            demo: Demo::new(width, height)?,
            started: Instant::now(),
        })
    }

    fn key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return false,
            KeyCode::Down | KeyCode::Char('j') => self.demo.go(Demo::STEP_ROWS),
            KeyCode::Up | KeyCode::Char('k') => self.demo.go(-Demo::STEP_ROWS),
            KeyCode::PageDown => self.demo.go(Demo::PAGE_ROWS),
            KeyCode::PageUp => self.demo.go(-Demo::PAGE_ROWS),
            KeyCode::Home => self.demo.goto(0.0),
            KeyCode::End => self.demo.goto(f64::from(Demo::ROWS)),
            _ => {}
        }
        true
    }

    fn run(&mut self) -> io::Result<()> {
        let mut terminal = ratatui::init();
        let result = self.event_loop(&mut terminal);
        ratatui::restore();
        result
    }

    fn event_loop(&mut self, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
        let mut dirty = true;
        loop {
            let size = terminal.size()?;
            self.demo.fit(size.width, size.height);
            if self.demo.animating() {
                self.demo
                    .frame(self.started.elapsed().as_secs_f64() * 1000.0);
                dirty = true;
            }
            if dirty {
                terminal.draw(|frame| self.demo.render(frame))?;
                dirty = false;
            }
            if event::poll(Self::TICK)? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => {
                        if !self.key(key.code) {
                            return Ok(());
                        }
                        dirty = true;
                    }
                    Event::Resize(..) => dirty = true,
                    _ => {}
                }
            }
        }
    }
}

fn main() -> ExitCode {
    let result = ratatui::crossterm::terminal::size()
        .map_err(|error| error.to_string())
        .and_then(|(width, height)| {
            Runner::new(width, height).map_err(|invalid| format!("{invalid:?}"))
        })
        .and_then(|mut runner| runner.run().map_err(|error| error.to_string()));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("beispiel-ratatui: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    const WIDTH: u16 = 80;
    const HEIGHT: u16 = 12;
    const TICK_MS: f64 = 1000.0 / 60.0;

    struct Screen {
        terminal: Terminal<TestBackend>,
        demo: Demo,
        time: f64,
    }

    impl Screen {
        fn new() -> Self {
            Self {
                terminal: Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal"),
                demo: Demo::new(WIDTH, HEIGHT).expect("demo"),
                time: 0.0,
            }
        }

        fn tick(&mut self) {
            self.demo.frame(self.time);
            self.time += TICK_MS;
            self.terminal
                .draw(|frame| self.demo.render(frame))
                .expect("draw");
        }

        fn ticks(&mut self, count: u32) {
            for _ in 0..count {
                self.tick();
            }
        }

        fn rows(&self) -> Vec<String> {
            let buffer = self.terminal.backend().buffer();
            (0..HEIGHT)
                .map(|y| {
                    (0..WIDTH)
                        .map(|x| buffer[(x, y)].symbol().to_string())
                        .collect()
                })
                .collect()
        }

        fn list_row(&self, line: u16) -> String {
            self.rows()[usize::from(line) + 1]
                .chars()
                .skip(1)
                .take(8)
                .collect()
        }

        fn bar_row(&self, bar: usize) -> String {
            self.rows()[bar + 1]
                .chars()
                .skip(usize::from(WIDTH - Demo::PANEL_WIDTH))
                .collect()
        }

        fn filled(&self, bar: usize) -> usize {
            self.bar_row(bar).matches('█').count()
        }

        fn percent_text(&self, bar: usize) -> String {
            format!("{:>3}%", self.demo.percent(self.demo.lanes[bar]))
        }
    }

    #[test]
    fn list_starts_at_the_first_row() {
        let mut screen = Screen::new();
        screen.tick();
        assert_eq!(screen.list_row(0), "Row 000 ");
        assert_eq!(screen.list_row(1), "Row 001 ");
        assert!(screen.rows()[0].contains("0.0 / 190"));
    }

    #[test]
    fn list_follows_the_core_scroll_over_several_ticks() {
        let mut screen = Screen::new();
        screen.tick();
        screen.demo.go(60.0);
        let mut seen = Vec::new();
        while screen.demo.animating() && seen.len() < 600 {
            screen.tick();
            seen.push(screen.demo.top_row());
            assert_eq!(
                screen.list_row(0),
                format!("Row {:03} ", screen.demo.top_row())
            );
        }
        assert_eq!(screen.demo.top_row(), 60);
        assert_eq!(screen.list_row(0), "Row 060 ");
        assert!(seen.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(seen.iter().any(|row| *row > 0 && *row < 60));
        assert!(seen.len() > 10);
    }

    #[test]
    fn title_shows_the_core_scroll_position() {
        let mut screen = Screen::new();
        screen.tick();
        screen.demo.go(30.0);
        screen.ticks(20);
        let scroll = screen.demo.world.root().scroll();
        assert!(scroll > 0.0 && scroll < 30.0);
        assert!(screen.rows()[0].contains(&format!("{scroll:.1} / 190")));
    }

    #[test]
    fn scroll_stops_at_the_end_of_the_list() {
        let mut screen = Screen::new();
        screen.tick();
        screen.demo.goto(1.0e6);
        screen.ticks(600);
        assert!(!screen.demo.animating());
        assert_eq!(screen.demo.top_row(), 190);
        assert_eq!(screen.list_row(9), "Row 199 ");
    }

    #[test]
    fn bars_grow_one_after_another() {
        let mut screen = Screen::new();
        screen.tick();
        assert!((0..5).all(|bar| screen.filled(bar) == 0));
        screen.ticks(15);
        assert!(screen.filled(0) > 0);
        assert_eq!(screen.filled(4), 0);
        screen.ticks(200);
        assert!((0..5).all(|bar| screen.filled(bar) == Demo::BAR_CELLS));
        assert!(screen.bar_row(4).contains("100%"));
    }

    #[test]
    fn bars_match_the_core_lanes_on_every_tick() {
        let mut screen = Screen::new();
        let mut previous = [0usize; 5];
        let mut moved = false;
        for _ in 0..120 {
            screen.tick();
            for bar in 0..5 {
                let lane = screen.demo.lanes[bar];
                assert_eq!(screen.filled(bar), screen.demo.bar_cells(lane));
                assert!(screen.bar_row(bar).contains(&screen.percent_text(bar)));
                assert!(screen.filled(bar) >= previous[bar]);
                moved |= screen.filled(bar) > previous[bar];
                previous[bar] = screen.filled(bar);
            }
        }
        assert!(moved);
    }

    #[test]
    fn stagger_orders_the_bars_while_running() {
        let mut screen = Screen::new();
        screen.ticks(30);
        let fills: Vec<usize> = (0..5).map(|bar| screen.filled(bar)).collect();
        assert!(fills.windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(fills[0] > fills[4]);
    }

    #[test]
    fn resize_keeps_the_list_inside_its_limits() {
        let mut screen = Screen::new();
        screen.tick();
        screen.demo.goto(1.0e6);
        screen.ticks(600);
        screen.demo.fit(WIDTH, HEIGHT + 8);
        screen.ticks(600);
        assert_eq!(screen.demo.top_row(), 200 - u32::from(HEIGHT + 8 - 2));
    }

    #[test]
    fn keys_move_the_list_and_quit() {
        let mut runner = Runner::new(WIDTH, HEIGHT).expect("runner");
        assert!(runner.key(KeyCode::Down));
        assert!(runner.key(KeyCode::PageDown));
        assert_eq!(runner.demo.goal, 13.0);
        assert!(runner.key(KeyCode::Home));
        assert_eq!(runner.demo.goal, 0.0);
        assert!(runner.key(KeyCode::End));
        assert_eq!(runner.demo.goal, 190.0);
        assert!(!runner.key(KeyCode::Char('q')));
    }
}
