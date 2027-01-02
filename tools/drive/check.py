import argparse
import math
import os
import random
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

from lumen import Lumen, build

APPS = ["1", "2", "3", "4", "5", "6", "7", "8"]
ARROWS = ["left", "right", "up", "down"]
CHORDS = (
    [f"{mods}-{arrow}" for mods in ("alt", "alt-shift", "ctrl-alt", "ctrl-shift") for arrow in ARROWS]
    + [f"alt-{key}" for key in ("b", "c", "d", "e", "f", "g", "h", "r", "s", "t", "u", "x", "ret")]
    + [f"alt-shift-{key}" for key in ("b", "c", "h", "m", "r", "v", "ret")]
    + ["ctrl-w", "ctrl-m", "ctrl-shift-m", "ctrl-alt-m", "ctrl-alt-w", "ctrl-shift-w", "ctrl-l", "tab", "shift-tab", "esc"]
    + ["ctrl-left", "ctrl-right", "alt-spc", "alt-tab"] + [f"{mods}-{space}" for mods in ("alt", "alt-shift") for space in "123"]
    + [f"ctrl-{app}" for app in APPS] + [f"ctrl-{key}" for key in ("a", "c", "v", "x", "z", "backspace", "ret")]
    + ["delete", "home", "end", "shift-up", "shift-down", "shift-left", "shift-right", "shift-home", "ret", "backspace"]
)
LETTERS = list("abcdefghijklmnopqrstuvwxyz") + ["spc", "ret", "slash", "minus", *ARROWS]
AUDIBLE = 300
KEYS = APPS * 3 + LETTERS + CHORDS


def windows(vm):
    for chord in ("alt-g", "alt-u", "alt-s", "alt-ret", "alt-ret", "alt-shift-c", "alt-u"):
        vm.key(chord, rest=0.7)
    vm.shot("arranged")


def throws(vm):
    vm.key("alt-shift-h", rest=0.8)
    vm.move(400, 215)
    vm.press()
    vm.move(1, 300, steps=14)
    vm.shot("ghost")
    vm.release(rest=0.8)
    vm.shot("snapped")
    vm.move(300, 105)
    vm.press()
    vm.move(620, 240, steps=10)
    vm.release(rest=0.5)
    vm.press()
    vm.move(420, 330, steps=5, rest=0.0)
    vm.release(rest=0.8)


def genie(vm):
    vm.key("ctrl-m", rest=0.25)
    vm.shot("pouring")
    vm.key("alt-d", rest=0.3)
    vm.key("alt-d", rest=1.0)
    vm.key("ctrl-m", rest=0.8)
    vm.key("ctrl-alt-m", rest=1.0)
    vm.key("ctrl-shift-w", rest=0.8)


def spaces(vm):
    vm.key("alt-2", rest=0.2)
    vm.shot("sliding")
    time.sleep(0.8)
    vm.key("4", rest=0.6)
    vm.key("alt-shift-3", rest=0.9)
    vm.shot("carried")
    vm.key("ctrl-left", rest=0.1)
    vm.key("ctrl-left", rest=0.9)
    vm.key("alt-g", rest=0.6)
    vm.key("alt-shift-2", rest=0.15)
    vm.shot("turning-back")
    vm.key("alt-1", rest=0.2)
    vm.key("alt-shift-1", rest=0.9)
    vm.key("alt-u", rest=0.6)
    vm.key("alt-2", rest=0.8)
    vm.key("alt-shift-1", rest=0.9)
    vm.move(400, 215)
    vm.press()
    vm.move(520, 300, steps=6)
    vm.key("alt-2", rest=0.3)
    vm.move(620, 330, steps=6)
    vm.release(rest=0.8)
    vm.move(796, 46)
    vm.click(rest=1.0)
    vm.wheel(-1, rest=0.8)
    vm.wheel(1, rest=0.8)
    vm.key("4", rest=1.0)
    vm.key("ctrl-w", rest=0.6)
    vm.key("1", rest=0.8)
    vm.key("alt-shift-1", rest=1.0)
    if vm.serial().count("[wm] space") < 9:
        return "the desktop did not change its space often enough"


def overview(vm):
    vm.key("alt-2", rest=0.9)
    vm.key("3", rest=0.7)
    vm.key("6", rest=0.7)
    newest = vm.serial().split(" opened (")[-2].split()[-1]
    vm.key("alt-spc", rest=0.6)
    vm.key("alt-shift-3", rest=0.1)
    vm.key("ctrl-shift-right", rest=0.1)
    vm.key("ret", rest=0.25)
    if not vm.serial().rstrip().endswith(f"[wm] picked window {newest}"):
        return f"the overview did not pick the focused window {newest}"
    vm.key("ctrl-m", rest=0.1)
    vm.key("alt-spc", rest=0.2)
    vm.key("tab", rest=0.1)
    vm.key("ret", rest=0.8)
    vm.key("6", rest=1.0)
    vm.key("alt-spc", rest=0.15)
    vm.shot("spreading")
    vm.key("alt-spc", rest=0.2)
    vm.key("alt-tab", rest=0.9)
    vm.shot("overview")
    for key in ("tab", "shift-tab", "left", "down", "right", "up", "left"):
        vm.key(key, rest=0.15)
    vm.key("ret", rest=1.0)
    vm.move(520, 40)
    vm.click(rest=0.9)
    vm.move(1080, 200)
    vm.click(rest=1.0)
    vm.key("alt-spc", rest=0.5)
    vm.key("ctrl-l", rest=1.2)
    vm.unlock()
    vm.key("alt-spc", rest=0.3)
    vm.key("1", rest=1.0)
    for app in ("3", "6"):
        vm.key(app, rest=1.0)
        vm.key("ctrl-w", rest=0.5)
    vm.key("alt-1", rest=1.0)


def clock(vm):
    vm.key("2", rest=0.8)
    for key in "hcchmrswqtygdfdf":
        vm.key(key, rest=0.25)
    vm.key("r", rest=0.6)
    vm.shot("clock")


def ball(vm):
    vm.key("1", rest=0.8)
    for key in "sbowaupthgyzilnmvejkqxcfdr":
        vm.key(key, rest=0.12)
    vm.shot("ball")


def colours(vm):
    vm.key("3", rest=1.0)
    vm.move(480, 310)
    vm.press()
    vm.move(620, 290, steps=8)
    vm.release()
    for clicks in (-1, -1, 1, 1, 1):
        vm.wheel(clicks, rest=0.05)
    vm.key("spc", rest=0.8)
    vm.shot("colours")


def sketch(vm):
    vm.key("4", rest=1.0)
    vm.move(470, 330)
    vm.press()
    for step in range(1, 25):
        vm.move(470 + step * 16, int(330 + 50 * math.sin(step / 2)), rest=0.016)
    vm.release()
    vm.key("right")
    vm.wheel(3, rest=0.3)
    vm.shot("sketch")
    vm.key("right", rest=0.2)
    vm.key("right", rest=0.2)
    vm.key("alt-ret", rest=0.8)
    vm.key("alt-ret", rest=0.8)
    vm.key("z", rest=0.5)
    vm.key("z", rest=0.2)
    vm.key("c", rest=0.8)
    vm.key("3", rest=0.6)
    vm.key("spc", rest=0.6)


def skies(vm):
    vm.key("5", rest=0.8)
    for sky in ("morning", "day", "evening", "night"):
        vm.key("right", rest=2.2)
        vm.shot(sky)


def weather(vm):
    vm.key("6", rest=1.5)
    vm.move(620, 330)
    for kind in ("rain", "snow", "storm"):
        vm.key("spc", rest=2.0)
        vm.click(rest=0.05)
        vm.shot(kind)


def outdoors(vm):
    vm.key("ctrl-shift-w", rest=0.8)
    vm.key("1", rest=0.6)
    vm.key("6", rest=0.8)
    vm.key("d", rest=0.3)
    for _ in range(4):
        if "[outdoors] snow" in vm.serial():
            break
        vm.key("spc", rest=0.3)
    vm.key("ctrl-w", rest=0.5)
    vm.key("alt-c", rest=0.5)
    vm.move(1100, 500, rest=32.0)
    vm.shot("snowed-in")
    vm.move(420, 176, steps=4, rest=0.0)
    vm.move(700, 178, steps=9, rest=0.1)
    vm.move(640, 196)
    vm.press()
    for x in (820, 480, 760):
        vm.move(x, 220, steps=4, rest=0.0)
    vm.shot("shaken")
    for x in range(760, 500, -9):
        vm.move(x, 220, rest=0.0)
        time.sleep(0.016)
    vm.release(rest=0.5)
    vm.key("alt-ret", rest=5.0)
    vm.key("alt-r", rest=1.0)
    vm.key("ctrl-shift-left", rest=0.4)
    vm.key("alt-spc", rest=0.8)
    vm.key("alt-spc", rest=0.5)
    vm.key("alt-2", rest=0.7)
    vm.key("6", rest=0.7)
    vm.key("spc", rest=2.5)
    vm.key("alt-1", rest=0.8)
    vm.key("ctrl-l", rest=1.5)
    vm.shot("storm-locked")
    vm.unlock()
    vm.key("6", rest=0.8)
    for _ in range(2):
        vm.key("spc", rest=2.0)
    vm.key("ctrl-m", rest=0.8)
    vm.key("6", rest=0.8)
    vm.key("d", rest=2.0)


def crowd(vm):
    vm.move(640, 40)
    for app in ("1", "2", "3", "4", "6", "7", "8", "5"):
        vm.key(f"ctrl-{app}", rest=0.5)
        vm.key("alt-ret", rest=0.4)
        for _ in range(3):
            vm.key("ctrl-shift-down", rest=0.1)
    vm.key("right", rest=0.5)
    vm.key("right", rest=0.5)
    vm.key("alt-d", rest=2.0)
    vm.key("alt-d", rest=1.5)
    vm.key("ctrl-shift-w", rest=0.8)


def sound(vm):
    vm.key("1", rest=0.5)
    start = vm.recorded()
    vm.key("spc", rest=1.5)
    if vm.loudest_since(start) < AUDIBLE:
        return "the bouncing ball made no sound"
    vm.key("alt-t", rest=2.5)
    start = vm.recorded()
    vm.key("spc", rest=1.0)
    if vm.loudest_since(start) > 0:
        return "sound came through although it was muted"
    start = vm.recorded()
    vm.key("alt-t", rest=0.8)
    if vm.loudest_since(start) < AUDIBLE:
        return "the sound did not come back"
    vm.key("ctrl-w", rest=0.6)


def tones(vm):
    vm.key("ctrl-shift-w", rest=0.8)
    start = vm.recorded()
    vm.key("7", rest=2.5)
    vm.shot("tones")
    if vm.loudest_since(start) < AUDIBLE:
        return "the melody made no sound"
    vm.key("spc", rest=3.0)
    start = vm.recorded()
    vm.key("c", rest=1.0)
    if vm.loudest_since(start) >= AUDIBLE:
        return "the melody went on although it was paused"
    vm.key("alt-c", rest=0.6)
    vm.move(470, 280)
    vm.press()
    vm.move(800, 400, steps=12)
    vm.release()
    vm.key("spc")
    for _ in range(9):
        vm.wheel(1, rest=0.1)
    vm.key("ctrl-shift-right", rest=0.2)
    vm.key("r", rest=0.8)
    vm.shot("tones-fast")
    vm.key("ctrl-m", rest=1.0)
    vm.key("7", rest=0.8)
    vm.key("ctrl-w", rest=0.6)


def notes(vm):
    vm.key("ctrl-shift-w", rest=0.8)
    vm.key("ctrl-8", rest=0.8)
    vm.key("alt-c", rest=0.8)
    seen = len(vm.serial())
    vm.write("Morgen um 8:\n- 12 Eier\n- Mehl\n\nDanach alle Fenster putzen und den Baum abbauen", pause=0.06)
    time.sleep(0.6)
    if " opened (" in vm.serial()[seen:]:
        return "a number in the text launched an app"
    vm.shot("notes")
    vm.move(462, 263)
    vm.click(rest=0.4)
    vm.key("ctrl-shift-left", rest=0.1)
    vm.key("ctrl-shift-left", rest=0.6)
    for key in ("up", "home", "shift-end", "ctrl-c", "end", "ret", "ctrl-v", "ctrl-z", "ctrl-shift-z", "ctrl-backspace"):
        vm.key(key, rest=0.12)
    vm.move(480, 235)
    vm.press()
    vm.move(640, 330, steps=8)
    vm.release()
    vm.key("backspace", rest=0.7)
    vm.key("ctrl-z", rest=0.4)
    for _ in range(12):
        vm.key("ret", rest=0.04)
    vm.wheel(2, rest=0.4)
    vm.shot("notes-scrolled")
    vm.key("ctrl-m", rest=0.8)
    vm.key("8", rest=0.8)
    vm.key("ctrl-w", rest=0.6)
    vm.key("8", rest=1.2)
    vm.key("ctrl-a", rest=0.1)
    vm.key("delete", rest=0.8)
    vm.key("ctrl-w", rest=0.6)


def lock(vm):
    vm.key("1", rest=0.8)
    vm.move(640, 235)
    vm.press()
    vm.move(1, 300, steps=10)
    time.sleep(0.6)
    vm.key("ctrl-l", rest=1.4)
    vm.release()
    vm.unlock()
    vm.key("ctrl-l", rest=1.4)
    vm.shot("locked")
    vm.unlock()


TOURS = {
    "windows": [windows, throws, spaces, overview, genie, lock],
    "apps": [clock, ball, sound, tones, notes, colours, sketch, skies, weather, crowd],
    "weather outside": [outdoors],
}


EVIDENCE = {
    overview: ("overview of 4 windows", "[shell] locking"),
    throws: ("snapped",),
    genie: ("minimized", "restored", "closing"),
    tones: ("opened", "minimized", "restored", "closing"),
    notes: ("opened", "minimized", "restored", "closing"),
    colours: ("opened",),
    sketch: ("opened",),
    skies: ("opened",),
    weather: ("opened",),
    outdoors: ("[outdoors] snow", "[outdoors] storm", "[outdoors] sun", "[outdoors] rain", "[outdoors] left alone"),
    crowd: ("opened", "minimized", "restored", "closing"),
    lock: ("dropped", "[shell] locking", "[shell] unlocking"),
}


def tour(vm, stages):
    vm.unlock()
    if "[wm] window 2 opened" not in vm.serial():
        return "unlock: the desktop did not open its two windows"
    for stage in stages:
        seen = len(vm.serial())
        complaint = stage(vm)
        if complaint:
            return f"{stage.__name__}: {complaint}"
        if vm.failures():
            return stage.__name__
        missing = [word for word in EVIDENCE.get(stage, ()) if word not in vm.serial()[seen:]]
        if missing:
            return f"{stage.__name__}: the kernel never reported {', '.join(missing)}"
    return None


def monkey(vm, seed, seconds):
    dice = random.Random(seed)

    def act(name, *args, **kwargs):
        vm.trail.append(f"{name} {' '.join(map(str, args))}")
        getattr(vm, name)(*args, **kwargs)

    def wander(**kwargs):
        act("move", dice.randrange(-60, 1340), dice.randrange(-40, 760), **kwargs)

    vm.unlock()
    end = time.time() + seconds
    while time.time() < end and not vm.failures():
        roll = dice.random()
        if roll < 0.12:
            act("key", dice.choice(APPS))
            for _ in range(5):
                act("key", dice.choice(LETTERS), rest=0.05)
        elif roll < 0.6:
            act("key", dice.choice(KEYS))
        elif roll < 0.7:
            act("wheel", dice.choice([-3, -1, 1, 3]))
        elif roll < 0.82:
            wander(rest=0.05)
            act("click")
        else:
            wander(rest=0.05)
            act("press")
            for _ in range(dice.randrange(1, 4)):
                wander(steps=dice.choice([1, 4]), rest=0.02)
            act("release")
        time.sleep(dice.choice([0.0, 0.02, 0.08, 0.3]))


def below_the_clock(picture):
    return picture[-(720 - 90) * 1280 * 3 :]


def leave_things(vm, left):
    vm.unlock()
    vm.key("ctrl-shift-w", rest=0.8)
    vm.key("5", rest=0.8)
    for key in ("right", "right", "right", "down", "left", "down", "right"):
        vm.key(key, rest=0.1)
    vm.key("ctrl-w", rest=0.6)
    vm.key("alt-2", rest=0.8)
    vm.key("4", rest=0.8)
    vm.key("8", rest=0.8)
    vm.key("alt-g", rest=0.8)
    vm.write("- Für später\nMerk dir das", pause=0.06)
    time.sleep(0.5)
    vm.move(200, 300)
    vm.press()
    vm.move(500, 420, steps=20)
    vm.release()
    vm.key("right", rest=0.2)
    vm.move(1200, 40, rest=5.0)
    left.append(below_the_clock(vm.shot("remembered")))
    if "[keepsake] saved" not in vm.serial():
        return "nothing was saved"


def find_things(vm, left):
    vm.unlock()
    vm.move(1200, 40, rest=2.0)
    if below_the_clock(vm.shot("recalled")) not in left:
        return "the desktop came back different"
    vm.key("6", rest=0.6)
    vm.key("spc", rest=0.2)
    vm.key("d", rest=5.0)
    if "[outdoors] rain" not in vm.serial():
        return "the rain did not come outside"


def find_rain(vm, _):
    vm.unlock()
    if "[outdoors] rain" not in vm.serial():
        return "the rain was forgotten"


def midnight(vm):
    vm.key("alt-f", rest=0.2)
    vm.unlock()
    vm.move(1180, 480, rest=0.1)
    vm.click(rest=0.3)
    vm.key("alt-f", rest=0.6)
    vm.wait_for(lambda: "[fireworks] welcome to 2027" in vm.serial(), 15)
    vm.shot("midnight")
    vm.key("ctrl-l", rest=2.2)
    vm.shot("new-year")
    vm.unlock()
    vm.key("alt-spc", rest=0.8)
    vm.key("alt-spc", rest=0.6)
    vm.key("alt-2", rest=6.0)
    vm.shot("shells")


def remembers(shots):
    with tempfile.TemporaryDirectory(prefix="lumen-", dir="/tmp") as room:
        memory = os.path.join(room, "memory.img")
        left = []
        return all(
            drive(name, lambda vm: stage(vm, left), shots, memory=memory)
            for name, stage in (
                ("leaving the desktop", leave_things),
                ("finding it again", find_things),
                ("finding the rain again", find_rain),
            )
        )


def run(name, play, shots):
    with tempfile.TemporaryDirectory(prefix="lumen-", dir="/tmp") as room:
        memory = os.path.join(room, "memory.img")
        return drive(name, play, shots, os.path.join(room, "sound.wav"), memory) and drive(
            f"{name}, after a restart", Lumen.unlock, shots, memory=memory
        )


def drive(name, play, shots, recording=None, memory=None, clock="localtime"):
    with Lumen(shots, clock=clock, recording=recording, memory=memory) as vm:
        vm.boot()
        if "self-test runs" not in vm.serial():
            print("note: this image was built without the compositor self-test")
        try:
            problem = play(vm)
            if not problem and not vm.is_moving():
                problem = "the picture stands still"
        except OSError:
            problem = "QEMU went away" if not vm.is_running() else "the QEMU monitor stopped answering"
        failures = vm.failures()
    if not problem and not failures:
        print(f"{name}: ok")
        return True
    print(f"{name}: FAILED")
    for line in filter(None, [problem, *failures[:4], *vm.trail[-14:]]):
        print(f"  {line}")
    return False


def guided(shots):
    with ThreadPoolExecutor() as pool:
        walks = [
            pool.submit(run, f"tour of the {name}", lambda vm, stages=stages: tour(vm, stages), shots)
            for name, stages in TOURS.items()
        ]
        walks.append(pool.submit(remembers, shots))
        walks.append(pool.submit(drive, "New Year", midnight, shots, clock="2026-12-31T23:59:46"))
        return all([walk.result() for walk in walks])


def main():
    options = argparse.ArgumentParser(description="Drive Lumen headless and look for stale pixels and panics")
    options.add_argument("--no-build", action="store_true", help="use the disk image from the last build")
    options.add_argument("--skip-tour", action="store_true", help="only run the random input")
    options.add_argument("--seed", type=int, default=None, help="repeat a random run")
    options.add_argument("--seconds", type=float, default=30, help="length of the random run, 0 to skip it")
    options.add_argument("--shots", help="keep the screenshots in this folder")
    chosen = options.parse_args()

    if chosen.shots:
        os.makedirs(chosen.shots, exist_ok=True)
    if not chosen.no_build:
        build()
    fine = chosen.skip_tour or guided(chosen.shots)
    if chosen.seconds > 0:
        seed = chosen.seed if chosen.seed is not None else random.randrange(1_000_000)
        print(f"random input with seed {seed} for {chosen.seconds:g} seconds", flush=True)
        fine &= run(f"random input, seed {seed}", lambda vm: monkey(vm, seed, chosen.seconds), chosen.shots)
    sys.exit(0 if fine else 1)


if __name__ == "__main__":
    main()
