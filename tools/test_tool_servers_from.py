"""Tries tools/tool-servers-from, with a stand-in for ssh that stays on this machine."""

import json
import os
import signal
import stat
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

PROGRAM = Path(__file__).with_name("tool-servers-from")
SSH = """#!/bin/sh
echo "$@" >> "$TRIAL/asked"
case "$*" in
*" -O "*) exit 0 ;;
esac
echo $$ > "$TRIAL/pid"
for last; do :; done
XDG_RUNTIME_DIR="$TRIAL/there" exec sh -c "$last"
"""


class Bridge(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.trial = Path(folder.name)
        for name in ("here", "there", "there/tool-servers", "bin"):
            (self.trial / name).mkdir(mode=0o700)
        ssh = self.trial / "bin/ssh"
        ssh.write_text(SSH)
        ssh.chmod(0o755)
        self.here = self.trial / "here/tool-servers"
        self.there = self.trial / "there/tool-servers"

    def begin(self, *names):
        environment = {
            "PATH": f"{self.trial}/bin:/usr/bin:/bin",
            "TRIAL": str(self.trial),
            "XDG_RUNTIME_DIR": str(self.trial / "here"),
        }
        command = ["python3", "-I", PROGRAM, "me@other.test", *names]
        bridge = subprocess.Popen(command, env=environment, stdout=subprocess.PIPE, text=True)
        self.addCleanup(bridge.stdout.close)
        self.addCleanup(bridge.wait)
        self.addCleanup(bridge.terminate)
        return bridge

    def serve(self, name="a-server", port=17391, **more):
        # Linux gives ports from 32768 on to any connection, so one of these could be in use.
        value = {"interface": 1, "name": name, "address": f"http://127.0.0.1:{port}"}
        made = self.there / f".{name}"
        made.write_text(json.dumps(value | {"secret": "invented"} | more))
        made.replace(self.there / f"{name}.json")

    def wait(self, what):
        for _ in range(150):
            if what():
                return
            time.sleep(0.1)
        self.fail("it did not happen")

    def port(self, name="a-server"):
        try:
            return json.loads((self.here / f"{name}.json").read_text())["address"][17:]
        except OSError:
            return None

    def test_a_server_comes_changes_and_goes(self):
        self.serve()
        bridge = self.begin("a-server")
        self.wait(self.port)
        file = self.here / "a-server.json"
        value = json.loads(file.read_text())
        self.assertEqual((value["machine"], value["secret"]), ("other.test", "invented"))
        self.assertEqual(stat.S_IMODE(file.stat().st_mode), 0o600)
        asked = (self.trial / "asked").read_text()
        self.assertIn("-O forward -L 127.0.0.1:17391:127.0.0.1:17391 me@other.test", asked)
        self.serve(port=17392)
        self.wait(lambda: self.port() == "17392")
        (self.there / "a-server.json").unlink()
        self.wait(lambda: not file.exists())
        self.serve()
        self.wait(self.port)
        bridge.terminate()
        self.assertEqual(bridge.wait(10), 0)
        self.assertEqual(os.listdir(self.here), [])

    def test_a_lost_connection_is_made_again(self):
        self.serve()
        self.begin("a-server")
        self.wait(self.port)
        first = (self.trial / "pid").read_text()
        os.kill(int(first), signal.SIGKILL)
        self.wait(lambda: not self.port())
        self.wait(self.port)
        self.assertNotEqual((self.trial / "pid").read_text(), first)

    def test_a_server_of_this_machine_stays(self):
        self.here.mkdir(mode=0o700)
        own = self.here / "a-server.json"
        own.write_text("mine")
        self.serve()
        self.serve("b-server", 17393)
        bridge = self.begin("a-server", "b-server")
        self.wait(lambda: self.port("b-server"))
        bridge.terminate()
        bridge.wait(10)
        self.assertEqual(own.read_text(), "mine")
        self.assertEqual(os.listdir(self.here), ["a-server.json"])

    def test_only_what_a_server_writes_is_taken(self):
        self.serve("a-server", address="http://192.0.2.1:17391")
        self.serve("b-server", address="http://127.0.0.1:22")
        (self.there / "c-server.json").write_text("{}")
        self.serve("z-server", 17394)
        self.begin("a-server", "b-server", "c-server", "z-server")
        self.wait(lambda: self.port("z-server"))
        self.assertEqual(os.listdir(self.here), ["z-server.json"])

    def test_wrong_arguments_start_nothing(self):
        for arguments in ([], ["-oProxyCommand=x", "a"], ["other.test"], ["other.test", "a;b"]):
            done = subprocess.run(["python3", "-I", PROGRAM, *arguments], capture_output=True)
            self.assertNotEqual(done.returncode, 0)
        self.assertFalse((self.trial / "asked").exists())


if __name__ == "__main__":
    unittest.main()
