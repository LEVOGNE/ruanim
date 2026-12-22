#![forbid(unsafe_code)]

use ruanim::base::{Gap, Invalid, Json};
use ruanim::prelude::{Command, Handle, Remote, World};
use ruanim::scroll::{Dimensions, Options};
use ruanim::tween::{Export, ExportFormat};
use std::io::{self, BufRead, Read, Write};
use std::process::ExitCode;

#[derive(Debug, PartialEq)]
enum Line {
    Text(String),
    Broken,
    End,
}

struct Stage {
    name: String,
    world: World,
    now: f64,
}

struct Server {
    stages: Vec<Stage>,
}

impl Server {
    const VERSIONS: [&'static str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
    const PARSE_ERROR: f64 = -32700.0;
    const INVALID_REQUEST: f64 = -32600.0;
    const METHOD_NOT_FOUND: f64 = -32601.0;
    const INVALID_PARAMS: f64 = -32602.0;
    const INTERNAL_ERROR: f64 = -32603.0;
    const MAIN: &'static str = "main";
    const WORLDS_MOST: usize = 16;
    const NAME_MOST: usize = 32;
    const BAD_WORLD: &'static str =
        "world must be a name of 1 to 32 letters, digits, '-', '_' or '.'";
    const NO_WORLD: &'static str = "no world with this name, create it with the reset tool";
    const FULL: &'static str = "at most 16 worlds, reset an existing one instead";
    const WORLD_FIELD: &'static str = "The world to work on, a name of 1 to 32 letters, digits, '-', '_' or '.', default main. Create it first with the reset tool.";
    const FRAMES_MOST: f64 = 36_000.0;
    const SIMULATE_MS: f64 = 10_000.0;
    const SAMPLES_MOST: usize = 1_000;
    const EXPORT_SAMPLES: u64 = 20;
    const PAGE: Dimensions = Dimensions::new(1280.0, 800.0, 1280.0, 10_000.0);

    fn new() -> Result<Server, Invalid> {
        Ok(Server {
            stages: vec![Self::fresh(Self::MAIN)?],
        })
    }

    fn fresh(name: &str) -> Result<Stage, Invalid> {
        Ok(Stage {
            name: name.to_owned(),
            world: World::new(Options::default(), Self::PAGE, 0.0)?,
            now: 0.0,
        })
    }

    fn world_name(arguments: &Json) -> Result<&str, (f64, &'static str)> {
        let name = match arguments.get("world") {
            None | Some(Json::Null) => return Ok(Self::MAIN),
            Some(value) => value
                .text()
                .ok_or((Self::INVALID_PARAMS, Self::BAD_WORLD))?,
        };
        let fits = (1..=Self::NAME_MOST).contains(&name.len())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
        fits.then_some(name)
            .ok_or((Self::INVALID_PARAMS, Self::BAD_WORLD))
    }

    fn stage(&mut self, name: &str) -> Result<&mut Stage, (f64, &'static str)> {
        self.stages
            .iter_mut()
            .find(|stage| stage.name == name)
            .ok_or((Self::INVALID_PARAMS, Self::NO_WORLD))
    }

    fn reset(&mut self, name: &str) -> Result<(String, bool), (f64, &'static str)> {
        let fresh = Self::fresh(name).map_err(|_| (Self::INTERNAL_ERROR, "internal error"))?;
        match self.stages.iter().position(|stage| stage.name == name) {
            Some(at) => self.stages[at] = fresh,
            None if self.stages.len() < Self::WORLDS_MOST => self.stages.push(fresh),
            None => return Err((Self::INVALID_PARAMS, Self::FULL)),
        }
        let report = Self::value(vec![
            ("ok", Json::Bool(true)),
            ("world", Json::Text(name.into())),
            (
                "worlds",
                Json::List(
                    self.stages
                        .iter()
                        .map(|stage| Json::Text(stage.name.clone()))
                        .collect(),
                ),
            ),
        ]);
        Ok((report.written(), false))
    }

    fn handle(&mut self, line: &str) -> Option<String> {
        let Ok(message) = Json::parse(line) else {
            return Some(Self::error(Json::Null, Self::PARSE_ERROR, "parse error"));
        };
        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Json::text);
        let versioned = message.get("jsonrpc").and_then(Json::text) == Some("2.0");
        match (id, method) {
            (None, Some(_)) if versioned => None,
            (Some(id @ (Json::Number(_) | Json::Text(_))), Some(method)) if versioned => {
                Some(match self.answer(method, message.get("params")) {
                    Ok(result) => Self::object(vec![
                        ("jsonrpc", Json::Text("2.0".into())),
                        ("id", id),
                        ("result", result),
                    ]),
                    Err((code, text)) => Self::error(id, code, text),
                })
            }
            _ => Some(Self::error(
                Json::Null,
                Self::INVALID_REQUEST,
                "invalid request",
            )),
        }
    }

    fn broken() -> String {
        Self::error(Json::Null, Self::PARSE_ERROR, "parse error")
    }

    fn answer(&mut self, method: &str, params: Option<&Json>) -> Result<Json, (f64, &'static str)> {
        let empty = Json::Object(Vec::new());
        let params = params.unwrap_or(&empty);
        match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Json::text);
                let version = Self::VERSIONS
                    .into_iter()
                    .find(|version| Some(*version) == asked)
                    .unwrap_or(Self::VERSIONS[0]);
                Ok(Self::value(vec![
                    ("protocolVersion", Json::Text(version.into())),
                    (
                        "capabilities",
                        Self::value(vec![("tools", Json::Object(Vec::new()))]),
                    ),
                    (
                        "serverInfo",
                        Self::value(vec![
                            ("name", Json::Text("ruanim-mcp".into())),
                            ("version", Json::Text(env!("CARGO_PKG_VERSION").into())),
                        ]),
                    ),
                    (
                        "instructions",
                        Json::Text(
                            "Drive RuAnim worlds: send commands, advance frames, read numbers and events, simulate until rest, export clips. Every tool works on the world named by its optional world field (default main); reset creates or replaces a world, at most 16."
                                .into(),
                        ),
                    ),
                ]))
            }
            "ping" => Ok(empty),
            "tools/list" => Ok(Self::value(vec![("tools", Self::tools())])),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Json::text)
                    .ok_or((Self::INVALID_PARAMS, "invalid params"))?;
                let arguments = params.get("arguments").unwrap_or(&empty);
                if !matches!(arguments, Json::Object(_)) {
                    return Err((Self::INVALID_PARAMS, "invalid params"));
                }
                let (text, failed) = self.call(name, arguments)?;
                Ok(Self::value(vec![
                    (
                        "content",
                        Json::List(vec![Self::value(vec![
                            ("type", Json::Text("text".into())),
                            ("text", Json::Text(text)),
                        ])]),
                    ),
                    ("isError", Json::Bool(failed)),
                ]))
            }
            _ => Err((Self::METHOD_NOT_FOUND, "method not found")),
        }
    }

    fn call(
        &mut self,
        name: &str,
        arguments: &Json,
    ) -> Result<(String, bool), (f64, &'static str)> {
        let world = Self::world_name(arguments)?;
        if name == "reset" {
            return self.reset(world);
        }
        let stage = self.stage(world)?;
        Ok(match name {
            "send" => Self::send(stage, arguments),
            "describe" => match match arguments.get("command") {
                None | Some(Json::Null) => Some(None),
                Some(command) => command.text().map(Some),
            } {
                Some(command) => {
                    let answer = Remote::describe(command);
                    let ok = Self::succeeded(&answer);
                    (answer, !ok)
                }
                None => ("command must be a text".into(), true),
            },
            "frame" => match Self::count(arguments.get("count"), 1.0, Self::FRAMES_MOST) {
                Some(count) => {
                    for _ in 0..count {
                        Self::step(stage);
                    }
                    (Remote::read(&mut stage.world), false)
                }
                None => ("count must be a whole number from 1 to 36000".into(), true),
            },
            "read" => (Remote::read(&mut stage.world), false),
            "simulate" => Self::simulate(stage, arguments),
            "export" => Self::export(stage, arguments),
            _ => return Err((Self::INVALID_PARAMS, "unknown tool")),
        })
    }

    fn send(stage: &mut Stage, arguments: &Json) -> (String, bool) {
        let command = match arguments {
            Json::Object(fields) => Json::Object(
                fields
                    .iter()
                    .filter(|(key, _)| key != "world")
                    .cloned()
                    .collect(),
            ),
            other => other.clone(),
        };
        let answer = Remote::run(&mut stage.world, &command.written());
        let ok = Self::succeeded(&answer);
        if ok
            && arguments.get("command").and_then(Json::text) == Some("world.frame")
            && let Some(time) = arguments.get("time").and_then(Json::number)
        {
            stage.now = time;
        }
        (answer, !ok)
    }

    fn succeeded(answer: &str) -> bool {
        Json::parse(answer)
            .ok()
            .and_then(|reply| reply.get("ok").and_then(Json::boolean))
            == Some(true)
    }

    fn step(stage: &mut Stage) {
        stage.now += Gap::FRAME_MS;
        stage.world.dispatch(Command::Frame(stage.now));
    }

    fn simulate(stage: &mut Stage, arguments: &Json) -> (String, bool) {
        let span = match arguments.get("ms") {
            None | Some(Json::Null) => Some(Self::SIMULATE_MS),
            Some(value) => value
                .number()
                .filter(|ms| *ms > 0.0 && *ms <= Self::FRAMES_MOST * Gap::FRAME_MS),
        };
        let every = Self::count(arguments.get("every"), 1.0, Self::FRAMES_MOST);
        let (Some(span), Some(every)) = (span, every) else {
            return (
                "ms must be above 0 and at most 600000, every a whole number from 1 to 36000"
                    .into(),
                true,
            );
        };
        let start = stage.now;
        let mut frames = 0;
        let mut samples = Vec::new();
        while stage.world.needs_frame() && stage.now - start < span {
            Self::step(stage);
            frames += 1;
            if frames % every == 0 && samples.len() < Self::SAMPLES_MOST {
                samples.push(Self::value(vec![
                    ("time", Json::Number(stage.now)),
                    ("scroll", Json::Number(stage.world.root().scroll())),
                    (
                        "values",
                        Json::List(
                            stage
                                .world
                                .values()
                                .iter()
                                .copied()
                                .map(Json::Number)
                                .collect(),
                        ),
                    ),
                ]));
            }
        }
        let state = Json::parse(&Remote::read(&mut stage.world)).unwrap_or(Json::Null);
        let report = Self::value(vec![
            ("frames", Json::Number(frames as f64)),
            ("rested", Json::Bool(!stage.world.needs_frame())),
            ("samples", Json::List(samples)),
            ("state", state),
        ]);
        (report.written(), false)
    }

    fn clip_handle(value: Option<&Json>) -> Option<Handle> {
        match value? {
            Json::Text(text) => text.parse::<u64>().ok().map(Handle::from_raw),
            Json::Number(number)
                if number.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(number) =>
            {
                Some(Handle::from_raw(*number as u64))
            }
            _ => None,
        }
    }

    fn export(stage: &Stage, arguments: &Json) -> (String, bool) {
        let Some(handle) = Self::clip_handle(arguments.get("clip")) else {
            return ("clip must be a handle, a decimal string".into(), true);
        };
        let format = match arguments.get("format") {
            None | Some(Json::Null) => Some(ExportFormat::Css),
            Some(value) => value.text().and_then(|text| ExportFormat::parse(text).ok()),
        };
        let intervals = Self::count(
            arguments.get("samples"),
            Self::EXPORT_SAMPLES as f64,
            Export::LIMIT as f64,
        );
        let (Some(format), Some(intervals)) = (format, intervals) else {
            return (
                "format must be css, waapi or table, samples a whole number from 1 to 4096".into(),
                true,
            );
        };
        let Some(clip) = stage.world.clip(handle) else {
            return ("no clip with this handle".into(), true);
        };
        match Export::of(clip, intervals as usize).and_then(|export| export.write(format)) {
            Ok(text) => (text, false),
            Err(error) => (error.to_string(), true),
        }
    }

    fn count(value: Option<&Json>, default: f64, most: f64) -> Option<u64> {
        let count = match value {
            None | Some(Json::Null) => default,
            Some(value) => value.number()?,
        };
        (count.fract() == 0.0 && (1.0..=most).contains(&count)).then_some(count as u64)
    }

    fn tools() -> Json {
        let names = Remote::NAMES.join(", ");
        Json::List(vec![
            Self::tool(
                "send",
                &format!(
                    "Send one RuAnim command. The arguments are the command object itself: \"command\" names it as area.verb, the other fields are its values, for example {{\"command\":\"scroll.to\",\"value\":1000}} or {{\"command\":\"lane.add\",\"start\":0}}. Handles are decimal strings. The optional world field picks the world and is not passed on. Advance time with the frame or simulate tool. The describe tool lists the fields, types and defaults of a command. Commands: {names}."
                ),
                vec![("command", "string", "The command name, area.verb.")],
                true,
            ),
            Self::tool(
                "describe",
                "Describe the fields of one send command or of all: for each command its fields with name, type (number, integer, flag, text, handle, list, object, any), whether it is required, its default and an example value. Handles are decimal strings.",
                vec![(
                    "command",
                    "string",
                    "The command name, area.verb. Leave it out to describe all commands.",
                )],
                false,
            ),
            Self::tool(
                "frame",
                "Advance the world by count frames of 1000/60 ms and return the state.",
                vec![(
                    "count",
                    "integer",
                    "Frames to advance, 1 to 36000, default 1.",
                )],
                false,
            ),
            Self::tool(
                "read",
                "Return clock, whether frames are still needed, root scroll, lane values, changed lanes and the events since the last read.",
                Vec::new(),
                false,
            ),
            Self::tool(
                "simulate",
                "Run frames until everything rests or ms of host time pass, sampling time, root scroll and lane values every n frames (at most 1000 samples), then return the samples and the state.",
                vec![
                    (
                        "ms",
                        "number",
                        "Longest host time to run, default 10000, at most 600000.",
                    ),
                    ("every", "integer", "Sample every n frames, default 1."),
                ],
                false,
            ),
            Self::tool(
                "export",
                "Export a sealed clip by sampling one iteration through the same path playback uses. format css: @property and @keyframes rules with the easing as linear(), plus a rule with the animation timing; waapi: JSON with keyframes and options per strand for Element.animate (iterations \"Infinity\" means endless); table: tab separated offset and value columns, one per lane channel. Each lane channel is the custom property --ruanim-<lane>-<channel>. Clips with a gap between repeats cannot be exported.",
                vec![
                    ("clip", "string", "The clip handle, a decimal string."),
                    ("format", "string", "css (default), waapi or table."),
                    (
                        "samples",
                        "integer",
                        "Equal steps of one iteration, 1 to 4096, default 20; the output has one point more.",
                    ),
                ],
                false,
            ),
            Self::tool(
                "reset",
                "Replace the world named by world (default main) with a fresh one: page 1280 by 800, scroll height 10000, clock at 0, no lanes, clips or events. A new name creates a world; at most 16 worlds exist at once. Answers the world and the names of all worlds.",
                Vec::new(),
                false,
            ),
        ])
    }

    fn tool(
        name: &str,
        description: &str,
        properties: Vec<(&str, &str, &str)>,
        command: bool,
    ) -> Json {
        let mut schema = vec![
            ("type", Json::Text("object".into())),
            (
                "properties",
                Json::Object(
                    properties
                        .into_iter()
                        .chain([("world", "string", Self::WORLD_FIELD)])
                        .map(|(key, kind, text)| {
                            (
                                key.to_owned(),
                                Self::value(vec![
                                    ("type", Json::Text(kind.into())),
                                    ("description", Json::Text(text.into())),
                                ]),
                            )
                        })
                        .collect(),
                ),
            ),
        ];
        if command {
            schema.push(("required", Json::List(vec![Json::Text("command".into())])));
            schema.push(("additionalProperties", Json::Bool(true)));
        }
        Self::value(vec![
            ("name", Json::Text(name.into())),
            ("description", Json::Text(description.into())),
            ("inputSchema", Self::value(schema)),
        ])
    }

    fn value(fields: Vec<(&str, Json)>) -> Json {
        Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        )
    }

    fn object(fields: Vec<(&str, Json)>) -> String {
        Self::value(fields).written()
    }

    fn error(id: Json, code: f64, text: &str) -> String {
        Self::object(vec![
            ("jsonrpc", Json::Text("2.0".into())),
            ("id", id),
            (
                "error",
                Self::value(vec![
                    ("code", Json::Number(code)),
                    ("message", Json::Text(text.into())),
                ]),
            ),
        ])
    }
}

struct Session;

impl Session {
    const LINE_MOST: usize = Json::LONGEST;

    fn run() -> ExitCode {
        let mut server = match Server::new() {
            Ok(server) => server,
            Err(invalid) => {
                let _ = writeln!(io::stderr(), "ruanim-mcp: {invalid}");
                return ExitCode::FAILURE;
            }
        };
        let mut input = io::stdin().lock();
        let mut output = io::stdout().lock();
        let mut buffer = Vec::new();
        loop {
            let answer = match Self::next(&mut input, &mut buffer) {
                Ok(Line::End) => return ExitCode::SUCCESS,
                Ok(Line::Text(text)) if text.trim().is_empty() => continue,
                Ok(Line::Text(text)) => server.handle(&text),
                Ok(Line::Broken) => Some(Server::broken()),
                Err(_) => return ExitCode::FAILURE,
            };
            if let Some(answer) = answer
                && writeln!(output, "{answer}")
                    .and_then(|()| output.flush())
                    .is_err()
            {
                return ExitCode::FAILURE;
            }
        }
    }

    fn next(input: &mut impl BufRead, buffer: &mut Vec<u8>) -> io::Result<Line> {
        buffer.clear();
        let read = input
            .by_ref()
            .take(Self::LINE_MOST as u64 + 1)
            .read_until(b'\n', buffer)?;
        if read == 0 {
            return Ok(Line::End);
        }
        if buffer.last() != Some(&b'\n') && buffer.len() > Self::LINE_MOST {
            loop {
                let chunk = input.fill_buf()?;
                let (done, used) = match chunk.iter().position(|&byte| byte == b'\n') {
                    Some(end) => (true, end + 1),
                    None => (chunk.is_empty(), chunk.len()),
                };
                input.consume(used);
                if done {
                    return Ok(Line::Broken);
                }
            }
        }
        Ok(std::str::from_utf8(buffer).map_or(Line::Broken, |text| Line::Text(text.to_owned())))
    }
}

fn main() -> ExitCode {
    Session::run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruanim::base::Lanes;
    use std::io::Cursor;

    struct Probe {
        server: Server,
    }

    impl Probe {
        fn new() -> Probe {
            Probe {
                server: Server::new().expect("Server"),
            }
        }

        fn main(&self) -> &Stage {
            &self.server.stages[0]
        }

        fn ask(&mut self, line: &str) -> Json {
            Json::parse(&self.server.handle(line).expect("Antwort")).expect("JSON")
        }

        fn code(&mut self, line: &str) -> Option<f64> {
            self.ask(line)
                .get("error")
                .and_then(|error| error.get("code"))
                .and_then(Json::number)
        }

        fn line(name: &str, arguments: &str) -> String {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/call\",\"params\":{{\"name\":\"{name}\",\"arguments\":{arguments}}}}}"
            )
        }

        fn call(&mut self, name: &str, arguments: &str) -> (Json, bool) {
            let answer = self.ask(&Self::line(name, arguments));
            let result = answer.get("result").expect("Ergebnis");
            let text = result
                .get("content")
                .and_then(Json::list)
                .and_then(|content| content.first())
                .and_then(|item| item.get("text"))
                .and_then(Json::text)
                .expect("Text");
            (
                Json::parse(text).unwrap_or_else(|_| Json::Text(text.into())),
                result.get("isError") == Some(&Json::Bool(true)),
            )
        }
    }

    struct Noise {
        state: u64,
    }

    impl Noise {
        fn next(&mut self) -> u64 {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            self.state
        }

        fn below(&mut self, bound: usize) -> usize {
            (self.next() % bound as u64) as usize
        }
    }

    #[test]
    fn handshake_lists_the_seven_tools() {
        let mut probe = Probe::new();
        let fresh = probe.ask("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2099-01-01\"}}");
        let result = fresh.get("result").expect("Ergebnis");
        assert_eq!(
            result.get("protocolVersion"),
            Some(&Json::Text("2025-06-18".into()))
        );
        assert!(
            result
                .get("capabilities")
                .and_then(|c| c.get("tools"))
                .is_some()
        );
        let older = probe.ask("{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}");
        assert_eq!(older.get("id"), Some(&Json::Text("a".into())));
        assert_eq!(
            older.get("result").and_then(|r| r.get("protocolVersion")),
            Some(&Json::Text("2024-11-05".into()))
        );
        assert_eq!(
            probe
                .server
                .handle("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}"),
            None
        );
        assert_eq!(
            probe
                .ask("{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}")
                .get("result"),
            Some(&Json::Object(Vec::new()))
        );
        let list = probe.ask("{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/list\"}");
        let tools = list
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(Json::list)
            .expect("Werkzeuge");
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Json::text))
            .collect();
        assert_eq!(
            names,
            [
                "send", "describe", "frame", "read", "simulate", "export", "reset"
            ]
        );
        for tool in tools {
            assert_eq!(
                tool.get("inputSchema")
                    .and_then(|s| s.get("properties"))
                    .and_then(|p| p.get("world"))
                    .and_then(|w| w.get("type")),
                Some(&Json::Text("string".into()))
            );
            assert_eq!(
                tool.get("inputSchema").and_then(|s| s.get("type")),
                Some(&Json::Text("object".into()))
            );
            assert!(
                tool.get("description")
                    .and_then(Json::text)
                    .is_some_and(|text| !text.is_empty())
            );
        }
    }

    #[test]
    fn tools_drive_the_world_to_rest() {
        let mut probe = Probe::new();
        let (reply, failed) = probe.call("send", "{\"command\":\"scroll.to\",\"value\":1000}");
        assert_eq!(
            (reply, failed),
            (Json::Object(vec![("ok".into(), Json::Bool(true))]), false)
        );
        let (report, failed) = probe.call("simulate", "{\"every\":10}");
        assert!(!failed);
        assert_eq!(report.get("rested"), Some(&Json::Bool(true)));
        assert!(
            report
                .get("samples")
                .and_then(Json::list)
                .is_some_and(|s| !s.is_empty())
        );
        assert_eq!(
            report
                .get("state")
                .and_then(|s| s.get("scroll"))
                .and_then(|s| s.get("value")),
            Some(&Json::Number(1000.0))
        );
        let (state, failed) = probe.call("frame", "{\"count\":3}");
        assert!(!failed);
        let clock = state.get("clock_ms").and_then(Json::number).expect("Uhr");
        let (_, failed) = probe.call("send", "{\"command\":\"world.frame\",\"time\":60000}");
        assert!(!failed);
        let (later, _) = probe.call("frame", "{}");
        assert!(later.get("clock_ms").and_then(Json::number).expect("Uhr") > clock);
        assert_eq!(probe.main().now, 60_000.0 + Gap::FRAME_MS);
        for (tool, arguments) in [
            ("send", "{\"command\":\"world.fly\"}"),
            ("send", "{}"),
            ("frame", "{\"count\":0}"),
            ("frame", "{\"count\":1.5}"),
            ("frame", "{\"count\":36001}"),
            ("simulate", "{\"ms\":-1}"),
            ("simulate", "{\"ms\":600001}"),
            ("simulate", "{\"every\":\"x\"}"),
        ] {
            assert!(probe.call(tool, arguments).1, "{tool} {arguments}");
        }
        let (state, failed) = probe.call("read", "{}");
        assert!(!failed);
        assert!(state.get("events").and_then(Json::list).is_some());
    }

    #[test]
    fn describe_answers_from_the_same_table_as_send() {
        let mut probe = Probe::new();
        let (all, failed) = probe.call("describe", "{}");
        assert!(!failed);
        assert_eq!(all.written(), Remote::describe(None));
        let (one, failed) = probe.call("describe", "{\"command\":\"clip.seek\"}");
        assert!(!failed);
        assert_eq!(one.written(), Remote::describe(Some("clip.seek")));
        let fields = one
            .get("commands")
            .and_then(Json::list)
            .and_then(|commands| commands.first())
            .and_then(|command| command.get("fields"))
            .and_then(Json::list)
            .expect("Felder");
        assert_eq!(fields.len(), 2);
        let (null, failed) = probe.call("describe", "{\"command\":null}");
        assert!(!failed);
        assert_eq!(null.written(), Remote::describe(None));
        for arguments in ["{\"command\":\"world.fly\"}", "{\"command\":5}"] {
            assert!(probe.call("describe", arguments).1, "{arguments}");
        }
    }

    #[test]
    fn export_matches_a_played_clip_in_every_format() {
        let mut probe = Probe::new();
        let (lane, _) = probe.call("send", "{\"command\":\"lane.add\",\"start\":5}");
        let lane = lane
            .get("handle")
            .and_then(Json::text)
            .expect("Spur")
            .to_owned();
        let line = format!(
            "{{\"command\":\"clip.create\",\"autoplay\":false,\"tracks\":[{{\"lanes\":[\"{lane}\"],\"to\":100,\"duration\":500,\"easing\":\"outQuad\"}}]}}"
        );
        let (clip, failed) = probe.call("send", &line);
        assert!(!failed, "{clip:?}");
        let clip = clip
            .get("handle")
            .and_then(Json::text)
            .expect("Clip")
            .to_owned();
        let (table, failed) = probe.call(
            "export",
            &format!("{{\"clip\":\"{clip}\",\"format\":\"table\",\"samples\":10}}"),
        );
        assert!(!failed);
        let table = table.text().expect("Tabelle").to_owned();
        let rows: Vec<&str> = table.lines().collect();
        assert_eq!(rows.len(), 12);
        for (at, row) in rows[1..].iter().enumerate() {
            let value: f64 = row
                .split('\t')
                .nth(1)
                .expect("Zelle")
                .parse()
                .expect("Zahl");
            let seek = format!(
                "{{\"command\":\"clip.seek\",\"clip\":\"{clip}\",\"time\":{}}}",
                50 * at
            );
            assert!(!probe.call("send", &seek).1);
            let lane = Handle::from_raw(lane.parse().expect("Griff"));
            let played = probe.main().world.values()[lane.index() as usize * Lanes::WIDTH];
            assert_eq!(played.to_bits(), value.to_bits(), "{at}");
        }
        let (json, failed) = probe.call(
            "export",
            &format!("{{\"clip\":\"{clip}\",\"format\":\"waapi\"}}"),
        );
        assert!(!failed);
        assert_eq!(
            json.get("tracks").and_then(Json::list).map(<[Json]>::len),
            Some(1)
        );
        let (css, failed) = probe.call("export", &format!("{{\"clip\":\"{clip}\"}}"));
        assert!(!failed);
        assert!(css.text().is_some_and(|text| text.contains("linear(")));
        let bad = [
            "{}".to_owned(),
            "{\"clip\":\"x\"}".to_owned(),
            "{\"clip\":\"1\"}".to_owned(),
            format!("{{\"clip\":\"{clip}\",\"format\":\"gif\"}}"),
            format!("{{\"clip\":\"{clip}\",\"format\":5}}"),
            format!("{{\"clip\":\"{clip}\",\"samples\":0}}"),
            format!("{{\"clip\":\"{clip}\",\"samples\":4097}}"),
            format!("{{\"clip\":\"{clip}\",\"samples\":1.5}}"),
        ];
        for arguments in bad {
            assert!(probe.call("export", &arguments).1, "{arguments}");
        }
    }

    #[test]
    fn protocol_errors_carry_their_codes() {
        let mut probe = Probe::new();
        for (line, code) in [
            ("kaputt", Server::PARSE_ERROR),
            ("{\"id\":1,\"method\":\"ping\"}", Server::INVALID_REQUEST),
            (
                "{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}",
                Server::INVALID_REQUEST,
            ),
            (
                "{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"ping\"}",
                Server::INVALID_REQUEST,
            ),
            ("{\"jsonrpc\":\"2.0\",\"id\":1}", Server::INVALID_REQUEST),
            (
                "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]",
                Server::INVALID_REQUEST,
            ),
            (
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"nope\"}",
                Server::METHOD_NOT_FOUND,
            ),
            (
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{}}",
                Server::INVALID_PARAMS,
            ),
            (
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"fly\"}}",
                Server::INVALID_PARAMS,
            ),
            (
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"read\",\"arguments\":[]}}",
                Server::INVALID_PARAMS,
            ),
        ] {
            assert_eq!(probe.code(line), Some(code), "{line}");
        }
        assert_eq!(
            Json::parse(&Server::broken()).ok().and_then(|answer| answer
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(Json::number)),
            Some(Server::PARSE_ERROR)
        );
    }

    #[test]
    fn lines_stay_bounded_and_valid() {
        let mut bytes = b"a\n".to_vec();
        bytes.extend(std::iter::repeat_n(b'x', Session::LINE_MOST + 10));
        bytes.extend(b"\n\xff\nb");
        let mut input = Cursor::new(bytes);
        let mut buffer = Vec::new();
        let mut lines = Vec::new();
        loop {
            let line = Session::next(&mut input, &mut buffer).expect("lesbar");
            let end = line == Line::End;
            lines.push(line);
            if end {
                break;
            }
        }
        assert_eq!(
            lines,
            [
                Line::Text("a\n".into()),
                Line::Broken,
                Line::Broken,
                Line::Text("b".into()),
                Line::End
            ]
        );
    }

    #[test]
    fn fuzz_every_line_gets_a_json_rpc_answer() {
        const LINES: [&str; 10] = [
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"send\",\"arguments\":{\"command\":\"scroll.to\",\"value\":500}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"frame\",\"arguments\":{\"count\":2}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"simulate\",\"arguments\":{\"ms\":200}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"send\",\"arguments\":{\"command\":\"lane.add\",\"start\":[1,2]}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"initialize\",\"params\":{}}",
            "{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/list\"}",
            "{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/call\",\"params\":{\"name\":\"reset\",\"arguments\":{\"world\":\"b7\"}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"tools/call\",\"params\":{\"name\":\"send\",\"arguments\":{\"world\":\"b7\",\"command\":\"scroll.to\",\"value\":90}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"tools/call\",\"params\":{\"name\":\"frame\",\"arguments\":{\"world\":\"b7\",\"count\":3}}}",
            "{\"jsonrpc\":\"2.0\",\"id\":10,\"method\":\"tools/call\",\"params\":{\"name\":\"reset\",\"arguments\":{}}}",
        ];
        const BYTES: &[u8; 12] = b"{}[]\":,0-9 x";
        let seed = std::env::var("RUANIM_FUZZ_SEED")
            .ok()
            .and_then(|seed| seed.parse::<u64>().ok())
            .unwrap_or(0x3C9);
        let rounds = std::env::var("RUANIM_FUZZ_ROUNDS")
            .ok()
            .and_then(|rounds| rounds.parse::<usize>().ok())
            .unwrap_or(40);
        let mut noise = Noise { state: seed | 1 };
        let mut probe = Probe::new();
        for _ in 0..rounds * 25 {
            let mut bytes = LINES[noise.below(LINES.len())].as_bytes().to_vec();
            for _ in 0..noise.below(4) {
                let at = noise.below(bytes.len());
                bytes[at] = BYTES[noise.below(BYTES.len())];
            }
            let line = String::from_utf8_lossy(&bytes);
            if let Some(answer) = probe.server.handle(&line) {
                let answer = Json::parse(&answer).expect("Antwort ist JSON");
                assert_eq!(
                    answer.get("jsonrpc"),
                    Some(&Json::Text("2.0".into())),
                    "{line}"
                );
                assert!(
                    answer.get("result").is_some() != answer.get("error").is_some(),
                    "{line}"
                );
            }
            assert!(probe.server.stages.len() <= Server::WORLDS_MOST);
            assert_eq!(probe.main().name, Server::MAIN);
            for stage in &probe.server.stages {
                let named = Json::Object(vec![("world".into(), Json::Text(stage.name.clone()))]);
                assert_eq!(Server::world_name(&named), Ok(stage.name.as_str()));
                assert!(stage.world.values().iter().all(|value| value.is_finite()));
            }
        }
    }

    #[test]
    fn worlds_stay_apart_and_reset_makes_them_fresh() {
        let mut probe = Probe::new();
        let (reply, failed) = probe.call("reset", "{\"world\":\"b\"}");
        assert!(!failed);
        assert_eq!(reply.get("world"), Some(&Json::Text("b".into())));
        assert_eq!(
            reply.get("worlds"),
            Some(&Json::List(vec![
                Json::Text("main".into()),
                Json::Text("b".into())
            ]))
        );
        let (lane, failed) = probe.call(
            "send",
            "{\"world\":\"b\",\"command\":\"lane.add\",\"start\":5}",
        );
        assert!(!failed, "{lane:?}");
        assert!(
            !probe
                .call(
                    "send",
                    "{\"world\":\"b\",\"command\":\"scroll.to\",\"value\":700}"
                )
                .1
        );
        assert!(!probe.call("simulate", "{\"world\":\"b\"}").1);
        let b = &probe.server.stages[1];
        assert_eq!(b.world.values().len(), Lanes::WIDTH);
        assert_eq!(b.world.root().scroll(), 700.0);
        assert!(b.now > 0.0);
        assert!(probe.main().world.values().is_empty());
        assert_eq!(probe.main().world.root().scroll(), 0.0);
        assert_eq!(probe.main().now, 0.0);
        let (state, failed) = probe.call("read", "{\"world\":\"b\"}");
        assert!(!failed);
        assert_eq!(
            state.get("scroll").and_then(|s| s.get("value")),
            Some(&Json::Number(700.0))
        );
        assert!(
            !probe
                .call("send", "{\"command\":\"scroll.to\",\"value\":300}")
                .1
        );
        assert!(!probe.call("frame", "{\"count\":600}").1);
        assert_eq!(probe.main().world.root().scroll(), 300.0);
        let (reply, failed) = probe.call("reset", "{\"world\":\"b\"}");
        assert!(!failed);
        assert_eq!(
            reply.get("worlds").and_then(Json::list).map(<[Json]>::len),
            Some(2)
        );
        let b = &probe.server.stages[1];
        assert!(b.world.values().is_empty());
        assert_eq!((b.world.root().scroll(), b.now), (0.0, 0.0));
        assert_eq!(probe.main().world.root().scroll(), 300.0);
        assert!(!probe.call("reset", "{}").1);
        assert_eq!(probe.main().world.root().scroll(), 0.0);
        assert_eq!(probe.main().now, 0.0);
        assert_eq!(probe.server.stages.len(), 2);
    }

    #[test]
    fn world_errors_are_json_rpc_errors() {
        let mut probe = Probe::new();
        let long = "w".repeat(Server::NAME_MOST + 1);
        for (tool, arguments) in [
            ("read", "{\"world\":\"\"}".to_owned()),
            ("read", "{\"world\":5}".to_owned()),
            ("read", "{\"world\":\"a b\"}".to_owned()),
            ("read", "{\"world\":\"\u{e4}\"}".to_owned()),
            ("reset", format!("{{\"world\":\"{long}\"}}")),
            ("read", "{\"world\":\"elsewhere\"}".to_owned()),
            (
                "send",
                "{\"world\":\"elsewhere\",\"command\":\"world.pause\"}".to_owned(),
            ),
            ("describe", "{\"world\":\"elsewhere\"}".to_owned()),
            ("export", "{\"world\":[],\"clip\":\"1\"}".to_owned()),
            ("fly", "{}".to_owned()),
        ] {
            assert_eq!(
                probe.code(&Probe::line(tool, &arguments)),
                Some(Server::INVALID_PARAMS),
                "{tool} {arguments}"
            );
        }
        assert_eq!(probe.server.stages.len(), 1);
        let longest = "w".repeat(Server::NAME_MOST);
        assert!(
            !probe
                .call("reset", &format!("{{\"world\":\"{longest}\"}}"))
                .1
        );
        for at in 2..Server::WORLDS_MOST {
            assert!(
                !probe
                    .call("reset", &format!("{{\"world\":\"w-{at}._\"}}"))
                    .1
            );
        }
        assert_eq!(probe.server.stages.len(), Server::WORLDS_MOST);
        assert_eq!(
            probe.code(&Probe::line("reset", "{\"world\":\"one-more\"}")),
            Some(Server::INVALID_PARAMS)
        );
        assert_eq!(probe.server.stages.len(), Server::WORLDS_MOST);
        assert!(!probe.call("reset", "{\"world\":\"w-15._\"}").1);
        assert!(!probe.call("read", "{\"world\":\"w-15._\"}").1);
    }

    #[test]
    fn the_world_field_belongs_to_the_server_alone() {
        for spec in Remote::FIELDS {
            assert!(
                spec.fields().all(|field| field.name != "world"),
                "{} has its own world field",
                spec.name
            );
        }
        let mut probe = Probe::new();
        let (reply, failed) = probe.call(
            "send",
            "{\"world\":\"main\",\"command\":\"lane.add\",\"start\":1}",
        );
        assert!(!failed, "{reply:?}");
        assert_eq!(probe.main().world.values().len(), Lanes::WIDTH);
    }
}
