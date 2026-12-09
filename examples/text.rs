use ruanim::base::Invalid;
use ruanim::prelude::{Remote, World};
use ruanim::scroll::{Dimensions, Options};

struct TextSession {
    world: World,
}

impl TextSession {
    const LINES: [&'static str; 4] = [
        r#"{"command":"lane.add","start":0}"#,
        r#"{"command":"clip.create","tracks":[{"lanes":["4294967296"],"to":100,"duration":300,"easing":"outQuad"}]}"#,
        r#"{"command":"drag.add","axis":"horizontal"}"#,
        r#"{"command":"world.frame"}"#,
    ];

    fn new() -> Result<Self, Invalid> {
        let page = Dimensions::new(800.0, 600.0, 800.0, 3000.0);
        Ok(Self {
            world: World::new(Options::default(), page, 0.0)?,
        })
    }

    fn run(&mut self) {
        for line in Self::LINES {
            println!("> {line}\n< {}", Remote::run(&mut self.world, line));
        }
        let mut time = 0.0;
        for _ in 0..20 {
            let frame = format!(r#"{{"command":"world.frame","time":{time}}}"#);
            Remote::run(&mut self.world, &frame);
            time += 1000.0 / 60.0;
        }
        println!("state {}", Remote::read(&mut self.world));
    }
}

fn main() -> Result<(), Invalid> {
    TextSession::new()?.run();
    Ok(())
}
