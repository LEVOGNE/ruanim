use ruanim::base::{Invalid, Kind};
use ruanim::prelude::{ClipCommand, Command, Easing, Handle, LaneCommand, World};
use ruanim::scroll::{Dimensions, Options};
use ruanim::tween::{ClipSpec, Key, Playback, Stagger, TrackSpec};

struct StaggeredRow {
    world: World,
    lanes: Vec<Handle>,
}

impl StaggeredRow {
    const COUNT: u32 = 5;
    const FRAME_MS: f64 = 1000.0 / 60.0;

    fn new() -> Result<Self, Invalid> {
        let mut world = World::new(Options::default(), Dimensions::default(), 0.0)?;
        let lanes = (0..Self::COUNT)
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
        Ok(Self { world, lanes })
    }

    fn run(&mut self) {
        let keys = [Key::to(100.0)];
        let tracks = [TrackSpec::new(&self.lanes, &keys)
            .lasting(600.0)
            .after(Stagger::step(100.0))
            .eased(Easing::named("outQuad").unwrap_or(Easing::Linear))];
        self.world.dispatch(ClipCommand::Create(&ClipSpec {
            tracks: &tracks,
            playback: Playback::default(),
        }));
        let mut time = 0.0;
        let mut frame = 0;
        while self.world.needs_frame() {
            self.world.dispatch(Command::Frame(time));
            if frame % 6 == 0 {
                self.print(time);
            }
            time += Self::FRAME_MS;
            frame += 1;
        }
        self.print(time);
    }

    fn print(&self, time: f64) {
        let row: Vec<String> = self
            .lanes
            .iter()
            .filter_map(|lane| self.world.lanes().value(*lane))
            .map(|value| format!("{:>6.1}", value[0]))
            .collect();
        println!("{time:>6.0} ms {}", row.join(" "));
    }
}

fn main() -> Result<(), Invalid> {
    StaggeredRow::new()?.run();
    Ok(())
}
