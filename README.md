# Lumen

A hobby operating system written from scratch in Rust, built around one idea: that an OS
should feel alive. Every element on screen moves under spring physics, nothing snaps, and
the whole compositor runs on bare metal with no standard library underneath it.

Lumen boots on `x86_64`, talks directly to the hardware, and draws its own interface into
a linear framebuffer. There is no libc, no allocator from a crate registry doing the heavy
lifting, and no graphics stack. Roughly 14,000 lines of `no_std` Rust sit between the
bootloader handoff and the pixels.

## Why build this

Most hobby kernels stop at a text mode shell. The interesting problem is not printing to a
serial port, it is what happens when you want a smooth 60 frames per second interface and
the only tools you have are a raw framebuffer, a programmable interval timer, and whatever
math you are willing to write yourself. Blur, easing curves, subpixel text, and input
latency all become kernel concerns.

## What is implemented

**Boot and low level setup**

* Global descriptor table and task state segment with a dedicated double fault stack
* Interrupt descriptor table with handlers for the CPU exception range
* 8259 programmable interrupt controller remapped out of the exception vectors
* Programmable interval timer driving a monotonic tick counter for animation timing
* Real time clock read over CMOS, so the running system knows the actual date and time
* Physical frame allocator over the bootloader memory map, page tables walked and
  extended by the kernel, and a first-fit heap allocator written from scratch with
  coalescing on free

**Graphics**

* Linear framebuffer driver with a double buffered present path
* Separable box blur with a multi pass approximation of a gaussian, used for the frosted
  glass panels the interface is built from
* Alpha compositing, rounded rectangles, circles and antialiased edges written by hand
* Bitmap text rendering from a font atlas that is generated at build time by a host side
  tool and embedded into the kernel binary
* A lock screen as the boot destination: large rolling clock, the date spelled out in
  German from the CMOS date registers, and an animated unlock into the desktop
* A window compositor: windows own an RGBA surface on the heap, stack, raise on click,
  drag by the title bar, resize from a grip in the bottom right corner, and scale in and
  out of existence. Nothing jumps: an arrangement moves every window's real position at once
  and lets a spring carry the visible one after it. The glass they are made of is blurred and
  tinted once for the whole wallpaper at boot, so drawing it is a row copy
* Three spaces side by side. Their windows glide past in front of a sky that stays put, the
  pill in the top bar stretches along with them, and a window can be taken from one to the next
* An overview: every window of every space flies into a grid and keeps running in miniature,
  scaled with four samples per pixel, until one is picked
* A genie: a minimised window takes a portrait of itself and pours it into its dock icon row
  by row, over the dock and behind the icon, and can turn around halfway
* Damage tracking: a frame repaints only the regions that changed, with a clip rectangle
  carried through the drawing primitives so they narrow their loops to it instead of
  drawing pixels that will be thrown away, and a self-test that catches a region somebody
  forgot to claim
* A dock with eight icons drawn from the same primitives, each authored in a fixed design
  cell so a tile can be 52 or 80 pixels without redrawing the artwork. The row swells
  under the cursor, a launch throws the icon into a ballistic bounce whose landing drives
  the squash, and a pill under an icon exists only while its window does

**Sky**

* Four wallpapers painted from the same primitives: morning, day, evening, and a night with
  stars and a moon. Left alone, the sky follows the clock
* A new sky is painted, blurred and tinted in slices between frames, then rolls in from the
  top, so changing it never stalls the desktop
* The first sky is baked the same way behind a glowing ember, whose light is the progress bar,
  so the machine is already animating while it still boots

**Weather outside**

* Whatever Wetter shows can come out onto the desktop. Clouds pull in over the wallpaper, each
  time of day in its own colour, and snow, rain or a thunderstorm falls behind the windows and
  over the lock screen. A flash lights the clouds from within, and the thunder takes its time
* Snow settles on the windows, the top bar and the dock, a column every six pixels that slides
  when it gets too steep. A window that is moved in a hurry throws it off, the cursor brushes it
  away, and what falls lands on the next ledge below. Rain washes it off, and so does time
* Flakes and drops never enter the picture itself. They are laid over the finished frame on
  their way to the screen, and the next frame puts back only the few pixels under each of them,
  so a desktop full of snow costs hardly more than an empty one. After two minutes without
  input the sky holds its breath

**Fireworks**

* In the last ten seconds of the year a few hundred sparks spell out the countdown and swarm from
  one digit to the next. At midnight they burst, the year rises out of them, and the sky fills with
  peonies, rings, willows and crackle for a minute, behind the windows and with a boom for each
* On the last and the first day of the year a click on the bare sky sends up a rocket. Alt-F does
  it all year round

**Animation**

* Critically damped spring integrator with configurable stiffness and damping
* Tween engine with the standard easing family, so motion can be authored either way
* Scene graph that owns widget state and interpolates it every frame

**Input**

* PS/2 controller driver
* Keyboard decoding through scancode set translation, in the American or the German layout
* Mouse packet decoding with button state, relative movement and the scroll wheel, which the
  mouse only admits to after the right knock of sample rates

**Sound**

* A PCI scan that finds the AC97 sound card, and a driver that keeps its ring of buffers topped
  up from the timer interrupt, so a late frame never makes the speaker stutter
* A synthesizer in integer arithmetic: plucked glass and wood, rumble, bands of noise for rain,
  wind and the pen, and a small room of delay lines around them. The card is switched off as
  soon as the last echo has gone
* Everything is tuned to one pentatonic scale, so whatever happens at the same time fits
  together. The floor under the ball is a xylophone: where it lands decides the note, how hard
  it lands decides how loud. Only the focused window makes a sound, and it falls silent when
  nobody has touched anything for half a minute

**Memory**

* A second small disk, driven over ATA without interrupts, keeps the settings, the windows with
  their places and spaces, the drawing, the note, the melody and the weather. A moment after the last input
  the state is written in slices between frames, and the first unlock after a restart brings it
  back: the windows arrive where they were, and the drawing draws itself again
* Two places take turns, each with a checksum, and the header goes last. Pulling the plug in the
  middle of a write costs at most the newest change, never the memory before it
* The kernel only ever writes to a disk that introduces itself as `LUMEN-MEMORY`

**Apps**

* A small app trait: a title, an update against local pointer and key state, and a draw
  into the window's own surface
* Ball, the bouncing ball that has been the animation testbed since the beginning, with
  squash and stretch, a trail and a shadow that tightens as it falls
* Uhr, the rolling clock with seconds, which the S key hides and shows again
* Farben, a colour picker whose handles fly to a swatch on springs. Whatever it shows becomes
  the accent of the whole desktop: the cursor, the ripples and the ball take it on live
* Skizze, a sketchpad with a brush that thins out as it speeds up. Strokes are kept as points,
  so an undo runs the last one backwards and clearing the page lets the drawing fall off it
* Einstellungen, with springy sliders and switches for the sky, the tempo of every animation,
  how loose the windows hang on their springs, the volume, and the clock in the top bar
* Wetter, a toy sky rather than a forecast, since there is no network to ask. Sun, rain, snow
  and storm melt into each other, snow piles up along the hill until the rain or the sun takes
  it away again, and in a storm the lightning strikes where you click
* Klang, a grid of tiles that plays itself from left to right. Every row is a note of the scale,
  so anything you tap sounds right. A tile flares up in the moment its note is heard, and the
  melody goes on while the window is tucked away, and waits while the screen is locked
* Notiz, a page to write on. Every letter drops into its place on a spring, pushes the ones
  after it along, and falls off the page when it is deleted. A line that starts with a dash
  becomes something to tick off, and the stroke runs through it word by word

## Run it

```bash
cargo run
```

That builds the kernel for `x86_64-unknown-none`, assembles a bootable BIOS disk image,
and launches QEMU at 1280x720 with the host clock and speakers passed through. On macOS QEMU
prints that it cannot open `ac97.pi` and `ac97.mc`. Those are the two microphone inputs, which
Lumen never uses.

The screen starts black with a single ember. It warms up as the first sky is painted, then
opens it like an iris and stays behind as the cursor. What it uncovers is the lock screen. Any
key or a click unlocks it, even one pressed while the ember still glows, and the desktop arrives
with two windows. Drag them by the title bar, or throw them and let them glide to a
stop. Drag one against the left or right edge to fill that half of the screen, or against the
top edge to fill all of it; a pale pane shows where it will land, and dragging it away again
gives it its old size back. Pull the dotted grip in the bottom right corner to resize a window,
click one to bring it to the front, close one with the red dot or tuck it away with the amber
one, and launch apps from the dock by clicking or with the number keys 1 to 8. A tucked away
window comes back from its dock icon.

Close Lumen whenever you like, it comes back the way you left it. Its memory is the file
`memory.img` next to this README; delete it and everything starts fresh.

Whatever speaks of every window means those of the space you are in; only the overview looks into
all three.

| Keys | Effect |
|:---|:---|
| Ctrl-L | Lock the screen again |
| Escape, Ctrl-W | Close the focused window |
| Ctrl-Shift-W | Close every window |
| Ctrl-Alt-W | Close every window except the focused one |
| Ctrl-M | Minimise the focused window |
| Ctrl-Shift-M | Minimise every window |
| Alt-Shift-M | Minimise every window except the focused one |
| Ctrl-Alt-M | Bring back every minimised window |
| Alt-D | Show the bare desktop, press again to bring every window back |
| Alt-Space, Alt-Tab, click on the top bar | Show every window at once. Pick one with a click, or with the arrows or Tab and Enter |
| Ctrl-Left, Ctrl-Right, Alt-1 to Alt-3 | Glide to another space. So do the dots in the top bar and the wheel above it |
| Alt-Shift-1 to Alt-Shift-3 | Take the focused window along to another space, as does switching while you drag it |
| Alt with an arrow | Move the focused window by 40 pixels |
| Alt-Shift with an arrow | Move the focused window by 8 pixels |
| Ctrl-Alt with an arrow | Send the focused window to that screen edge |
| Alt-C | Center the focused window |
| Alt-X | Swap the places of the focused window and the one beneath it |
| Alt-Shift-C | Stack every window in a cascade from the top left |
| Ctrl-Shift with an arrow | Resize the focused window by 40 pixels |
| Alt-Shift-Enter | Tile every window side by side above the dock |
| Alt-Shift-V | Stack every window top to bottom above the dock |
| Alt-G | Arrange every window in a grid above the dock |
| Alt-B | Pop the focused window up on a spring and let it settle |
| Alt-Shift-B | Pop every window up on its spring and let them settle |
| Alt-E | Give every window the content size of the focused one |
| Alt-S | Scatter every window to a random spot on the desktop |
| Alt-U | Put every window back where the last arrangement found it |
| Alt-F | Send up three rockets |
| Alt-T | Mute the sound and bring it back |
| Alt-Enter, double click on a title bar | Stretch the focused window over the desktop above the dock, and back |
| Alt-R | Give the focused window its opening size back |
| Alt-Shift-R | Give every window its opening size back |
| Alt-H | Send the focused window back to where it opened |
| Alt-Shift-H | Send every window back to where it opened |
| Tab, Shift-Tab | Walk the window stack forwards or backwards |
| 1 to 8 | Launch, raise or bring back a dock app. While you write in Notiz, hold Ctrl as well |
| Click or Space in Uhr | Make the digits hop and spring back, also when a new minute starts |
| S in Uhr | Hide or show the seconds |
| C in Uhr | Hide or show the caption under the clock |
| P in Uhr | Stop or resume the beat that pulses once a second |
| M in Uhr | Hide the caption and stop the beat together, and bring both back |
| R in Uhr | Bring back the seconds, the 24 hour clock, the caption, the beat, full brightness and the running time |
| F in Uhr | Freeze the displayed time and let it catch up again |
| D in Uhr | Dim the digits and bring them back |
| W in Uhr | Sway the clock to one side on a spring, and back |
| Q in Uhr | Shake the digits with a random sideways kick and a lift |
| T in Uhr | Hop the digits on every new second, and back |
| Y in Uhr | Stop the sway and the hop at once so the digits rest |
| G in Uhr | Drop the digits with a heavy bounce, down and back |
| H in Uhr | Switch between the 24 and 12 hour clock |
| Drag in Farben | Pick saturation and brightness in the field, the hue on the bar |
| Wheel in Farben | Turn the hue |
| Arrows in Farben | Step saturation and brightness |
| Space in Farben | Fly to the next swatch |
| R in Farben | Fly to a random colour |
| Drag in Skizze | Draw |
| Wheel, Up, Down in Skizze | Change the brush size |
| Left, Right in Skizze | Change the ink; the last dot is the accent from Farben |
| Z, Backspace in Skizze | Unwind the last stroke, or bring a cleared page back |
| C in Skizze | Let the drawing fall off the page |
| Up, Down in Einstellungen | Walk the rows |
| Left, Right, Space in Einstellungen | Change the sky, move a slider, flip a switch |
| Wheel in Einstellungen | Move the slider under the cursor |
| Space in Wetter | Bring the next weather |
| D in Wetter | Let the weather out onto the desktop, or back in |
| Move the cursor through snow, shake a window | Get rid of the snow |
| Wheel, Left, Right in Wetter | Turn the wind |
| Click in Wetter | Send a gust, and in a storm a bolt of lightning |
| Click, drag in Klang | Switch tiles on or off |
| Space in Klang | Pause the melody and let it go on |
| R, C in Klang | Roll a new melody, or clear the grid |
| Wheel, Left, Right in Klang | Change how fast it plays |
| Dash and Space at the start of a line in Notiz | Start a list. Enter goes on with it, a second Enter ends it |
| Click on a circle, Ctrl-Enter in Notiz | Tick it off, or bring it back. The keys take the line you are writing in |
| Shift with an arrow, drag, double click in Notiz | Select letters, or a word |
| Ctrl-A, Ctrl-C, Ctrl-X, Ctrl-V in Notiz | Select everything, copy, cut, paste |
| Ctrl-Z, Ctrl-Shift-Z in Notiz | Undo and redo |
| Ctrl-Backspace in Notiz | Delete a word |
| Right Option with L, E, N, 5 to 9 on a German keyboard | Write @ € ~ [ ] \| { } |
| Click in Ball | Throw the ball away from the cursor |
| Wheel in Ball | Juggle the ball up and down |
| Space, Up | Make the ball jump |
| Down | Slam the ball into the floor |
| Left, Right | Push the ball sideways |
| L | Lob the ball high into the air so it comes down near the cursor |
| N | Send the ball flying into the nearest side wall |
| M | Fling the ball toward the cursor, harder the further away it is |
| V | Set the ball down at the cursor and let it fall from there |
| E | Warp the ball to a random spot and let it fall from there |
| J | Wobble the ball like jelly without moving it |
| K | Kick the ball away from the cursor, harder the further away it is |
| Q | Shake the ball with a random sideways kick and a lift |
| X | Stop the ball dead so it drops straight down |
| C | Pull the ball back to the middle of the window |
| F | Send the ball back the way it came |
| D | Drop the ball from the top of the window |
| G | Swap earth gravity for moon gravity and back |
| Y | Double the pull of gravity so the ball drops hard, and back |
| Z | Ease gravity away so the ball floats, and back |
| I | Turn gravity upside down so the ball falls toward the ceiling, and back |
| S in Ball | Ease the ball into slow motion and back |
| B | Turn the ball into a superball that barely loses energy, and back |
| O | Open the ceiling so the ball can fly out of the top and fall back in, and back |
| W | Let the ball slip through the side walls and come back on the other side |
| A | Turn the cursor into a magnet that keeps pulling the ball toward it, and back |
| U | Thicken the air so the ball moves as if underwater, and back |
| P | Freeze the ball in mid-air and let it go again |
| T | Hide the trail and bring it back |
| H | Hide the shadow on the floor and bring it back |
| R | Reset the ball, restore its trail and bring it back to earth gravity |

| Variable | Effect |
|:---|:---|
| `LUMEN_DISPLAY` | QEMU display backend. Defaults to `default,show-cursor=on`. Set to `none` for headless runs. |
| `LUMEN_AUDIO` | QEMU audio backend. Defaults to `coreaudio` on macOS and to `none` elsewhere. |
| `LUMEN_CLOCK` | The time Lumen starts at, for example `2026-12-31T23:59:40`. Defaults to `localtime`. |
| `LUMEN_KEYBOARD` | Set at build time, `de` or `us`. Defaults to the layout macOS is using, and to `us` elsewhere. |
| `LUMEN_MEMORY` | The file Lumen remembers in. Defaults to `memory.img`. Set to `none` to start fresh every time. |
| `LUMEN_QEMU_ARGS` | Extra QEMU arguments appended after the defaults, split on whitespace. |
| `LUMEN_VERIFY` | Set at build time to switch on the compositor self-test. |
| `LUMEN_BUILD_ONLY` | Build the kernel and the disk image, then stop before QEMU. |

## Check it

```bash
python3 tools/drive/check.py
```

That builds Lumen with the compositor self-test, boots it without a display, and walks
through every app, the window arrangements, the spaces, the overview, the skies, the sound, the
lock screen, and snow, storm and rain on the desktop. It leaves a desktop behind, restarts, and compares the two pictures. Then it
hammers random keys, clicks and throws at another boot, and restarts that one too. One boot starts
shortly before midnight on New Year's Eve. It fails on a
panic, a stale pixel or a picture that stands still, and prints the seed and the last actions so
`--seed` can play the same input again. `--shots <folder>` keeps screenshots of the tour.

## Repository layout

| Path | Contents |
|:---|:---|
| `kernel/` | The kernel itself. `no_std`, target `x86_64-unknown-none`. |
| `kernel/src/arch/` | GDT, IDT, PIC, PIT, RTC, PCI, AC97, ATA |
| `kernel/src/gfx/` | Framebuffer, surfaces, damage tracking, blur, shapes, dock icons, colour, text, font data |
| `kernel/src/anim/` | Spring integrator, tween engine, easing curves |
| `kernel/src/input/` | PS/2, keyboard, mouse |
| `kernel/src/sound/` | The synthesizer and every sound the desktop makes |
| `kernel/src/mem/` | Frame allocator, page mapping, heap allocator |
| `kernel/src/display.rs` | Frame composition, the glass planes and the compositor self-test |
| `kernel/src/scene.rs` | The shell: lock screen, unlock, cursor, ripples and keyboard shortcuts |
| `kernel/src/keepsake.rs` | The memory: when to save, the two places, the checksums |
| `kernel/src/pack.rs` | Turning state into bytes and back without trusting them |
| `kernel/src/dawn.rs` | The ember and the iris it opens at boot |
| `kernel/src/fireworks/` | Rockets, shells, spark writing and the New Year show |
| `kernel/src/outdoors/` | Snow, rain, lightning and the drifts on windows, top bar and dock |
| `kernel/src/veil.rs` | What falls over the finished frame, and the way back |
| `kernel/src/pager.rs` | The dots in the top bar that show the spaces |
| `kernel/src/sky.rs` | The four skies, which hour gets which, and what clouds do to them |
| `kernel/src/theme.rs` | Settings shared by the whole desktop: accent, tempo, springiness, clock |
| `kernel/src/controls.rs` | Slider, switch and button tray |
| `kernel/src/dock.rs` | The dock: magnification, launch physics and tooltips |
| `kernel/src/widgets.rs` | The rolling clock and embossed text shared by the lock screen, top bar and Uhr |
| `kernel/src/wm/` | Window compositor |
| `kernel/src/apps/` | The app trait and the built-in apps |
| `runner/` | Host side tool that builds the disk image and starts QEMU |
| `tools/fontgen/` | Host side font atlas generator that emits the embedded glyph data |
| `tools/drive/` | Headless test driver that steers Lumen through the QEMU monitor |

## Toolchain

Rust nightly, pinned in `rust-toolchain.toml`, with `rust-src` and `llvm-tools-preview`.
The pin exists because building a kernel needs `build-std`, which is nightly only, and an
unpinned nightly breaks the build roughly once a month.

## Status

What runs today: the kernel boots, sets up its own descriptor tables and interrupts, maps
itself a 160 MiB heap, keeps the real date and time from the CMOS clock, and comes up in a
lock screen with a 96 pixel rolling clock and the German date. Space or a click plays a
0.55 second unlock into the desktop, where a compositor puts app windows on screen over a
frosted top bar and dock. Keyboard and mouse are decoded from the PS/2 controller.

Frames are driven by a 60 Hz timer, and the numbers below are frames per second alongside
the share of each frame actually spent working, at 1280x720 under emulation:

| Scene | Before damage tracking | Now |
|:---|:---|:---|
| Lock screen | 60 fps, 37% busy | 60 fps, 4% busy |
| Desktop, ball bouncing in a window | 30 fps, 70% busy | 60 fps, 20% busy |
| Desktop, no windows open | full redraw every frame | 60 fps, 5% busy |

That middle row is the one that matters: 23 ms of work per frame down to under 4 ms, which
is about six times less, while drawing twice as many frames.

The hardest case is five large windows flying around at once. A window only paints the parts of
itself that no window above it hides, shadows and tints work on eight bytes at a time, and a
frame that runs over starts the next one at once instead of sleeping through a tick. Together
that took it from 26 to 59 frames per second.

A missed damage region is invisible until somebody happens to look at the right pixel at
the right moment, so the kernel can check its own work: built with `LUMEN_VERIFY=1` it
redraws the whole scene into scratch space every six frames, compares, and reports the first
disagreeing pixel over the serial port. That redraw paints hidden parts too, so a pixel that was wrongly skipped
shows up as well. It does the same to every app window, because a pixel
an app forgot inside its own surface looks right to the compositor.

Window glass reads its frosted backdrop from the wallpaper rather than from whatever is
actually behind the window, which is invisible until windows overlap.

## License

MIT
