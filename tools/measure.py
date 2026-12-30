#!/usr/bin/env python3
"""Measures the editor from outside, through a pseudo-terminal.

Usage: cargo build --release && python3 tools/measure.py [WORK_FOLDER [PART]]

The parts are: start, small, large, line, jump, search, workspace. Without one, all of them run.

Terminal delay is not included: times end when the program writes its output.
"""

import fcntl
import os
import pty
import random
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRAM = os.path.join(ROOT, "target/release/yoke")
MB = 1_000_000


class Session:
    """The program, running in a 120 by 40 terminal."""

    def __init__(self, path):
        self.start = time.perf_counter()
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
            os.environ["TERM"] = "xterm-256color"
            # Not the user's own settings, recovery copies or clipboard.
            for name in ["HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME"]:
                os.environ[name] = os.path.join(os.path.dirname(path), "home")
            os.environ["SSH_TTY"] = "measure"
            os.environ.pop("TMUX", None)
            os.execv(PROGRAM, [PROGRAM, path])
        self.output = b""
        # Letters that were on screen already are not sent again.
        self.read_until(os.path.basename(path)[-8:].encode(), 60)
        self.started = time.perf_counter() - self.start

    def read(self, timeout):
        if not select.select([self.fd], [], [], timeout)[0]:
            return b""
        try:
            data = os.read(self.fd, 1 << 16)
        except OSError:
            data = b""
        self.output += data
        return data

    def read_until(self, text, timeout):
        end = time.perf_counter() + timeout
        while text not in self.output:
            left = end - time.perf_counter()
            if left <= 0:
                raise TimeoutError(f"no {text!r} in {self.output[-300:]!r}")
            self.read(left)

    def settle(self, quiet, timeout=60):
        """Waits until the program has been idle, not just silent."""
        end = time.perf_counter() + timeout
        busy = self.cpu()
        while time.perf_counter() < end:
            wrote = self.read(quiet)
            now = self.cpu()
            if not wrote and now == busy:
                return
            busy = now
        raise TimeoutError("still busy")

    def send(self, data):
        os.write(self.fd, data)

    def cpu(self):
        with open(f"/proc/{self.pid}/stat") as f:
            fields = f.read().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    def memory(self, field="VmRSS"):
        with open(f"/proc/{self.pid}/status") as f:
            line = next(l for l in f if l.startswith(field))
        return int(line.split()[1]) * 1024 / MB

    def close(self):
        """Quits, and checks that the terminal was given back."""
        self.output = b""
        self.send(b"\x11")
        while b"\x1b[?1049l" not in self.output and b"Discard" not in self.output:
            assert self.read(10), "did not quit"
        if b"Discard" in self.output:
            self.send(b"d")
        while self.read(10):
            pass
        _, status = os.waitpid(self.pid, 0)
        os.close(self.fd)
        assert status == 0, f"exit status {status}"
        assert b"\x1b[?1049l" in self.output, "left the alternate screen on"

    def kill(self):
        os.kill(self.pid, signal.SIGKILL)
        os.waitpid(self.pid, 0)
        os.close(self.fd)


def latencies(session, keys):
    times = []
    for key in keys:
        while session.read(0.02):
            pass
        start = time.perf_counter()
        session.send(key)
        if not session.read(5):
            raise TimeoutError(f"no answer to {key!r}")
        times.append((time.perf_counter() - start) * 1000)
    times.sort()
    return times[len(times) // 2], times[int(len(times) * 0.95)], times[-1]


def show(name, value):
    print(f"{name:<52}{value}", flush=True)


def files(folder):
    """Creates the test files, unless an earlier run already has."""
    sources = []
    for base, _, names in sorted(os.walk(os.path.join(ROOT, "crates"))):
        sources += [os.path.join(base, n) for n in sorted(names) if n.endswith(".rs")]
    source = "".join(open(s, encoding="utf-8").read() for s in sources)
    log = "".join(f"2026-12-27 12:00:{i % 60:02} item {i} naïve ünïcode text\n" for i in range(20_000))
    item = '{"id": 12345, "name": "some name", "tags": ["a", "b"], "ok": true}'
    made = {
        "small.rs": lambda: source[:20_000],
        "10mb.rs": lambda: repeat(source, 10 * MB),
        "100mb.txt": lambda: repeat(log, 100 * MB),
        "100mb.rs": lambda: repeat(source, 100 * MB),
        "10mb-line.json": lambda: "[" + ",".join([item] * (10 * MB // (len(item) + 1))) + "]",
    }
    paths = {}
    for name, make in made.items():
        paths[name] = os.path.join(folder, name)
        if not os.path.exists(paths[name]):
            with open(paths[name], "w", encoding="utf-8") as f:
                f.write(make())
        with open(paths[name], "rb") as f:  # Put it in the disk cache.
            while f.read(1 << 20):
                pass
    return paths


def workspace_files(folder):
    """10,000 source files totalling 100 MB, in 100 folders."""
    workspace = os.path.join(folder, "workspace")
    if not os.path.exists(workspace):
        with open(os.path.join(folder, "10mb.rs"), "rb") as f:
            source = f.read()
        for i in range(10_000):
            sub = os.path.join(workspace, f"folder{i % 100}")
            os.makedirs(sub, exist_ok=True)
            start = i * 7_919 % (len(source) - 20_000)
            # Whole lines, and sizes from 1 to 19 KB.
            piece = source[start : start + 1_000 + i % 19 * 1_000]
            with open(os.path.join(sub, f"file{i}.rs"), "wb") as f:
                f.write(piece[piece.find(b"\n") + 1 : piece.rfind(b"\n") + 1])
    for base, _, names in os.walk(workspace):  # Put them in the disk cache.
        for name in names:
            with open(os.path.join(base, name), "rb") as f:
                f.read()
    return workspace


def repeat(text, size):
    return text * (size // len(text.encode()) + 1)


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(prefix="yoke-")
    os.makedirs(folder, exist_ok=True)
    paths = files(folder)
    part = sys.argv[2] if len(sys.argv) > 2 else None
    wanted = lambda name: part in (None, name)
    show("program size", f"{os.path.getsize(PROGRAM) / MB:.1f} MB")

    for name, runs in [("small.rs", 20), ("10mb.rs", 5), ("100mb.txt", 3)]:
        if not wanted("start"):
            break
        times = []
        for _ in range(runs):
            s = Session(paths[name])
            times.append(s.started * 1000)
            s.close()
        times.sort()
        show(f"start to first screen, {name}", f"median {times[runs // 2]:.0f} ms, worst {times[-1]:.0f} ms")

    rng = random.Random(1)
    typing = [bytes([rng.choice(b"abcdefgh (){}\"/\r")]) for _ in range(150)]
    moving = [rng.choice([b"\x1b[A", b"\x1b[B", b"\x1b[6~", b"\x1b[5~", b"\x1b[1;5C"]) for _ in range(100)]
    names = ["small.rs", "10mb.rs"] if wanted("small") else []
    names += ["100mb.txt"] if wanted("large") else []
    names += ["10mb-line.json"] if wanted("line") else []
    for name in names:
        s = Session(paths[name])
        first = s.memory()
        s.settle(0.3)
        ready = time.perf_counter() - s.start - 0.3
        show(f"idle after opening, {name}", f"{ready:.1f} s")
        show(f"memory, {name}", f"{first:.0f} MB at first screen, {s.memory():.0f} MB idle, {s.memory('VmHWM'):.0f} MB peak")
        s.send(b"\x1b[6~" * 30 + b"\x1b[1;5C" * 200)
        s.settle(0.3)
        for label, keys in [("typing", typing), ("moving", moving)]:
            if label == "moving" and name.endswith(".json"):
                keys = [b"\x1b[C", b"\x1b[D", b"\x1b[1;5C", b"\x1b[F", b"\x1b[H"] * 10
            middle, p95, worst = latencies(s, keys)
            show(f"{label}, {name}", f"median {middle:.1f} ms, 95% {p95:.1f} ms, worst {worst:.1f} ms")
        s.settle(0.3)
        before = s.cpu()
        time.sleep(2)
        show(f"processor when idle, {name}", f"{(s.cpu() - before) / 2:.1%}")
        s.close()

    for name in ["10mb.rs", "100mb.rs"] if wanted("jump") else []:
        s = Session(paths[name])
        s.settle(0.2)
        start = time.perf_counter()
        s.send(b"\x1b[1;5F")
        s.settle(0.2)
        show(f"jump to the end, coloured, {name}", f"{(time.perf_counter() - start - 0.2) * 1000:.0f} ms, {s.memory():.0f} MB")
        s.send(b"\x1b[1;5H/*")
        start = time.perf_counter()
        s.send(b"\x1b[1;5F")
        s.settle(0.2)
        show(f"same, after opening a comment at the top, {name}", f"{(time.perf_counter() - start - 0.2) * 1000:.0f} ms")
        s.close()

    for pattern in ["item 77777 ", r"item \d+7 na.ve", "[a-z]+"] if wanted("search") else []:
        out = subprocess.run([PROGRAM, "--search", pattern, paths["100mb.txt"]], capture_output=True, text=True, check=True)
        show(f"search 100mb.txt for {pattern!r}", out.stdout.splitlines()[1])

    if wanted("workspace"):
        workspace = workspace_files(folder)
        for pattern in ["fn draw_row", r"\w+_row\(", "zzz_not_there"]:
            times = []
            for _ in range(10):
                out = subprocess.run([PROGRAM, "--search", pattern, workspace], capture_output=True, text=True, check=True)
                times.append(out.stdout.strip().removeprefix("search: "))
            show(f"search 10,000 files for {pattern!r}", f"{times[0]}; all: {[t.split(',')[0] for t in times]}")
    show("test files", folder)


if __name__ == "__main__":
    main()
