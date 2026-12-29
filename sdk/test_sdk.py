"""Run local NOVA example tests. These commands never connect to the running NOVA."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

from pack import load_manifest, package
from python.bookmark.main import Bookmark

BASE = Path(__file__).resolve().parent
NATIVE = None
TRACK = {"type": "state", "track": "Окно", "artist": "Ветер", "playing": True, "duration": 180,
         "position": 61, "volume": 65, "time": "03:14:15", "game": "", "visible": True}


def run(cmd, key, kind, data, events, wait=0):
    init = {"type": "init", "api": 1, "id": key, "kind": kind}
    env = dict(os.environ, NOVA_MOD_DATA=str(data))
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env=env, cwd=data, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)) as p:
        try:
            for event in [init, *events]:
                p.stdin.write(json.dumps(event, ensure_ascii=False).encode("utf-8") + b"\n")
            p.stdin.flush()
            if wait:
                time.sleep(wait)
            out, err = p.communicate(timeout=8)
        except BaseException:
            p.kill()
            p.communicate()
            raise
    if p.returncode != 0:
        raise AssertionError(f"{key} exited with {p.returncode}: {err.decode('utf-8', errors='replace')}")
    msgs = [json.loads(line) for line in out.splitlines()]
    if not msgs or msgs[0].get("type") != "ready":
        raise AssertionError("First reply must be ready")
    for msg in msgs:
        if msg.get("type") == "view":
            if msg.get("layout") == "external":
                if kind != "shell":
                    raise AssertionError("Only shell mods may use an external layout")
            elif not 1 <= len(msg["rows"]) <= 12:
                raise AssertionError("Invalid number of rows")
    return msgs


class SDK(unittest.TestCase):
    def test_template_files(self):
        for example in ["bookmark", "orbit"]:
            manifest = BASE / "python" / example / "manifest.json"
            meta, paths = load_manifest(manifest)
            first = package(meta, paths)
            self.assertEqual(hashlib.sha256(first).digest(), hashlib.sha256(package(meta, paths)).digest())
            self.assertEqual(set(json.loads(first)["files"]), {"main.py"})

    def test_invalid_manifest(self):
        meta, paths = load_manifest(BASE / "python/bookmark/manifest.json")
        for change in [{"id": "nul"}, {"id": "two--words"}, {"api": 2}, {"api": True},
                       {"entry": "../main.py"}, {"kind": "invalid"}, {"author": " \n"}]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                package({**meta, **change}, paths)
        for name in ["AUX.py", "MAIN.py", "asset/../token.txt", "a:b", "main.py/file", ".env"]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                package(meta, {**paths, name: paths["main.py"]})

    def test_zero_position_and_changed_track(self):
        mod = Bookmark()
        mod.handle({**TRACK, "position": 0})
        mod.handle({"type": "click", "key": "mark"})
        mod.handle(TRACK)
        click = {"type": "click", "key": "jump"}
        self.assertEqual(mod.handle(click), {"type": "command", "name": "seek", "value": 0})
        mod.handle({**TRACK, "artist": "Другой"})
        self.assertIsNone(mod.handle(click))
        mod.handle({**TRACK, "duration": 0})
        self.assertIsNone(mod.handle({"type": "click", "key": "mark"}))

    def test_python_handshake_and_heartbeat(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = run([sys.executable, "-E", "-B", "-u", "-X", "utf8",
                          str(BASE / "python/bookmark/main.py")], "bookmark", "widget", tmp,
                         [TRACK, {"type": "click", "key": "mark"}, {"type": "click", "key": "jump"}], wait=3.8)
            self.assertIn({"type": "command", "name": "seek", "value": 61}, result)
            self.assertIn({"type": "ping"}, result)

    def test_optional_window_without_showing_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = run([sys.executable, "-E", "-B", "-u", "-X", "utf8",
                          str(BASE / "python/orbit/main.py")], "orbit", "service", tmp,
                         [{**TRACK, "visible": False}])
            self.assertFalse(any(msg["type"] == "command" for msg in result))

    def test_external_shell_handshake(self):
        meta, files = load_manifest(BASE / "python/orbit/shell.json")
        self.assertEqual(json.loads(package(meta, files))["kind"], "shell")
        with tempfile.TemporaryDirectory() as tmp:
            result = run([sys.executable, "-E", "-B", "-u", "-X", "utf8",
                          str(BASE / "python/orbit/main.py")], "orbit-shell", "shell", tmp,
                         [{**TRACK, "visible": False}])
            self.assertEqual(result[1], {"type": "view", "layout": "external"})
            self.assertFalse(any(msg["type"] == "command" for msg in result))

    def test_native(self):
        if NATIVE is None:
            self.skipTest("Supply --native PATH to test your own nova-examples.exe")
        with tempfile.TemporaryDirectory() as tmp:
            def test(key, kind, *events):
                return run([str(NATIVE)], key, kind, tmp, events)
            player = test("pulse", "player", TRACK, {"type": "click", "key": "seek", "value": 25})
            self.assertEqual(player[-1], {"type": "command", "name": "seek", "value": 45})
            event = {"type": "game.ended", "session": "session-test", "seconds": 3765, "game": "Summit"}
            recap = test("recap", "service", event, event)
            self.assertEqual([m["type"] for m in recap], ["ready", "notify", "publish"])
            forward = {**recap[-1], "from": "recap", "type": "event"}
            shell = test("atelier", "shell", TRACK, forward, {"type": "click", "key": "tab"})
            self.assertIn("Summit", shell[-1]["rows"][1]["text"])
            test("series", "widget", {"type": "click", "key": "plus"}, {"type": "click", "key": "plus"})
            series = test("series", "widget")
            self.assertEqual(series[-1]["rows"][0]["text"], "2 из 10")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path, help="Own build of nova-examples.exe")
    args = parser.parse_args()
    if args.native:
        NATIVE = args.native.resolve(strict=True)
    unittest.main(argv=[sys.argv[0]], verbosity=2)
