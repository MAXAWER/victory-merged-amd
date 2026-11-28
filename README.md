<div align="center">

# victory-merged-amd · VR

**An optimized VIctory fork for AMD Radeon, with working ray tracing and a SteamVR first-person VR mod.**
Runs an Xbox Series title natively on Windows from your own copy.

![GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)
![AMD RDNA4](https://img.shields.io/badge/AMD-RX%209070%20XT-ed1c24)
![Ray tracing](https://img.shields.io/badge/ray%20tracing-works-2ea44f)
![SteamVR](https://img.shields.io/badge/SteamVR-VR%20mod-1b2838)
![D3D12](https://img.shields.io/badge/Direct3D-12-555)

[Русский](#по-русски) · [Performance](#performance) · [Ray tracing](#ray-tracing) · [VR mod](#the-vr-mod) · [Install](#install) · [Credits](#what-is-merged)

</div>

> **No game files, keys, executables or assets are in this repository.** You need your
> own copy. Not affiliated with or endorsed by any game's publisher, Microsoft or Valve.

## Why this fork

| | |
| --- | --- |
| ⚡ **Fast on AMD** | About **23 fps median, 26 fps in play** on an RX 9070 XT, no frame generation, with the clean-picture settings. The base it started from ran the same save at 13 fps. |
| 🌞 **Ray tracing that works** | All 53 ray-tracing structure builder programs of the title translated and running on RDNA4: **14-15 fps in heavy scenes** with the title's ray-traced light on, no device loss. |
| 🥽 **SteamVR mod** | First person with the camera on the character's head and the character's own body in view, head tracking, controllers as the pad (Vive wands to Quest), a steering-wheel grip in vehicles, cutscenes on a large virtual screen. |
| 🖱️ **Mouse and keyboard** | Mouse look through the title's own stick dead zone (small moves are not lost), keyboard pedals in vehicles, keys of PC games beside the pad's letters. |
| 🧩 **Built from source** | One `Install.cmd`: checks the PC, builds, translates all shaders once. |

## Performance

Measured on Ryzen 7 9850X3D, Radeon RX 9070 XT 16 GB, 32 GB DDR5-6000, Windows 11;
Series X profile, the title's 4K mode with the world drawn at 1920x1080; no frame
generation. Every run is recorded at 60 fps and checked by a script for held frames,
pictures going back and flashing tiles.

| Scene | Result |
| --- | --- |
| Whole 7-minute run (cutscenes into play) | median 43 ms (**23.0 fps**), 90 % of frames under 68 ms |
| First playable scene (~3,900 draws) | **26 fps** |
| Shore with trees (~6,500 draws) | 21.5-22 fps |
| Cutscene close-ups | 27 fps |
| Town part of the second mission (7,000-9,500 draws) | 13-17 fps |
| **Ray tracing on**, heavy scenes | **14-15 fps** |
| Menus and loading screens | up to 60 fps |
| Memory | about 29-31 GB private (16-18 GB in RAM), 12 GB of video memory |

**32 GB of RAM are needed for now.** With 16 GB the process is paged out and the
card is lost while a save loads (fitting 16 GB is being worked on).

## Ray tracing

`Play.cmd -RayTracing` turns on the title's ray-traced light
(`VICTORY_BVH_BUILDER=1`). The runtime translates the title's acceleration-structure
builder (53 compute programs) to PC Direct3D 12 and runs the real rays, not a
fallback. On an RX 9070 XT: 14-15 fps in heavy scenes, about 3 GB more memory.
Known: structures of moving objects are partly wrong in places.

## The VR mod

`Play-VR.cmd` starts the title in the headset mode; SteamVR must be installed (it is
started if it is not running). `Play-VR.cmd -VREmu` runs SteamVR's built-in stand-in
headset in a window, so everything can be tried without one; your own SteamVR
settings are never touched. The code is in `crates/victory-gpu/src/vr/`, with no
dependency besides SteamVR's own `openvr_api.dll` from your install.

| | |
| --- | --- |
| **First person** | On by default in the headset mode (F11 off and on): the eyes on the character's head bone, the character's own body, arms and feet in view (hiding the head mesh is in progress). Also at the wheel of vehicles. Only in VR: normal play stays third person. |
| **Head tracking** | Your head turns the view at the headset's own rate; the body turns with you through a small slack so the title's camera never shakes the world. |
| **The frame** | Fitted to the headset's field of view and shape (sharper, and less work for the card than a too-wide lens), two eyes from the title's depth. |
| **Cutscenes** | Shown on a large flat screen in front of you. |
| **Controllers** | Sticks or touchpads (Vive wands to Quest), grips as bumpers, triggers, face buttons, both sticks for the menu; in first person the left stick walks where you look. |
| **Vehicles** | Both grips held are hands on a wheel: turn them like one to steer. |
| **Arms** | Two-bone IK of the character's own arms towards the controllers, written into the title's animation frame (in progress). |
| **Body trackers** | Waist, feet, knees, elbows, chest, shoulders are read and shown as markers. |

Keys: F6 next view, F7 centre, F8 / F9 frame smaller / larger, Ctrl+F8 / Ctrl+F9
world nearer / further, F10 hands or controllers, F11 first person.

**Where it stands:** head tracking was checked in a real headset (Pimax); the rest of
this form so far under SteamVR's stand-in headset with emulated controllers. With a
headset the title runs at about 12-15 fps (the card draws a wider view); the mod's own
frame costs 0.25 ms, and the head stays smooth because the mod redraws at the
headset's rate.

## Install

1. **Code → Download ZIP** (unpack), or `git clone` this repository.
2. Double-click **`Install.cmd`**: it checks the PC, builds the runtime, asks for the
   folder of your own copy and translates all shaders once (about two minutes).
   Missing Rust or Visual Studio C++ build tools are offered through `winget`.
3. Double-click **`Play.cmd`**, or **`Play-VR.cmd`** for the headset.

Requirements: Windows 10/11 x64; a Direct3D 12 card with 12-16 GB of video memory
(tuned for RX 9070 XT); **32 GB of RAM** and a 32-48 GB page file; about 3 GB of disk.

| `Play.cmd` option | Meaning |
| --- | --- |
| `-RayTracing` | The title's ray-traced light. |
| `-Trees` | The exact fix for trees and palms dropping out in some places; costs frame rate, most in towns. |
| `-Panel` | On-screen frame-rate panel. |
| `-Console series-x\|series-s` | Console profile (default `series-x`; `series-s` is a softer picture). |
| `-Fps30` | Leaves the 60 fps frame interval out. |
| `-Game <folder>` | Folder of your copy (default: the one `Install.cmd` saved). |
| `-More @{NAME='value'}` | Any other `VICTORY_*` setting. |
| `Play-VR.cmd -VREmu` / `-VRMode cinema` | VR without a headset / a flat screen in the room. |

**Keys:** mouse looks around after a click on the picture (F9 releases it); left
button fire, right button aim. WASD move, Shift/Enter = A, Space/X = X,
R/Backspace = B, F/Y = Y, Q/E bumpers, Z/C triggers, Tab/M view (map),
Esc/P menu, arrows d-pad, Ctrl L3, H R3; in a vehicle W/S are the pedals.
An XInput gamepad also works. After a first session `scripts\warm.ps1` prepares
the driver's pipelines ahead, so new scenes stutter less.

## Known problems

- Trees and palms flicker in some places (worst in towns); `-Trees` fixes it at a cost.
- Black patches on the ground: a fix is in (a slot shows a neutral texture until its copy is made), not yet confirmed in play.
- Not yet 30 fps in heavy scenes: the submitting thread and the card overlap badly.
- 32 GB of RAM needed; hitches of 0.2-0.9 s when a scene loads.
- Two pipelines are left out because AMD's shader compiler crashes on them; 29 pipelines made through two unimplemented device methods are not drawn.

## What is merged

- Base: [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX), built on [Marvisak/VIctory](https://github.com/Marvisak/VIctory) and [fxceless/victory-fork](https://github.com/fxceless/victory-fork).
- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD): the AMD shader-compiler crash guard; branch `rx9070xt`: RX 9070 XT and 16 GB fixes, texture uploads in the submission prelude, PC FidelityFX to 4K.
- [vitutu1/victory-perf](https://github.com/vitutu1/victory-perf): the loader hook that takes out the title's watchdog.
- [fxceless/victory-fork](https://github.com/fxceless/victory-fork) PR #927 by tippythetaidum: 16-bit buffer channels through unsigned twin views.
- **Own work:** the SteamVR mod; the fix for flickering light and black patches (a present waits for its own frame); the cause of trees flickering on shores; ray tracing on RDNA4; mouse look through the title's dead zone; keyboard pedals; a rays-miss mode; list objects released on a thread of their own; scripted keys for automated runs; the RX 9070 XT findings.

Measurements and the history of every change: [PORTING.md](PORTING.md) (Russian).

Build by hand: `cargo build --profile diag -p victory --features diagnostics` → `target\diag\victory.exe`.

License: GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE).

---

## По-русски

**Оптимизированный форк VIctory для видеокарт AMD Radeon с рабочей трассировкой лучей и VR-модом для SteamVR с видом от первого лица.** Запускает игру с Xbox Series прямо в Windows из вашей собственной копии. Файлов игры здесь нет.

- **Скорость:** на RX 9070 XT около 23 кадров в секунду в среднем и 26 в игре, без генерации кадров. В городе второй миссии 13–17.
- **Трассировка лучей работает:** все 53 программы построения структур для лучей переведены и работают на RDNA4. В тяжёлых сценах 14–15 кадров в секунду, вылетов нет.
- **VR-мод:** вид от первого лица с камерой на голове персонажа и его собственным телом, отслеживание головы. Контроллеры от Vive до Quest. Руль в машине: взяться обеими руками за грипы. Катсцены на большом экране.
- **Мышь и клавиатура:** мышь проходит через собственную мёртвую зону игры, поэтому мелкие движения не теряются. В машине W/S работают как педали.

**Установка:** скачайте ZIP или выполните `git clone`, затем дважды щёлкните `Install.cmd`. Он проверит ПК, соберёт рантайм, спросит папку с игрой и переведёт шейдеры. Играть: `Play.cmd`, с трассировкой лучей `Play.cmd -RayTracing`, в шлеме `Play-VR.cmd`. Без шлема можно попробовать `Play-VR.cmd -VREmu`.

**Нужно:** Windows 10/11 x64, видеокарта с Direct3D 12 и 12–16 ГБ видеопамяти, **32 ГБ оперативной памяти** и файл подкачки 32–48 ГБ.
