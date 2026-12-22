import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pruefung


class SizeCheckTests(unittest.TestCase):
    REPO = Path(__file__).resolve().parent.parent

    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        (self.root / "ruanim-web").mkdir()
        self.check = pruefung.Catalog().wasm_size
        self.sysroot = self.root / "sysroot"
        (self.sysroot / "lib" / "rustlib" / pruefung.SizeCheck.TARGET).mkdir(parents=True)
        self.readme(1000)
        self.environment = mock.patch.dict(os.environ, {}, clear=False)
        self.environment.start()
        os.environ.pop("CARGO_TARGET_DIR", None)

    def tearDown(self):
        self.environment.stop()
        self.folder.cleanup()

    def readme(self, size):
        text = f"Module size: 9,999 bytes (10.0 KB) with `--release`, {size:,} bytes (1.0 KB) with `--profile wasm`.\n"
        (self.root / pruefung.SizeCheck.README).write_text(text)

    def artifact(self, size):
        path = self.root / "target" / pruefung.SizeCheck.ARTIFACT
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\0" * size)

    def sysroot_is(self, path):
        return mock.patch.object(pruefung.Tools, "ask", return_value=str(path))

    def test_only_full_builds_the_wasm_module(self):
        catalog = pruefung.Catalog()
        self.assertIn(catalog.wasm_size, catalog.profile("full")[0])
        self.assertNotIn(catalog.wasm_size, catalog.profile("quick")[0])
        self.assertNotIn(catalog.wasm_size, catalog.profile("nightly")[0])
        self.assertEqual(
            self.check.command,
            ["cargo", "build", "--profile", "wasm", "-p", "ruanim-web", "--target", "wasm32-unknown-unknown"],
        )

    def test_the_readme_of_the_project_names_the_after_size(self):
        self.assertIsNotNone(self.check.recorded(self.REPO))

    def test_reads_the_wasm_size_not_the_release_size(self):
        self.assertEqual(self.check.recorded(self.root), 1000)

    def test_reads_the_size_from_the_readme_of_ruanim_web_only(self):
        self.assertEqual(pruefung.SizeCheck.README, Path("ruanim-web") / "README.md")
        (self.root / "README.md").write_text("2,000 bytes (2.0 KB) with `--profile wasm`.\n")
        self.assertEqual(self.check.recorded(self.root), 1000)
        (self.root / pruefung.SizeCheck.README).unlink()
        self.assertIsNone(self.check.recorded(self.root))

    def test_the_main_readme_of_the_project_names_no_module_size(self):
        text = (self.REPO / "README.md").read_text()
        self.assertNotIn("bytes (", text)

    def test_a_module_within_five_percent_passes(self):
        self.artifact(1050)
        self.assertEqual(self.check.inspect(self.root), "")

    def test_a_module_over_five_percent_fails(self):
        self.artifact(1051)
        self.assertIn("über Grenze 1050", self.check.inspect(self.root))

    def test_a_missing_module_fails(self):
        self.assertIn("WASM-Datei fehlt", self.check.inspect(self.root))

    def test_a_readme_without_size_fails(self):
        (self.root / pruefung.SizeCheck.README).write_text("no size here\n")
        self.artifact(10)
        self.assertIn("README nennt keine Größe", self.check.inspect(self.root))
        with self.sysroot_is(self.sysroot):
            self.assertIn("README nennt keine Größe", self.check.blocker(self.root))

    def test_the_cargo_target_dir_is_honoured(self):
        os.environ["CARGO_TARGET_DIR"] = str(self.root / "elsewhere")
        self.assertEqual(self.check.artifact(self.root), self.root / "elsewhere" / pruefung.SizeCheck.ARTIFACT)

    def test_an_installed_target_does_not_block(self):
        with self.sysroot_is(self.sysroot):
            self.assertEqual(self.check.blocker(self.root), "")

    def test_a_missing_target_blocks(self):
        with self.sysroot_is(self.root / "bare"):
            self.assertIn("wasm32-unknown-unknown fehlt", self.check.blocker(self.root))

    def test_a_missing_target_is_red_not_skipped(self):
        with mock.patch.object(pruefung.Tools, "ask", return_value="rustc 1.0"):
            runner = pruefung.Runner(self.root)
        with self.sysroot_is(self.root / "bare"), mock.patch.object(pruefung.Check, "execute") as run:
            outcome = runner.one(self.check, True)
        run.assert_not_called()
        self.assertEqual(outcome.verdict, "rot")
        self.assertIn("wasm32-unknown-unknown fehlt", outcome.reason)
        self.assertEqual(runner.status.entry("wasm-groesse")["result"], "rot")

    def test_a_large_module_after_a_good_build_is_red(self):
        self.artifact(2000)
        with mock.patch.object(pruefung.Tools, "ask", return_value="rustc 1.0"):
            runner = pruefung.Runner(self.root)
        with self.sysroot_is(self.sysroot), mock.patch.object(pruefung.Check, "execute", return_value=(0, "")):
            outcome = runner.one(self.check, True)
        self.assertEqual(outcome.verdict, "rot")
        self.assertIn("über Grenze", outcome.reason)

    def test_a_fitting_module_after_a_good_build_is_green(self):
        self.artifact(900)
        with mock.patch.object(pruefung.Tools, "ask", return_value="rustc 1.0"):
            runner = pruefung.Runner(self.root)
        with self.sysroot_is(self.sysroot), mock.patch.object(pruefung.Check, "execute", return_value=(0, "")):
            outcome = runner.one(self.check, True)
        self.assertEqual(outcome.verdict, "grün")


class ScrollSizeCheckTests(unittest.TestCase):
    REPO = Path(__file__).resolve().parent.parent

    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        (self.root / "ruanim-web").mkdir()
        self.catalog = pruefung.Catalog()
        self.check = self.catalog.wasm_size_scroll
        self.environment = mock.patch.dict(os.environ, {}, clear=False)
        self.environment.start()
        os.environ.pop("CARGO_TARGET_DIR", None)
        self.readme(1000, 1100)

    def tearDown(self):
        self.environment.stop()
        self.folder.cleanup()

    def readme(self, size, goal):
        text = (
            "Module size: 9,999 bytes (10.0 KB) with `--profile wasm`, "
            f"{size:,} bytes (1.0 KB) with `--profile wasm --no-default-features --features scroll`.\n"
            f"The target size of the scroll build is at most {goal:,} bytes.\n"
        )
        (self.root / pruefung.SizeCheck.README).write_text(text)

    def artifact(self, size):
        path = self.root / "target" / pruefung.SizeCheck.ARTIFACT
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"\0" * size)

    def test_only_full_builds_the_scroll_module_with_scroll_only(self):
        self.assertIn(self.check, self.catalog.profile("full")[0])
        self.assertNotIn(self.check, self.catalog.profile("quick")[0])
        self.assertEqual(self.check.command[-3:], ["--no-default-features", "--features", "scroll"])

    def test_the_readme_of_the_project_names_both_sizes_and_the_target(self):
        self.assertIsNotNone(self.check.recorded(self.REPO))
        self.assertIsNotNone(self.check.target(self.REPO))
        self.assertIsNotNone(self.catalog.wasm_size.recorded(self.REPO))
        self.assertGreater(self.catalog.wasm_size.recorded(self.REPO), self.check.recorded(self.REPO))

    def test_each_check_reads_its_own_number(self):
        self.assertEqual(self.check.recorded(self.root), 1000)
        self.assertEqual(self.catalog.wasm_size.recorded(self.root), 9999)

    def test_a_scroll_module_within_limit_and_target_passes(self):
        self.artifact(1050)
        self.assertEqual(self.check.inspect(self.root), "")

    def test_a_scroll_module_over_five_percent_fails(self):
        self.artifact(1051)
        self.assertIn("über Grenze 1050", self.check.inspect(self.root))

    def test_a_scroll_module_over_the_target_fails(self):
        self.readme(1000, 1040)
        self.artifact(1050)
        self.assertIn("über Zielgröße 1040", self.check.inspect(self.root))

    def test_a_readme_without_target_fails(self):
        text = (self.root / pruefung.SizeCheck.README).read_text().splitlines()[0] + "\n"
        (self.root / pruefung.SizeCheck.README).write_text(text)
        self.artifact(10)
        self.assertIn("Zielgröße", self.check.inspect(self.root))


class LockTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.path = Path(self.folder.name) / "lauf.lock"

    def tearDown(self):
        self.folder.cleanup()

    def test_a_lock_of_a_dead_process_is_taken_over(self):
        self.path.write_text("2147483646 2026-12-09 10:28:45")
        with pruefung.Lock(self.path):
            self.assertEqual(self.path.read_text().split()[0], str(os.getpid()))
        self.assertFalse(self.path.exists())

    def test_a_lock_without_readable_owner_is_taken_over(self):
        self.path.write_text("")
        with pruefung.Lock(self.path):
            self.assertTrue(self.path.exists())
        self.assertFalse(self.path.exists())

    def test_a_lock_of_a_live_process_stays(self):
        self.path.write_text(f"{os.getpid()} 2026-12-09 10:28:45")
        with self.assertRaises(SystemExit):
            with pruefung.Lock(self.path):
                pass
        self.assertTrue(self.path.exists())



class StallTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        self.mark = self.root / "child.pid"

    def tearDown(self):
        self.folder.cleanup()

    def hanging(self, limit):
        script = (f"import os,subprocess,sys,time;"
                  f"c=subprocess.Popen([sys.executable,'-c','import time;time.sleep(60)']);"
                  f"open({str(self.mark)!r},'w').write(str(c.pid));"
                  f"print('test tween::tests::slow ... ',end='',flush=True);time.sleep(60)")
        return pruefung.Check("haengt", [sys.executable, "-c", script], limit=limit)

    def alive(self, pid):
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    def test_a_hanging_step_is_red_names_its_test_and_leaves_no_child(self):
        with mock.patch.object(pruefung.Tools, "ask", return_value="rustc 1.0"):
            runner = pruefung.Runner(self.root)
        outcome = runner.one(self.hanging(2), True)
        self.assertEqual(outcome.verdict, "rot")
        self.assertIn("Zeitlimit", outcome.reason)
        self.assertEqual(runner.status.entry("haengt")["result"], "rot")
        runner.outcomes.append(outcome)
        with mock.patch("builtins.print") as shown:
            self.assertEqual(runner.report(), 1)
        self.assertIn("hängt bei: test tween::tests::slow ...", shown.call_args[0][0])
        child = int(self.mark.read_text())
        for _ in range(50):
            if not self.alive(child):
                break
            time.sleep(0.1)
        self.assertFalse(self.alive(child))

    def test_a_step_within_its_limit_is_green(self):
        with mock.patch.object(pruefung.Tools, "ask", return_value="rustc 1.0"):
            runner = pruefung.Runner(self.root)
        check = pruefung.Check("kurz", [sys.executable, "-c", "print('ok')"], limit=30)
        self.assertEqual(runner.one(check, True).verdict, "grün")

    def test_miri_has_a_limit_below_the_werft_run(self):
        self.assertLess(pruefung.Catalog().miri.limit, 6 * 3600)

if __name__ == "__main__":
    unittest.main()
