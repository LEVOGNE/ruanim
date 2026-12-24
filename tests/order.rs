struct Order;

impl Order {
    const FILES: [(&'static str, &'static str); 6] = [
        ("base.rs", include_str!("../src/base.rs")),
        ("tween.rs", include_str!("../src/tween.rs")),
        ("scroll.rs", include_str!("../src/scroll.rs")),
        ("drag.rs", include_str!("../src/drag.rs")),
        ("form.rs", include_str!("../src/form.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
    ];
    const TESTS: [(&'static str, &'static str); 2] = [
        ("tests/world.rs", include_str!("world.rs")),
        ("tests/order.rs", include_str!("order.rs")),
    ];
    const SELF: &'static str = "tests/order.rs";
    const CRATES: [&'static str; 2] = ["ruanim-mcp/src/main.rs", "ruanim-web/src/lib.rs"];
    const BRIDGE: &'static str = "ruanim-web/src/lib.rs";
    const SAFE: &'static str = "#![forbid(unsafe_code)]";
    const ENTRY: &'static str = "fn main() -> ExitCode {";
    const CLASSES: [&'static [&'static str]; 6] = [
        &[
            "Maths",
            "Text",
            "Ticks",
            "Pace",
            "Gap",
            "Throttle",
            "TempoCommand",
            "Tempo",
            "Handle",
            "Slots",
            "Random",
            "Shape",
            "Jump",
            "Bezier",
            "Stops",
            "Spring",
            "Decay",
            "Easing",
            "Countdown",
            "Motion",
            "Curve",
            "Step",
            "Animate",
            "Cue",
            "Reply",
            "Invalid",
            "Spill",
            "Json",
            "Space",
            "Color",
            "Matrix",
            "Tracker",
            "Detents",
            "Rubber",
            "Kind",
            "LaneCommand",
            "Lane",
            "Lanes",
            "TraceEntry",
            "Trace",
        ],
        &[
            "Origin",
            "Course",
            "Stagger",
            "Spread",
            "Each",
            "Goal",
            "Key",
            "Percent",
            "Composition",
            "Modifier",
            "Rule",
            "TrackSpec",
            "Repeat",
            "Playback",
            "ClipSpec",
            "Nudge",
            "Position",
            "Piece",
            "Part",
            "Pane",
            "Script",
            "Draft",
            "Segment",
            "Run",
            "Strand",
            "Timing",
            "Window",
            "Track",
            "Stage",
            "Playhead",
            "ClipSignal",
            "ClipEvent",
            "ClipCommand",
            "Claim",
            "Desk",
            "Clip",
            "FollowCommand",
            "GroupCommand",
            "Defaults",
            "Follower",
            "Bundle",
            "Followers",
            "Clips",
            "Sample",
            "Sense",
            "Knot",
            "Bake",
            "ExportFormat",
            "Export",
        ],
        &[
            "Axis",
            "Gestures",
            "Dimensions",
            "DeltaMode",
            "Input",
            "Phase",
            "Gesture",
            "VirtualScroll",
            "Layer",
            "Selection",
            "Url",
            "Flags",
            "UserData",
            "Scrolling",
            "Nesting",
            "Element",
            "Target",
            "Request",
            "Inertia",
            "Options",
            "Signal",
            "Flight",
            "Band",
            "Outcome",
            "Engine",
            "SnapKind",
            "Threshold",
            "SnapOptions",
            "Side",
            "Offset",
            "Mark",
            "Edge",
            "Align",
            "SnapRect",
            "SnapElement",
            "Snap",
            "Scope",
            "Source",
            "ScrollEvent",
            "ScrollCommand",
            "Nest",
            "Scrollers",
            "Coupling",
            "WatchSpec",
            "Link",
            "WatchOrder",
            "WatchCommand",
            "WatchSignal",
            "WatchEvent",
            "Zone",
            "Watch",
            "Watches",
        ],
        &[
            "ContactKind",
            "Contact",
            "DragAxis",
            "DragBounds",
            "DragSnap",
            "Rail",
            "Throw",
            "DragEdge",
            "DragSpec",
            "DragCommand",
            "DragPhase",
            "DragSignal",
            "DragEvent",
            "Hold",
            "Ride",
            "Drag",
            "Drags",
            "RecognizerSpec",
            "RecognizerCommand",
            "Heading",
            "RecognizerSignal",
            "RecognizerEvent",
            "Finger",
            "Duo",
            "Recognizer",
            "Recognizers",
        ],
        &[
            "Spot",
            "PathStep",
            "Scanner",
            "Cubic",
            "Bow",
            "Leg",
            "Station",
            "Pen",
            "Path",
            "Feed",
            "TrailSpec",
            "MorphSpec",
            "StrokeSpec",
            "Trail",
            "Morph",
            "Stroke",
            "Block",
            "Reveal",
            "ScrambleSpec",
            "Scramble",
            "Lines",
            "Node",
            "Change",
            "FlipSpec",
            "FlipNode",
            "Flip",
            "Craft",
            "Form",
            "FormCommand",
            "Forms",
        ],
        &[
            "Command",
            "Event",
            "World",
            "FieldShape",
            "FieldSpec",
            "CommandSpec",
            "Remote",
        ],
    ];
    const FORBIDDEN: [&'static str; 14] = [
        "!command.finite()",
        "Rc<",
        "RefCell",
        "dyn ",
        "thread_local",
        "static mut",
        "unsafe {",
        "unsafe fn",
        "unsafe impl",
        "panic!",
        ".unwrap(",
        ".expect(",
        "println!",
        "eprintln!",
    ];
    const FORMULAS: [&'static str; 13] = [
        ".exp(", ".powf(", ".powi(", ".sqrt(", ".cbrt(", ".hypot(", ".atan2(", ".ln(", ".log2(",
        ".log10(", ".sin(", ".cos(", ".tan(",
    ];
    const FORMULA_RATCHET: [usize; 6] = [usize::MAX, 0, 0, 0, 0, 0];
    const LOOSE: [&'static str; 4] = ["fn ", "const ", "static ", "type "];
    const WASM_PROFILE: [&'static str; 5] = [
        "inherits = \"release\"",
        "opt-level = \"z\"",
        "lto = true",
        "codegen-units = 1",
        "panic = \"abort\"",
    ];

    fn wasm_profile_misses(manifest: &str) -> Vec<&'static str> {
        let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
        let section: Vec<&str> = lines
            .iter()
            .position(|line| *line == "[profile.wasm]")
            .map_or(&[][..], |start| &lines[start + 1..])
            .iter()
            .take_while(|line| !line.starts_with('['))
            .copied()
            .collect();
        Order::WASM_PROFILE
            .into_iter()
            .filter(|setting| !section.contains(setting))
            .collect()
    }

    const DEPENDENCY_TABLES: [&'static str; 4] = [
        "dependencies",
        "dev-dependencies",
        "build-dependencies",
        "workspace.dependencies",
    ];
    const LINKED: [(&'static str, &'static str); 1] = [("ruanim", "path = \"..\"")];

    fn dependency_header(header: &str) -> Option<Option<&str>> {
        let table = header.strip_prefix("target.").map_or(header, |rest| {
            rest.split_once('.').map_or("", |(_, tail)| tail)
        });
        Order::DEPENDENCY_TABLES.iter().find_map(|name| {
            if table == *name {
                Some(None)
            } else {
                table
                    .strip_prefix(*name)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .map(Some)
            }
        })
    }

    fn dependency_entries(manifest: &str) -> Vec<(String, String, String)> {
        let mut entries: Vec<(String, String, String)> = Vec::new();
        let mut section = String::new();
        let mut table = false;
        let mut open: Option<usize> = None;
        for raw in manifest.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                section = line.trim_matches(['[', ']']).trim().to_owned();
                table = false;
                open = None;
                match Order::dependency_header(&section) {
                    Some(None) => table = true,
                    Some(Some(name)) => {
                        entries.push((section.clone(), name.to_owned(), String::new()));
                        open = Some(entries.len() - 1);
                    }
                    None => {}
                }
            } else if let Some(index) = open {
                entries[index].2.push_str(line);
                entries[index].2.push('\n');
            } else if let Some((key, value)) = line.split_once('=').filter(|_| table) {
                let name = key
                    .trim()
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_matches('"');
                entries.push((section.clone(), name.to_owned(), value.trim().to_owned()));
            }
        }
        entries
    }

    fn dependency_misses(manifest: &str, allowed: &[(&str, &str)]) -> Vec<String> {
        Order::dependency_entries(manifest)
            .into_iter()
            .filter(|(_, name, text)| {
                !allowed
                    .iter()
                    .any(|&(crate_name, path)| crate_name == name.as_str() && text.contains(path))
            })
            .map(|(section, name, _)| format!("[{section}] {name}"))
            .collect()
    }

    const INCLUDE_KEY: &'static str = "include";
    const INCLUDE_AREAS: [&'static str; 2] = ["js", "docs"];

    fn include_misses(manifest: &str) -> Vec<String> {
        let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
        let Some(start) = lines.iter().position(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| key.trim() == Order::INCLUDE_KEY)
        }) else {
            return vec!["include fehlt".to_owned()];
        };
        let mut value = String::new();
        for line in &lines[start..] {
            value.push_str(line);
            if line.contains(']') {
                break;
            }
        }
        value
            .split('"')
            .skip(1)
            .step_by(2)
            .filter(|entry| {
                let head = entry.split('/').next().unwrap_or(entry);
                entry.starts_with('*') || Order::INCLUDE_AREAS.contains(&head)
            })
            .map(|entry| format!("include: {entry}"))
            .collect()
    }

    const FEATURE_LINES: [&'static str; 6] = [
        "default = [\"scroll\", \"tween\", \"drag\", \"form\", \"remote\"]",
        "scroll = []",
        "tween = []",
        "drag = [\"scroll\"]",
        "form = []",
        "remote = []",
    ];
    const FEATURE_ITEMS: [(&'static str, &'static str); 5] = [
        ("pub mod drag;", "drag"),
        ("pub mod form;", "form"),
        ("pub mod scroll;", "scroll"),
        ("pub mod tween;", "tween"),
        ("pub struct Remote;", "remote"),
    ];
    const FEATURE_COMBINATIONS: &'static str = "COMBINATIONS = (\"\", \"scroll\", \"tween\", \"drag\", \"form\", \"remote\", \"scroll,remote\")";

    fn feature_misses(manifest: &str, lib: &str, program: &str) -> Vec<String> {
        let mut misses = Vec::new();
        let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
        for line in Order::FEATURE_LINES {
            if !lines.contains(&line) {
                misses.push(format!("Cargo.toml: {line}"));
            }
        }
        let code: Vec<&str> = lib.lines().map(str::trim).collect();
        for (item, feature) in Order::FEATURE_ITEMS {
            let gate = format!("#[cfg(feature = \"{feature}\")]");
            match code.iter().position(|line| *line == item) {
                Some(at) if code[at.saturating_sub(2)..at].contains(&gate.as_str()) => {}
                _ => misses.push(format!("lib.rs: {item} ohne {gate}")),
            }
        }
        if !program.contains(Order::FEATURE_COMBINATIONS) {
            misses.push("tools/pruefung.py: Feature-Kombinationen".to_owned());
        }
        misses
    }

    fn wasm_builds_use_profile(readme: &str) -> bool {
        let builds: Vec<&str> = readme
            .lines()
            .filter(|line| line.contains("cargo build") && line.contains("wasm32-unknown-unknown"))
            .collect();
        !builds.is_empty() && builds.iter().all(|line| line.contains("--profile wasm"))
    }

    fn every() -> Vec<(&'static str, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<(&'static str, String)> = Order::FILES
            .iter()
            .map(|(name, text)| (*name, (*text).to_owned()))
            .chain(
                Order::TESTS
                    .iter()
                    .map(|(name, text)| (*name, (*text).to_owned())),
            )
            .collect();
        for name in Order::CRATES {
            match std::fs::read_to_string(root.join(name)) {
                Ok(text) => files.push((name, text)),
                Err(_) => println!("Wächter: {name} fehlt, geprüft wird nur der Kern"),
            }
        }
        files
    }

    fn code(text: &str) -> String {
        let mut kept = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("\n#[cfg(test)]") {
            kept.push_str(&rest[..=start]);
            let block = &rest[start + 1..];
            rest = block.find("\n}\n").map_or("", |end| &block[end + 3..]);
        }
        kept.push_str(rest);
        kept.split_inclusive('\n')
            .map(|line| {
                let trimmed = line.trim_start();
                if trimmed.starts_with("///") || trimmed.starts_with("//!") {
                    "\n"
                } else {
                    line
                }
            })
            .collect()
    }

    fn comments(text: &str) -> Vec<usize> {
        let mut found = Vec::new();
        let mut line = 1;
        let mut quoted = false;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\n' => line += 1,
                '\\' if quoted => {
                    if chars.next() == Some('\n') {
                        line += 1;
                    }
                }
                '"' => quoted = !quoted,
                '\'' if !quoted => {
                    let mut ahead = chars.clone();
                    let literal = match ahead.next() {
                        Some('\\') => ahead.position(|next| next == '\'').map(|at| at + 2),
                        Some(_) => (ahead.next() == Some('\'')).then_some(2),
                        None => None,
                    };
                    for _ in 0..literal.unwrap_or(0) {
                        chars.next();
                    }
                }
                '/' if !quoted && matches!(chars.peek(), Some('/' | '*')) => {
                    found.push(line);
                    if chars.peek() == Some(&'/') {
                        for next in chars.by_ref() {
                            if next == '\n' {
                                line += 1;
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let lines: Vec<&str> = text.lines().collect();
        found.retain(|&number| !Self::documented(&lines, number - 1));
        found
    }

    fn documented(lines: &[&str], index: usize) -> bool {
        let line = lines.get(index).map_or("", |line| line.trim_start());
        if line.starts_with("//!") {
            return lines[..index].iter().all(|line| line.starts_with("//!"));
        }
        if line != "///" && !line.starts_with("/// ") {
            return false;
        }
        let Some(item) = lines[index + 1..].iter().find(|line| {
            let line = line.trim_start();
            !line.starts_with("///") && !line.starts_with("#[")
        }) else {
            return false;
        };
        let trimmed = item.trim_start();
        if trimmed.starts_with("pub ") || trimmed.starts_with(|c: char| c.is_ascii_uppercase()) {
            return true;
        }
        let indent = item.len() - trimmed.len();
        let field = trimmed
            .split_once(": ")
            .is_some_and(|(name, _)| name.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        field
            && lines[..index]
                .iter()
                .rev()
                .find(|line| {
                    let open = line.trim_start();
                    !open.is_empty() && !open.starts_with("///") && line.len() - open.len() < indent
                })
                .map(|open| open.trim())
                .is_some_and(|open| {
                    open.starts_with(|c: char| c.is_ascii_uppercase()) && open.ends_with('{')
                })
    }

    fn classes(text: &str) -> Vec<String> {
        Self::code(text)
            .lines()
            .filter_map(|line| {
                let line = line
                    .strip_prefix("pub(crate) ")
                    .or_else(|| line.strip_prefix("pub "))
                    .unwrap_or(line);
                let rest = ["struct ", "enum ", "trait "]
                    .iter()
                    .find_map(|kind| line.strip_prefix(kind))?;
                let end = rest
                    .find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(rest.len());
                Some(rest[..end].to_owned())
            })
            .collect()
    }

    fn mentions(text: &str, word: &str) -> bool {
        let bytes = text.as_bytes();
        let inside = |index: usize| {
            bytes
                .get(index)
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        };
        let quoted = |start: usize| {
            bytes.get(start.wrapping_sub(1)) == Some(&b'"')
                && bytes.get(start + word.len()) == Some(&b'"')
        };
        text.match_indices(word).any(|(start, _)| {
            !inside(start.wrapping_sub(1)) && !inside(start + word.len()) && !quoted(start)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_files_are_exactly_the_areas() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found: Vec<String> = std::fs::read_dir(folder)
            .expect("src lesbar")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        let mut listed: Vec<String> = Order::FILES
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect();
        listed.sort();
        assert_eq!(
            found, listed,
            "neue Dateien nur nach ausdrücklicher Entscheidung des Nutzers"
        );
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let mut found: Vec<String> = std::fs::read_dir(folder)
            .expect("tests lesbar")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".rs"))
            .collect();
        found.sort();
        let mut listed: Vec<String> = Order::TESTS
            .iter()
            .map(|(name, _)| name.trim_start_matches("tests/").to_owned())
            .collect();
        listed.sort();
        assert_eq!(
            found, listed,
            "neue Testdateien nur nach ausdrücklicher Entscheidung des Nutzers"
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_wasm_profile_is_small_and_release_stays() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml lesbar");
        assert_eq!(
            Order::wasm_profile_misses(&manifest),
            Vec::<&str>::new(),
            "fehlt in [profile.wasm]"
        );
        let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
        assert!(
            !lines.contains(&"[profile.release]"),
            "release bleibt unverändert für Messtests und Fuzzing"
        );
        let readme = std::fs::read_to_string(root.join("ruanim-web/README.md"))
            .expect("README von ruanim-web lesbar");
        assert!(
            Order::wasm_builds_use_profile(&readme),
            "der WASM-Bauaufruf im README benutzt --profile wasm"
        );
        assert!(
            readme.contains(
                "cargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown"
            )
        );
        assert!(readme.contains("target/wasm32-unknown-unknown/wasm/ruanim_web.wasm"));
        assert!(!readme.contains("about 575 KB"));
        let main = std::fs::read_to_string(root.join("README.md")).expect("README lesbar");
        assert!(
            main.lines()
                .all(|line| !line.contains("cargo build") || line.contains("--profile wasm")),
            "der WASM-Bauaufruf im Haupt-README benutzt --profile wasm"
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_every_crate_has_its_own_readme() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut heads = Vec::new();
        for folder in ["", "ruanim-mcp/", "ruanim-web/"] {
            let manifest = std::fs::read_to_string(root.join(format!("{folder}Cargo.toml")))
                .expect("Cargo.toml lesbar");
            let lines: Vec<&str> = manifest.lines().map(str::trim).collect();
            assert!(
                lines.contains(&"readme = \"README.md\""),
                "{folder}Cargo.toml zeigt auf ein fremdes README"
            );
            assert!(
                lines
                    .iter()
                    .any(|line| line.starts_with("include = [") && line.contains("\"README.md\"")),
                "{folder}Cargo.toml packt sein README nicht ein"
            );
            let readme = std::fs::read_to_string(root.join(format!("{folder}README.md")))
                .expect("README lesbar");
            heads.push(readme.lines().next().unwrap_or_default().to_owned());
        }
        assert_eq!(heads, ["# RuAnim", "# ruanim-mcp", "# ruanim-web"]);
        let mcp = std::fs::read_to_string(root.join("ruanim-mcp/README.md")).expect("lesbar");
        let first = mcp
            .lines()
            .find(|line| !line.is_empty() && !line.starts_with('#'));
        assert!(
            first.is_some_and(|line| line.contains("Model Context Protocol (MCP)")),
            "MCP steht oben im README von ruanim-mcp"
        );
        for tool in [
            "send", "describe", "frame", "read", "simulate", "export", "reset",
        ] {
            assert!(
                mcp.contains(&format!("| `{tool}` |"))
                    && mcp
                        .lines()
                        .any(|line| line.starts_with(&format!("{tool:<10} {{"))),
                "{tool} fehlt in Tabelle oder Beispiel"
            );
        }
        let main = std::fs::read_to_string(root.join("README.md")).expect("lesbar");
        for link in ["ruanim-mcp/README.md", "ruanim-web/README.md"] {
            assert!(main.contains(link), "das Haupt-README verlinkt {link}");
        }
        assert!(
            !main.contains("ruanim_values_len") && !main.contains("bytes ("),
            "Exporttabelle und Größen stehen nur im README von ruanim-web"
        );
    }

    #[test]
    fn order_features_gate_every_area_and_the_quick_profile_checks_them() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml lesbar");
        let program =
            std::fs::read_to_string(root.join("tools/pruefung.py")).expect("pruefung.py lesbar");
        assert_eq!(
            Order::feature_misses(&manifest, Order::FILES[5].1, &program),
            Vec::<String>::new()
        );
    }

    #[test]
    fn order_feature_guard_sees_every_missing_gate() {
        let manifest = Order::FEATURE_LINES.join("\n");
        let lib = "#[cfg(feature = \"drag\")]\npub mod drag;\n#[cfg(feature = \"form\")]\npub mod form;\n#[cfg(feature = \"scroll\")]\npub mod scroll;\n#[cfg(feature = \"tween\")]\npub mod tween;\n#[cfg(feature = \"remote\")]\n#[derive(Debug)]\npub struct Remote;\n";
        assert_eq!(
            Order::feature_misses(&manifest, lib, Order::FEATURE_COMBINATIONS),
            Vec::<String>::new()
        );
        assert_eq!(
            Order::feature_misses("", lib, Order::FEATURE_COMBINATIONS).len(),
            Order::FEATURE_LINES.len()
        );
        assert_eq!(
            Order::feature_misses(
                &manifest,
                &lib.replace("#[cfg(feature = \"form\")]\n", ""),
                Order::FEATURE_COMBINATIONS
            )
            .len(),
            1
        );
        assert_eq!(Order::feature_misses(&manifest, lib, "").len(), 1);
    }

    #[test]
    fn order_wasm_guard_sees_every_missing_setting() {
        let good = "[package]\nname = \"x\"\n\n[profile.wasm]\ninherits = \"release\"\nopt-level = \"z\"\nlto = true\ncodegen-units = 1\npanic = \"abort\"\n";
        assert_eq!(Order::wasm_profile_misses(good), Vec::<&str>::new());
        assert_eq!(Order::wasm_profile_misses("[package]\n").len(), 5);
        let loose = good.replace("lto = true", "lto = false");
        assert_eq!(Order::wasm_profile_misses(&loose), ["lto = true"]);
        let fast = good.replace("opt-level = \"z\"", "opt-level = 3");
        assert_eq!(Order::wasm_profile_misses(&fast), ["opt-level = \"z\""]);
        let alone = good.replace("inherits = \"release\"\n", "");
        assert_eq!(
            Order::wasm_profile_misses(&alone),
            ["inherits = \"release\""]
        );
        let elsewhere =
            good.replace("panic = \"abort\"\n", "") + "\n[profile.dev]\npanic = \"abort\"\n";
        assert_eq!(
            Order::wasm_profile_misses(&elsewhere),
            ["panic = \"abort\""]
        );
        let units = good.replace("codegen-units = 1", "codegen-units = 16");
        assert_eq!(Order::wasm_profile_misses(&units), ["codegen-units = 1"]);
        let profiled = "```sh\ncargo build --profile wasm -p ruanim-web --target wasm32-unknown-unknown\n```\n";
        assert!(Order::wasm_builds_use_profile(profiled));
        let released = profiled.replace("--profile wasm", "--release");
        assert!(!Order::wasm_builds_use_profile(&released));
        assert!(!Order::wasm_builds_use_profile("no build here\n"));
        assert!(!Order::wasm_builds_use_profile(&format!(
            "{profiled}{released}"
        )));
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_dependencies_stay_empty() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifests: [(&str, &[(&str, &str)]); 3] = [
            ("Cargo.toml", &[]),
            ("ruanim-mcp/Cargo.toml", &Order::LINKED),
            ("ruanim-web/Cargo.toml", &Order::LINKED),
        ];
        for (name, allowed) in manifests {
            let manifest = std::fs::read_to_string(root.join(name)).expect("Manifest lesbar");
            assert_eq!(
                Order::dependency_misses(&manifest, allowed),
                Vec::<String>::new(),
                "fremde Abhängigkeit in {name}"
            );
        }
    }

    #[test]
    fn order_dependency_guard_sees_every_foreign_crate() {
        assert_eq!(Order::dependency_misses("", &[]), Vec::<String>::new());
        let tables = [
            "[dependencies]\nserde = \"1\"\n",
            "[dev-dependencies]\nserde = \"1\"\n",
            "[build-dependencies]\nserde = \"1\"\n",
            "[workspace.dependencies]\nserde = \"1\"\n",
            "[target.'cfg(unix)'.dependencies]\nserde = \"1\"\n",
            "[target.'cfg(unix)'.dev-dependencies]\nserde = \"1\"\n",
            "[target.'cfg(unix)'.build-dependencies]\nserde = \"1\"\n",
            "[dependencies.serde]\nversion = \"1\"\n",
            "[dev-dependencies.serde]\nversion = \"1\"\n",
            "[build-dependencies.serde]\nversion = \"1\"\n",
            "[workspace.dependencies.serde]\nversion = \"1\"\n",
            "[target.'cfg(unix)'.dependencies.serde]\nversion = \"1\"\n",
        ];
        for manifest in tables {
            assert_eq!(
                Order::dependency_misses(manifest, &[]).len(),
                1,
                "{manifest}"
            );
            assert_eq!(
                Order::dependency_misses(manifest, &Order::LINKED).len(),
                1,
                "{manifest}"
            );
        }
        let linked = "[dependencies]\nruanim = { path = \"..\", version = \"0.1.12\" }\n";
        assert_eq!(
            Order::dependency_misses(linked, &Order::LINKED),
            Vec::<String>::new()
        );
        assert_eq!(Order::dependency_misses(linked, &[]).len(), 1);
        let header = "[dependencies.ruanim]\npath = \"..\"\n";
        assert_eq!(
            Order::dependency_misses(header, &Order::LINKED),
            Vec::<String>::new()
        );
        let plain = "[dependencies]\nruanim = \"0.1.12\"\n";
        assert_eq!(Order::dependency_misses(plain, &Order::LINKED).len(), 1);
        let outside = "[dependencies]\nruanim = { path = \"../other\" }\n";
        assert_eq!(Order::dependency_misses(outside, &Order::LINKED).len(), 1);
        let mixed = format!("{linked}serde = \"1\"\n");
        assert_eq!(Order::dependency_misses(&mixed, &Order::LINKED).len(), 1);
        let elsewhere = "[package.metadata.serde]\nversion = \"1\"\n[features]\nserde = []\n[dependencies]\n# serde = \"1\"\n";
        assert_eq!(
            Order::dependency_misses(elsewhere, &[]),
            Vec::<String>::new()
        );
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_include_lists_leave_out_js_and_docs() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in [
            "Cargo.toml",
            "ruanim-mcp/Cargo.toml",
            "ruanim-web/Cargo.toml",
        ] {
            let manifest = std::fs::read_to_string(root.join(name)).expect("Manifest lesbar");
            assert_eq!(
                Order::include_misses(&manifest),
                Vec::<String>::new(),
                "include-Liste in {name}"
            );
        }
    }

    #[test]
    fn order_include_guard_sees_js_and_docs() {
        let green = "[package]\ninclude = [\"src/**/*.rs\", \"README.md\"]\n";
        assert_eq!(Order::include_misses(green), Vec::<String>::new());
        let multiline = "[package]\ninclude = [\n    \"src/**/*.rs\",\n    \"js/ruanim.js\",\n]\n";
        let red = [
            "[package]\ninclude = [\"js/ruanim.js\"]\n",
            "[package]\ninclude = [\"docs/**\"]\n",
            "[package]\ninclude = [\"docs/ruanim_web.wasm\"]\n",
            "[package]\ninclude = [\"**/*\"]\n",
            "[package]\nreadme = \"README.md\"\n",
            multiline,
        ];
        for manifest in red {
            assert_eq!(Order::include_misses(manifest).len(), 1, "{manifest}");
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_has_no_comments() {
        for (name, text) in Order::every() {
            assert_eq!(
                Order::comments(&text),
                Vec::<usize>::new(),
                "Kommentare in {name}"
            );
        }
    }

    #[test]
    fn order_guards_see_through_strings_and_every_test_block() {
        let text = "a\n// eins\nlet x = \"https://a\"; // zwei\nlet c = '\"'; /* drei */\nlet q = '\\'';\n";
        assert_eq!(Order::comments(text), [2, 3, 4]);
        let text = "//! crate\n/// don't \"x\"\n#[derive(Debug)]\npub struct A;\n/// hidden\nstruct B;\nfn c() {\n    //! inner\n}\n//// four\npub fn d() {}\n";
        assert_eq!(Order::comments(text), [5, 8, 10]);
        let text = "fn a() {}\n#[cfg(test)]\nmod t {\n    x\n}\nfn b() {}\n#[cfg(test)]\nmod u {\n}\nfn c() {}\n";
        assert_eq!(Order::code(text), "fn a() {}\nfn b() {}\nfn c() {}\n");
        assert!(Order::mentions("x = Cubic::new();", "Cubic"));
        assert!(!Order::mentions(
            "\"Cubic\" => 3, \"inCubic\", MyCubic",
            "Cubic"
        ));
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_only_classes_live_at_the_top() {
        for (name, text) in Order::every() {
            for line in Order::code(&text).lines() {
                let line = line
                    .strip_prefix("pub(crate) ")
                    .or_else(|| line.strip_prefix("pub "))
                    .unwrap_or(line);
                assert!(
                    !Order::LOOSE.iter().any(|loose| line.starts_with(loose))
                        || line == Order::ENTRY,
                    "freies Element außerhalb einer Klasse in {name}: {line}"
                );
            }
        }
    }

    #[test]
    fn order_every_class_has_one_place() {
        let mut all = Vec::new();
        for ((name, text), expected) in Order::FILES.iter().zip(Order::CLASSES) {
            assert_eq!(
                Order::classes(text),
                expected,
                "Klassen in {name} weichen von der Tabelle ab (Reihenfolge der Datei)"
            );
            all.extend_from_slice(expected);
        }
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "Klassenname doppelt vergeben");
    }

    #[test]
    fn order_areas_use_only_lower_areas() {
        for (level, (name, text)) in Order::FILES.iter().enumerate() {
            let code = Order::code(text);
            for higher in &Order::CLASSES[level + 1..] {
                for class in *higher {
                    assert!(
                        !Order::mentions(&code, class),
                        "{name} verweist nach oben auf {class}"
                    );
                }
            }
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "Miri sperrt den Dateizugriff")]
    fn order_forbidden_words_stay_out() {
        for (name, text) in Order::every() {
            let code = Order::code(&text);
            let bridge = name == Order::BRIDGE;
            let test = name.starts_with("tests/");
            for word in Order::FORBIDDEN {
                if !(bridge && word.starts_with("unsafe")) && name != Order::SELF {
                    assert!(!code.contains(word), "{word} in {name}");
                }
            }
            assert!(
                bridge
                    || test
                    || name != "lib.rs" && !name.starts_with("ruanim-")
                    || code.contains(Order::SAFE),
                "{name} ohne {}",
                Order::SAFE
            );
        }
    }

    #[test]
    fn order_every_command_is_a_text_command() {
        let mut named: Vec<String> = Order::FILES
            .iter()
            .flat_map(|(_, text)| {
                let code = Order::code(text);
                code.match_indices("=> \"")
                    .filter_map(|(at, marker)| {
                        let rest = &code[at + marker.len()..];
                        let name = &rest[..rest.find('"')?];
                        let mut parts = name.split('.');
                        let area = parts.next()?;
                        let verb = parts.next()?;
                        let word = |part: &str| {
                            !part.is_empty()
                                && part.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                        };
                        (parts.next().is_none() && word(area) && word(verb))
                            .then(|| name.to_owned())
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        named.sort_unstable();
        named.dedup();
        let mut listed: Vec<String> = ruanim::Remote::NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        listed.sort_unstable();
        assert_eq!(
            named, listed,
            "jeder Befehlsname steht genau einmal in Remote::NAMES"
        );
    }

    #[test]
    fn order_every_command_name_has_exactly_one_field_entry() {
        for name in ruanim::Remote::NAMES {
            let entries = ruanim::Remote::FIELDS
                .iter()
                .filter(|spec| spec.name == name)
                .count();
            assert_eq!(
                entries, 1,
                "{name} braucht genau einen Eintrag in Remote::FIELDS"
            );
        }
        let listed: Vec<&str> = ruanim::Remote::FIELDS
            .iter()
            .map(|spec| spec.name)
            .collect();
        assert_eq!(
            listed,
            ruanim::Remote::NAMES.to_vec(),
            "Remote::FIELDS hat dieselben Namen in derselben Reihenfolge wie Remote::NAMES"
        );
    }

    #[test]
    fn order_field_entries_are_well_formed() {
        use ruanim::base::Json;
        for spec in ruanim::Remote::FIELDS {
            let mut keys: Vec<&str> = spec.fields().map(|field| field.name).collect();
            keys.sort_unstable();
            let count = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), count, "{}: Feldname doppelt", spec.name);
            for field in spec.fields() {
                let place = format!("{}.{}", spec.name, field.name);
                assert_ne!(field.name, "command", "{place}");
                let sample = Json::parse(field.sample).expect("Beispiel ist JSON");
                assert!(field.shape.fits(&sample), "{place}: Beispiel passt nicht");
                if field.required {
                    assert_eq!(field.default, "", "{place}: Pflichtfeld ohne Standardwert");
                } else {
                    let default = Json::parse(field.default).expect("Standardwert ist JSON");
                    assert!(
                        default == Json::Null || field.shape.fits(&default),
                        "{place}: Standardwert passt nicht"
                    );
                }
            }
        }
    }

    #[test]
    fn order_formulas_live_in_the_foundation() {
        for ((name, text), allowed) in Order::FILES.iter().zip(Order::FORMULA_RATCHET) {
            let code = Order::code(text);
            let count: usize = Order::FORMULAS
                .iter()
                .map(|formula| code.matches(formula).count())
                .sum();
            assert!(
                count <= allowed,
                "Fachrechnung außerhalb des Fundaments in {name}: {count}, erlaubt {allowed}"
            );
            if allowed != usize::MAX {
                assert_eq!(
                    count, allowed,
                    "Ratsche in {name} senken: jetzt {count}, Tabelle {allowed}"
                );
            }
        }
    }
}
