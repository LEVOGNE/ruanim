import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path


class Paths:
    def __init__(self, root: Path):
        self.root = root
        self.home = root / "target" / "pruefung"
        self.status = self.home / "status.json"
        self.lock = self.home / "lauf.lock"
        self.logs = self.home / "logs"
        self.stands = self.home / "stand"

    def prepare(self):
        self.logs.mkdir(parents=True, exist_ok=True)
        self.stands.mkdir(parents=True, exist_ok=True)


class Inputs:
    FILES = ("Cargo.toml", "Cargo.lock", "README.md")
    FOLDERS = ("src", "tests", "ruanim-mcp", "ruanim-web")

    def __init__(self, root: Path):
        self.root = root

    def listed(self):
        found = [self.root / name for name in self.FILES if (self.root / name).is_file()]
        for folder in self.FOLDERS:
            base = self.root / folder
            if base.is_dir():
                found.extend(sorted(path for path in base.rglob("*") if path.is_file()))
        return found

    def digest(self, tools: str):
        hasher = hashlib.sha256(tools.encode())
        for path in self.listed():
            hasher.update(str(path.relative_to(self.root)).encode())
            hasher.update(path.read_bytes())
        return hasher.hexdigest()[:16]

    def freeze(self, target: Path):
        if target.exists():
            return target
        staging = target.with_name(target.name + ".neu")
        if staging.exists():
            shutil.rmtree(staging)
        for path in self.listed():
            destination = staging / path.relative_to(self.root)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, destination)
        staging.rename(target)
        return target


class SafetyGuard:
    MARK = "#![forbid(unsafe_code)]"
    FILES = ("src/lib.rs", "ruanim-mcp/src/main.rs")

    def __init__(self, root: Path):
        self.root = root

    def broken(self):
        missing = []
        for name in self.FILES:
            path = self.root / name
            if not path.is_file() or self.MARK not in path.read_text(errors="replace"):
                missing.append(name)
        return missing


class Tools:
    def __init__(self):
        self.versions = {
            "stable": self.ask(["rustc", "--version"]),
            "nightly": self.ask(["rustc", "+nightly", "--version"]),
            "miri": self.ask(["cargo", "+nightly", "miri", "--version"]),
        }

    @staticmethod
    def ask(command):
        try:
            done = subprocess.run(command, capture_output=True, text=True, timeout=60)
        except (OSError, subprocess.TimeoutExpired):
            return "fehlt"
        return done.stdout.strip() if done.returncode == 0 else "fehlt"

    def key(self, *names):
        return "|".join(self.versions[name] for name in names)


class Lock:
    def __init__(self, path: Path):
        self.path = path
        self.held = False

    def stale(self, owner: str):
        try:
            pid = int(owner.split()[0])
        except (IndexError, ValueError):
            return True
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return True
        except OSError:
            return False
        return False

    def open(self):
        return os.open(self.path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)

    def __enter__(self):
        try:
            handle = self.open()
        except FileExistsError:
            try:
                owner = self.path.read_text().strip()
            except OSError:
                owner = ""
            if not self.stale(owner):
                raise SystemExit(f"Ein anderer Lauf hält die Sperre ({owner}): {self.path}")
            self.path.unlink(missing_ok=True)
            try:
                handle = self.open()
            except FileExistsError:
                raise SystemExit(f"Ein anderer Lauf hält die Sperre: {self.path}")
        os.write(handle, f"{os.getpid()} {time.strftime('%Y-%m-%d %H:%M:%S')}".encode())
        os.close(handle)
        self.held = True
        return self

    def __exit__(self, *_):
        if self.held:
            self.path.unlink(missing_ok=True)


class Status:
    def __init__(self, path: Path):
        self.path = path
        self.broken = False
        self.data = self.load()

    def load(self):
        if not self.path.exists():
            return {"checks": {}, "fuzz_next_seed": 1}
        try:
            data = json.loads(self.path.read_text())
            data.setdefault("checks", {})
            data.setdefault("fuzz_next_seed", 1)
            return data
        except (OSError, json.JSONDecodeError):
            self.broken = True
            return {"checks": {}, "fuzz_next_seed": 1}

    def entry(self, name):
        return self.data["checks"].get(name)

    def record(self, name, entry):
        self.data["checks"][name] = entry
        self.save()

    def save(self):
        staging = self.path.with_suffix(".tmp")
        staging.write_text(json.dumps(self.data, indent=2, ensure_ascii=False))
        os.replace(staging, self.path)


@dataclass
class Outcome:
    name: str
    verdict: str
    reason: str = ""
    seconds: float = 0.0
    log: str = ""


@dataclass
class Check:
    name: str
    command: list
    tools: tuple = ("stable",)
    environment: dict = field(default_factory=dict)
    max_age_days: float = 0.0
    frozen: bool = False
    heavy: bool = False
    repeats: bool = False
    on_change: bool = True
    guarded: bool = False
    limit: int = 3600

    def execute(self, step, workdir, environment, sink):
        process = subprocess.Popen(step, cwd=workdir, env=environment, stdout=sink, stderr=subprocess.STDOUT,
                                   start_new_session=True)
        try:
            return process.wait(timeout=self.limit), ""
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
            return -1, f"Zeitlimit {self.limit // 60} min überschritten, Schritt abgebrochen"

    def due(self, entry, digest, tool_key, now):
        if entry is None:
            return "nie gelaufen"
        if entry.get("result") != "ok":
            return "letzter Lauf nicht grün"
        if self.on_change and entry.get("digest") != digest:
            return "Eingaben geändert"
        if entry.get("tools") != tool_key:
            return "Werkzeuge geändert"
        if self.max_age_days and now - entry.get("success_at", 0) > self.max_age_days * 86400:
            return "Höchstalter überschritten"
        if self.repeats:
            return "neue Eingaben je Lauf"
        return ""

    def steps(self):
        return [list(self.command)]

    def blocker(self, root: Path):
        return ""

    def inspect(self, root: Path):
        return ""


class FeatureCheck(Check):
    COMBINATIONS = ("", "scroll", "tween", "drag", "form", "remote", "scroll,remote")

    def steps(self):
        return [
            ["cargo", "check", "-p", "ruanim", "--no-default-features"] + (["--features", features] if features else [])
            for features in self.COMBINATIONS
        ]


class FuzzCheck(Check):
    SEEDS_PER_RUN = 8

    def seeds(self, status: Status):
        first = int(status.data["fuzz_next_seed"])
        return list(range(first, first + self.SEEDS_PER_RUN))


class SizeCheck(Check):
    TARGET = "wasm32-unknown-unknown"
    ARTIFACT = Path("wasm32-unknown-unknown") / "wasm" / "ruanim_web.wasm"
    README = Path("ruanim-web") / "README.md"
    MARGIN = 0.05
    FULL = "`--profile wasm`"
    SCROLL = "`--profile wasm --no-default-features --features scroll`"
    GOAL = re.compile(r"scroll build is at most ([0-9][0-9,]*) bytes")

    def __init__(self, name, command, label=FULL, goal=False, **options):
        super().__init__(name, command, **options)
        self.label = label
        self.goal = goal
        self.pattern = re.compile(r"([0-9][0-9,]*) bytes \([0-9.]+ KB\) with " + re.escape(label))

    def blocker(self, root: Path):
        sysroot = Tools.ask(["rustc", "--print", "sysroot"])
        if sysroot == "fehlt":
            return "rustc fehlt"
        if not (Path(sysroot) / "lib" / "rustlib" / self.TARGET).is_dir():
            return f"Ziel {self.TARGET} fehlt (rustup target add {self.TARGET})"
        if self.recorded(root) is None:
            return f"README nennt keine Größe mit {self.label}"
        if self.goal and self.target(root) is None:
            return "README nennt keine Zielgröße für den Scroll-Bau"
        return ""

    def read(self, root: Path, pattern):
        readme = root / self.README
        found = pattern.findall(readme.read_text(errors="replace")) if readme.is_file() else []
        return int(found[0].replace(",", "")) if len(found) == 1 else None

    def recorded(self, root: Path):
        return self.read(root, self.pattern)

    def target(self, root: Path):
        return self.read(root, self.GOAL)

    def artifact(self, root: Path):
        target = Path(os.environ.get("CARGO_TARGET_DIR") or root / "target")
        return (target if target.is_absolute() else root / target) / self.ARTIFACT

    def inspect(self, root: Path):
        recorded = self.recorded(root)
        if recorded is None:
            return f"README nennt keine Größe mit {self.label}"
        artifact = self.artifact(root)
        if not artifact.is_file():
            return f"WASM-Datei fehlt: {artifact}"
        size = artifact.stat().st_size
        limit = int(recorded * (1 + self.MARGIN))
        if size > limit:
            return f"WASM {size} Bytes über Grenze {limit} (README {recorded} plus 5 %)"
        if self.goal:
            target = self.target(root)
            if target is None:
                return "README nennt keine Zielgröße für den Scroll-Bau"
            if size > target:
                return f"WASM {size} Bytes über Zielgröße {target} des Scroll-Baus"
        return ""


class Catalog:
    MIRI_FLAGS = "-Zmiri-deterministic-floats"

    def __init__(self):
        self.format = Check("format", ["cargo", "fmt", "--check"])
        self.clippy = Check("clippy", ["cargo", "clippy", "--all-targets", "--", "-D", "warnings"])
        self.tests = Check("tests", ["cargo", "test"])
        self.features = FeatureCheck("features", ["cargo", "check", "-p", "ruanim", "--no-default-features"])
        self.miri = Check(
            "miri",
            ["cargo", "+nightly", "miri", "test", "--", "--skip", "order_","--skip", "anime_reference"],
            tools=("nightly", "miri"),
            environment={"MIRIFLAGS": self.MIRI_FLAGS},
            max_age_days=7,
            frozen=True,
            heavy=True,
            on_change=False,
            guarded=True,
            limit=5 * 3600,
        )
        self.miri_web = Check(
            "miri-web",
            ["cargo", "+nightly", "miri", "test", "-p", "ruanim-web"],
            tools=("nightly", "miri"),
            environment={"MIRIFLAGS": self.MIRI_FLAGS},
            max_age_days=7,
            frozen=True,
            heavy=True,
        )
        self.fuzz = FuzzCheck(
            "fuzz",
            ["cargo", "test", "--release", "fuzz_", "--", "--test-threads=4"],
            environment={"RUANIM_FUZZ_ROUNDS": "20", "CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS": "true",
                         "CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS": "true"},
            max_age_days=7,
            frozen=True,
            heavy=True,
            repeats=True,
        )
        self.measure = Check(
            "messung",
            ["cargo", "test", "--release", "--", "--ignored", "messung", "--test-threads=1"],
            frozen=True,
            heavy=True,
        )
        self.wasm_size = SizeCheck(
            "wasm-groesse",
            ["cargo", "build", "--profile", "wasm", "-p", "ruanim-web", "--target", SizeCheck.TARGET],
            heavy=True,
        )
        self.wasm_size_scroll = SizeCheck(
            "wasm-groesse-scroll",
            ["cargo", "build", "--profile", "wasm", "-p", "ruanim-web", "--target", SizeCheck.TARGET,
             "--no-default-features", "--features", "scroll"],
            label=SizeCheck.SCROLL,
            goal=True,
            heavy=True,
        )

    def profile(self, name):
        quick = [self.format, self.clippy, self.tests, self.features]
        if name == "quick":
            return quick, False
        if name == "nightly":
            return quick + [self.miri_web, self.miri, self.fuzz], False
        if name == "full":
            return quick + [self.miri_web, self.miri, self.fuzz, self.measure, self.wasm_size, self.wasm_size_scroll], True
        raise SystemExit(f"Unbekanntes Profil {name}: quick, nightly oder full")


class Runner:
    def __init__(self, root: Path):
        self.paths = Paths(root)
        self.paths.prepare()
        self.inputs = Inputs(root)
        self.tools = Tools()
        self.guard = SafetyGuard(root)
        self.status = Status(self.paths.status)
        self.outcomes = []

    def run(self, profile):
        checks, force = Catalog().profile(profile)
        with Lock(self.paths.lock):
            if self.status.broken:
                force = True
                self.outcomes.append(Outcome("status", "beschädigt", "breiterer Lauf erzwungen"))
            for check in checks:
                self.outcomes.append(self.one(check, force))
        return self.report()

    def one(self, check, force):
        tool_key = self.tools.key(*check.tools)
        if "fehlt" in tool_key:
            return Outcome(check.name, "übersprungen", f"Werkzeug fehlt: {tool_key}")
        digest = self.inputs.digest(tool_key)
        entry = self.status.entry(check.name)
        now = time.time()
        reason = "full erzwingt" if force else check.due(entry, digest, tool_key, now)
        breaches = self.guard.broken() if check.guarded else []
        if breaches and not reason:
            reason = "Wächter: unsafe nicht mehr verboten in " + ", ".join(breaches)
        if not reason:
            return Outcome(check.name, "übernommen", f"gleiche Eingaben {digest}, Erfolg {entry.get('success_iso')}")
        workdir = self.inputs.freeze(self.paths.stands / digest) if check.frozen else self.inputs.root
        environment = dict(os.environ, **check.environment)
        command = ["; ".join(" ".join(step) for step in check.steps())] if isinstance(check, FeatureCheck) else list(check.command)
        seeds = []
        if isinstance(check, FuzzCheck):
            seeds = check.seeds(self.status)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        log = self.paths.logs / f"{check.name}-{stamp}.log"
        started = time.time()
        result = "ok"
        with log.open("w") as sink:
            problem = check.blocker(workdir)
            for seed in [] if problem else seeds or [None]:
                if seed is not None:
                    environment["RUANIM_FUZZ_SEED"] = str(seed)
                    sink.write(f"== Seed {seed}\n")
                    sink.flush()
                for step in check.steps():
                    sink.write(f"== {' '.join(step)}\n")
                    sink.flush()
                    code, stopped = check.execute(step, workdir, environment, sink)
                    if stopped:
                        sink.write(f"\n== {stopped}\n")
                        sink.flush()
                        reason = stopped
                    if code != 0:
                        result = "rot"
                        break
                if result != "ok":
                    break
            if result == "ok" and not problem:
                problem = check.inspect(workdir)
            if problem:
                result = "rot"
                reason = problem
                sink.write(f"== {problem}\n")
        seconds = time.time() - started
        record = dict(entry or {})
        record.update({
            "attempt_at": started,
            "attempt_iso": time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(started)),
            "digest": digest,
            "tools": tool_key,
            "command": " ".join(command),
            "environment": check.environment,
            "seconds": round(seconds, 1),
            "result": result,
            "log": str(log),
            "next_due": "bei Änderung der Eingaben" if not check.max_age_days else
            time.strftime("%Y-%m-%d", time.localtime(started + check.max_age_days * 86400)),
        })
        if result == "ok":
            record["success_at"] = started
            record["success_iso"] = record["attempt_iso"]
        if seeds:
            record["seeds_searched"] = int(record.get("seeds_searched", 0)) + (len(seeds) if result == "ok" else 0)
            if result == "ok":
                self.status.data["fuzz_next_seed"] = seeds[-1] + 1
        self.status.record(check.name, record)
        verdict = "grün" if result == "ok" else "rot"
        detail = reason + (f", Seeds {seeds[0]}–{seeds[-1]}" if seeds else "")
        return Outcome(check.name, verdict, detail, seconds, str(log))

    def report(self):
        lines = ["Prüfung RuAnim " + time.strftime("%Y-%m-%d %H:%M")]
        for outcome in self.outcomes:
            timing = f" {outcome.seconds:.0f} s" if outcome.seconds else ""
            where = f" → {outcome.log}" if outcome.verdict == "rot" else ""
            lines.append(f"- {outcome.name}: {outcome.verdict}{timing} ({outcome.reason}){where}")
            if outcome.verdict == "rot" and outcome.log:
                written = Path(outcome.log).read_text(errors="replace").splitlines()
                failed = [line.strip() for line in written if line.startswith("test ") and line.endswith("FAILED")]
                lines.extend(f"    {line}" for line in failed[:12])
                if "Zeitlimit" in outcome.reason:
                    running = [line.strip() for line in written if line.startswith("test ")
                               and not line.rstrip().endswith(("ok", "FAILED", "ignored"))]
                    lines.extend(f"    hängt bei: {line}" for line in running[-1:])
        text = "\n".join(lines)
        print(text)
        return 1 if any(outcome.verdict == "rot" for outcome in self.outcomes) else 0


class Program:
    @staticmethod
    def main(arguments):
        profile = arguments[1] if len(arguments) > 1 else "quick"
        root = Path(__file__).resolve().parent.parent
        return Runner(root).run(profile)


if __name__ == "__main__":
    sys.exit(Program.main(sys.argv))
