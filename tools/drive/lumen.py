import array
import os
import shutil
import socket
import subprocess
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
IMAGE = os.path.join(ROOT, "target", "lumen", "lumen-bios.img")
FAILURES = ("stale pixel", "PANIC", "FAULT", "DIVIDE ERROR", "INVALID OPCODE")
MOUSE_REACH = 100
MEMORY_BYTES = 4 * 1024 * 1024
GERMAN_KEYS = {"y": "z", "z": "y"}
WRITTEN = {" ": "spc", "\n": "ret", ".": "dot", ",": "comma", "-": "minus", "!": "shift-1", "?": "shift-slash", ":": "shift-semicolon"}
GERMAN_WRITTEN = {
    **WRITTEN,
    "-": "slash", "?": "shift-minus", ":": "shift-dot", "ß": "minus", "ü": "bracket_left", "ö": "semicolon", "ä": "apostrophe",
    "Ü": "shift-bracket_left", "Ö": "shift-semicolon", "Ä": "shift-apostrophe", "€": "alt_r-e", "@": "alt_r-l",
}


def build(self_test=True):
    env = dict(os.environ, LUMEN_BUILD_ONLY="1")
    env.pop("LUMEN_VERIFY", None)
    if self_test:
        env["LUMEN_VERIFY"] = "1"
    subprocess.run(["cargo", "run", "--quiet"], cwd=ROOT, env=env, check=True)


def memory_disk(path):
    if not path:
        return []
    if not os.path.exists(path):
        with open(path, "wb") as disk:
            disk.truncate(MEMORY_BYTES)
    return [
        "-drive", f"if=none,id=memory,format=raw,file={path}",
        "-device", "ide-hd,drive=memory,bus=ide.0,unit=1,serial=LUMEN-MEMORY,werror=report",
    ]


class Lumen:
    def __init__(self, shots=None, clock="localtime", recording=None, memory=None):
        self.shots = shots
        self.recording = recording
        self.cursor = None
        self.german = False
        self.trail = []
        self.room = tempfile.mkdtemp(prefix="lumen-", dir="/tmp")
        self.log_path = os.path.join(self.room, "serial.log")
        monitor = os.path.join(self.room, "monitor.sock")
        self.log = open(self.log_path, "wb")
        self.qemu = subprocess.Popen(
            [
                "qemu-system-x86_64",
                "-drive", f"format=raw,file={IMAGE},snapshot=on",
                "-m", "512M",
                "-serial", "stdio",
                "-display", "none",
                "-rtc", f"base={clock}",
                "-no-reboot",
                "-nic", "none",
                "-audiodev", f"wav,id=speaker,path={recording}" if recording else "none,id=speaker",
                "-device", "AC97,audiodev=speaker",
                "-monitor", f"unix:{monitor},server,nowait",
                *memory_disk(memory),
            ],
            stdin=subprocess.DEVNULL,
            stdout=self.log,
            stderr=subprocess.STDOUT,
        )
        self.wait_for(lambda: os.path.exists(monitor), 10)
        self.monitor = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.monitor.settimeout(3)
        self.monitor.connect(monitor)
        self._reply()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        try:
            self.command("quit")
            self.qemu.wait(5)
        except (OSError, subprocess.TimeoutExpired):
            self.qemu.kill()
            self.qemu.wait()
        self.monitor.close()
        self.log.close()
        shutil.rmtree(self.room)

    def wait_for(self, ready, seconds):
        end = time.time() + seconds
        while time.time() < end and self.qemu.poll() is None:
            if ready():
                return
            time.sleep(0.05)
        raise RuntimeError("Lumen never got there:\n" + self.serial())

    def _reply(self):
        data = b""
        while b"(qemu)" not in data:
            try:
                chunk = self.monitor.recv(65536)
            except socket.timeout:
                break
            if not chunk:
                break
            data += chunk

    def command(self, line):
        self.monitor.sendall(line.encode() + b"\n")
        self._reply()

    def serial(self):
        with open(self.log_path, errors="replace") as log:
            return log.read()

    def failures(self):
        return [line for line in self.serial().splitlines() if any(mark in line for mark in FAILURES)]

    def boot(self):
        self.wait_for(lambda: "[shell] awake" in self.serial(), 60)
        self.german = "keyboard layout de" in self.serial()
        time.sleep(0.8)

    def unlock(self):
        self.key("spc", rest=1.6)

    def key(self, name, rest=0.0):
        if self.german:
            name = "-".join(GERMAN_KEYS.get(part, part) for part in name.split("-"))
        self.command(f"sendkey {name} 30")
        time.sleep(rest)

    def write(self, text, pause=0.03):
        written = GERMAN_WRITTEN if self.german else WRITTEN
        for letter in text:
            name = written.get(letter) or (f"shift-{letter.lower()}" if letter.isupper() else letter)
            self.key(name, rest=pause)

    def move(self, x, y, steps=1, pause=0.02, rest=0.3):
        if self.cursor is None:
            for _ in range(16):
                self.command("mouse_move -120 -120")
            time.sleep(0.4)
            self.cursor = (0, 0)
        start = self.cursor
        for step in range(1, steps + 1):
            self._reach(
                round(start[0] + (x - start[0]) * step / steps),
                round(start[1] + (y - start[1]) * step / steps),
            )
            if steps > 1:
                time.sleep(pause)
        time.sleep(rest)

    def _reach(self, x, y):
        while self.cursor != (x, y):
            dx = max(-MOUSE_REACH, min(MOUSE_REACH, x - self.cursor[0]))
            dy = max(-MOUSE_REACH, min(MOUSE_REACH, y - self.cursor[1]))
            self.command(f"mouse_move {dx} {dy}")
            self.cursor = (self.cursor[0] + dx, self.cursor[1] + dy)

    def press(self):
        self.command("mouse_button 1")
        time.sleep(0.06)

    def release(self, rest=0.0):
        self.command("mouse_button 0")
        time.sleep(rest)

    def click(self, rest=0.0):
        self.press()
        self.release(rest)

    def wheel(self, clicks, rest=0.0):
        self.command(f"mouse_move 0 0 {clicks}")
        time.sleep(rest)

    def shot(self, name):
        return self.picture(os.path.join(self.shots or self.room, f"{name}.ppm"))

    def picture(self, path):
        self.command(f"screendump {path}")
        with open(path, "rb") as picture:
            return picture.read()

    def recorded(self):
        return os.path.getsize(self.recording) // 4 * 4

    def loudest_since(self, start):
        with open(self.recording, "rb") as sound:
            sound.seek(start)
            data = sound.read()
        return max(map(abs, array.array("h", data[: len(data) // 2 * 2])), default=0)

    def is_running(self):
        return self.qemu.poll() is None

    def is_moving(self):
        self.move(80, 600)
        path = os.path.join(self.room, "alive.ppm")
        before = self.picture(path)
        self.move(1200, 600)
        return before != self.picture(path)
