# GMFC rebuild — mechanics sheet

Sources: the original GMFC PRO 3.0.87 program (GMFC.exe, decompiled with the built-in
lifter — Ghidra's decompiler was not available on this Mac), its help file gmfc_en.chm
(text and screenshots) and its installer settings. "estimated" = looked for in the code
and the help but not found as a number; the value is a reasoned choice.

## Machine table (GMFC → Table configuration)

| value | default | source |
|---|---|---|
| steps per revolution (X, Y) | 48 | code defaults 0x41b980..0x41bc20; help screenshot confcnc_en.gif ("Default" table) |
| screw thread (mm) | 1.0 | same |
| steps lost on direction reversal | 0 | same |
| min time between steps, no accel (ms) | 5 | same |
| min time between steps, with accel (ms) | 5 | same |
| acceleration steps | 20 | code default 0x41baa4 (the help screenshot shows 100) |
| distance between wire supports (mm) | 1500 | code default 0x41b9e1 (the help screenshot shows 3000) |
| X travel / Y travel (mm) | 1000 / 500 | same |
| zero position X / Y (mm) | 0 / 0 | same |
| timer value (µs) | 500 | same; help timer_freq: 2000 Hz / 4000 Hz / 10 kHz |
| time for wire heating (s) | 10 | same; .cut example "T:10 ... time for heat to set up" |
| table file keys | Entraxe, AxesX, AxesY, TableInv, InterfChauf, Tempo, Chauffe, ArmVMax, ZeroX/Y/XD/YD, XNtour, XPas, XPasInvSens, XVmax, XVmaxAcc, XPasAcc (+XD/Y/YD), TypeInterf, VitesseInvSensX/Y, MargeBlocX/Z, InverseX/YRight/Left | strings at 0x514518.. used by 0x50e4f0.. |

Formulas
* **max axis speed (mm/s) = screw thread / (steps per rev × min time between steps [s])**
  48 steps, 1 mm, 5 ms → 4.1666 mm/s (matches the "4.16666" shown in the original dialogs).
* step size = thread / steps per rev.
* min time between steps must be a multiple of the timer value ("Motor speed on %2 not a multiple of %1 micro-seconds").
* lost steps = length difference × steps per rev / thread (help backdraft.htm).
* wire heat PWM period = 100 × timer period (help wire_heat.htm).
* emergency stop: at most 250 steps (help arret.htm).

## Foam types (GMFC → Foam management)

Fields: heat mode, min speed (mm/s), max speed S (mm/s), kerf at S (mm), kerf at S/2 (mm),
heat at min speed (0-100), heat at max speed (0-100).
File `<table>_foam.bd`: first line `V3`, then `name: mode vmin vmax kerfS kerfS/2 heat_min heat_max`
(`%s: %d %f %f %f %f %d %d`, writer 0x41dda0, reader 0x41c7d0). Mode 1 = fixed heat, 2 = computed heat
(0x45e9ee, 0x45f029). Old files: `V2` = `speed kerfS kerfS/2 heat`, `V1` = `speed kerfS kerfS/2` with heat 75.
Built-in foams when a table has no foam file (0x41cb5e): Depron 1/2/2/0.8/1.5/50/50,
Expanded polystyrene 2/1/4/0.8/1.5/30/70, Extruded Polystyrene 2/1/3.5/0.8/1.5/45/80.
Default current foam name "Poly expansé" (string 0x517258, registry default of TypeBloc in 0x437780).

Table file `<name>_table.bd` (reader 0x41be58, writer 0x41d4fd): `XVmax`/`XVmaxAcc` are times between
steps in ms, `Tempo` is the timer in ms, `TypeInterf` 0..5 selects the timer (0x420840: 500, 250, 100,
125 us, 4 = keep Tempo, 5 = 100 us). `ArmVMax`, `MargeBlocX`, `MargeBlocZ` are only stored by the original.

* **kerf line**: kerf(v) = K(S/2) + (K(S) − K(S/2)) × (v − S/2) / (S/2)  (help fixed_heat / kerf)
* **heat line** (computed heat): heat(v) = Hmin + (Hmax − Hmin) × (v − Vmin)/(Vmax − Vmin), clamped 0..100;
  heat < 2 % → error "Wire heat lower than 2%".
* computed heat: root kerf = K(S) whatever the speed; tip kerf = kerf line at S × (tip chord / root chord).
* fixed heat: root kerf = kerf(v_root), tip kerf = kerf(v_root × ratio).
* kerf calibration: Kreal = Ka + (Hp − Hm) (help kerf.htm).

## Project / panels

Panel fields (dialog "Panel Parameters"): foam thickness, span, sweep back, wing panel, different
root/tip, skin, dihedral (deg or mm with "Dihedral in degree"), X centered; per root/tip: airfoil,
chord, LE margin, TE margin, washout, basic height, camber %, thickness %, skin mm.
Defaults: foam 50, span 302 → shown 300 in tutorials (used 300), chord 150, basic height 25,
margins 0 (help Param_troncon_en.gif, rect3_en.gif). Default airfoil "NoName", 3.528 % camber,
11.724 % thickness (screenshot) — shape estimated (NACA-style camber at 40 %).
Block dimensions: Z = span, Y = foam thickness, X = max(sweep+chord+margins) (rect3: 150 chord + 10 + 10 → X 170).
Legend: "%s, %5.3f mm c, %5.3f mm s, %5.3f%%cmb, %5.3f%%thk" (string 0x51b3..; CT1Doc).
Colours (registry defaults in 0x437780): root/tip upper = red 0x0000ff, lower = green 0x00ff00,
messages green, errors red.
Washout pivot: trailing edge (estimated). Camber / thickness change: mean line and thickness
distribution scaled separately (estimated).

Leading edge: none / horizontal / X (alpha 45°, beta 45°, l 10, h1 8, h2 8 — dialog defaults in rect5_en.gif).
Trailing edge: upper-surface prolongation / mean-line / both / horizontal (profile toolbar).
Spars: up to 10, types lower/upper spar, lower/upper sole, lower/upper round, rudder and aileron
articulation; position % of chord (same % root and tip) or mm; l and e proportional/identical/independent.

## Cut (Cut → Panel cut)

* Wire progression: root and tip normalised to the same relative x stations; constant speed at
  root, tip speed = root speed × chord ratio (help wire_prog.htm).
* Axis positions: the straight wire through the root point (z_r) and tip point (z_t) is extended
  to the left (z = 0) and right (z = wire-support distance) axes.
* Segment time T = root length / root speed; axis speed = Δaxis / T; max cutting speed =
  min over segments of root length × vmax / Δaxis (point shown in green "Speed limit: ...").
* Free moves at the slowest axis' max speed; "Raise wire at max speed".
* Order: start at zero → heat (Hw, T = wire heating time) → up to TE height → to block →
  TE prolongation → upper surface TE→LE → LE cut → lower surface LE→TE → TE exit → back to zero
  (top first; reversed for bottom first). Block trimming and clearance as in tutorial tuto_TE.
* Foam cut (0x455c10): vertical cut tilted by height × tan(alpha); horizontal cut at Y; 3000 ms
  wait at the end (constant 3000.0 at 0x518da8).

## .cut script format (writer 0x432250)

```
F:<foam>            N:<table>          // comment
Hw:<heat %>         P:   (pause)
T:%f XG:%f YG:%f XD:%f YD:%f       (seconds, mm)
// VXG:%f VYG:%f VXD:%f VYD:%f     (with step details)
<interrupts> +YG +XG +YD +XD       (motor order YG, XG, YD, XD)
Rep: p%d, r%d                      (repeat compression; not emitted by the rebuild)
```
