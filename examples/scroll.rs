use ruanim::base::Invalid;
use ruanim::prelude::{Command, ScrollCommand, World};
use ruanim::scroll::{Dimensions, Options, Request, Scope, Target};

struct SmoothScroll {
    world: World,
    time: f64,
}

impl SmoothScroll {
    const FRAME_MS: f64 = 1000.0 / 60.0;

    fn new() -> Result<Self, Invalid> {
        let page = Dimensions::new(800.0, 600.0, 800.0, 3000.0);
        Ok(Self {
            world: World::new(Options::default(), page, 0.0)?,
            time: 0.0,
        })
    }

    fn run(&mut self) {
        let goal = Target::Value(1000.0);
        self.world.dispatch(ScrollCommand::ScrollTo(
            Scope::Root,
            goal,
            Request::default(),
        ));
        let mut frame = 0;
        while self.world.needs_frame() {
            self.world.dispatch(Command::Frame(self.time));
            if frame % 6 == 0 {
                println!(
                    "{:>6.0} ms  scroll {:>7.2} px",
                    self.time,
                    self.world.root().scroll()
                );
            }
            self.time += Self::FRAME_MS;
            frame += 1;
        }
        println!(
            "{:>6.0} ms  scroll {:>7.2} px  at rest",
            self.time,
            self.world.root().scroll()
        );
    }
}

fn main() -> Result<(), Invalid> {
    SmoothScroll::new()?.run();
    Ok(())
}
