# Pyromat board

A new board for the Pyromat gateway, ordered at JLCPCB and soldered by hand. General part choices and the fixes from v1.0 are in `next-board.md`.

## Status (2026-12-25)

The schematic is approved, all parts are placed, and the board is routed (2026-12-20, see "Routing"). On 2026-12-21 it got J6 and J7, holes for later RS-485 and RS-232 adapters, and was routed again (see "RS-485 and RS-232 headers"). The user's reviews changed the buttons, the space at USB-C and the WROOM's ground pad, and made the board smaller. A sanity check against the datasheets found no circuit errors; it moved three capacitors, added R16 and added routing notes (see "Sanity check"). On 2026-12-22 a check of placement and routing found nothing that must change; a second 3.3 V path to the ESP32 and a second ground via at U2 were added. On 2026-12-23 a last check before ordering found no errors either, and added C21 and C22 at the power switch (see "Last check"). On 2026-12-25 it got the Eder receiver, five parts that stay unfitted at the boiler (see "Receiver for the Eder"). The same day the user approved the routing by asking for the Gerber files, which are exported and checked (see "Gerber files"). The order list for all three boards is done (`order-list.md`). Boards and parts were ordered on 2026-12-27 (`order-list.md`). Next: solder and test the first board.

- **Tool:** EasyEDA Pro 4.1.128 with its command line client (`easyeda-pro`, guide: https://prodocs.easyeda.com/docs/cli-for-ai.md). Drawing a schematic, placement, autorouting, the rule checks, the netlist export, pictures (also in 3D) and the Gerber export work.
- **Where to work:** the local project `Documents\EasyEDA-Pro\projects\Pyromat Node`, with the editor in half-offline mode. Never in `SensorNodeC6`. Backups: `Documents\EasyEDA-Pro-backup-2026-12-20` (before the first write), `Documents\EasyEDA-Pro\Pyromat Node backup before routing 2026-12-20`, `Documents\EasyEDA-Pro\Pyromat Node backup before RS-485 2026-12-21` `… before RS-232 2026-12-21` `… before 3V3 strip 2026-12-22` `… before input caps 2026-12-23` and `… before Eder receiver 2026-12-25` (project and scripts each).
- **Scripts:** `Documents\EasyEDA-Pro\Pyromat Node scripts`. `pcb\layout.py` holds all positions. `pcb\open.sh`, `run.sh` and `shut.sh` open the project, write the layout with checks and a picture, and close it. `pcb\reroute.sh` routes the whole board again in the open project: hand routes from `manual.py`, autorouter settings from `route.py`, then via cleanup, pours, labels and the design check. C21 and C22 came later, with `schematic\add_caps.js` and `pcb\add_caps.sh`, which leave all other traces alone, and so did the Eder receiver, with `schematic\add_receiver.js`, `pcb\receiver.py` (its traces and their checks) and `pcb\add_receiver.sh`. `pcb\gerber.sh` exports the Gerber files. `reroute.sh` routes everything anew, so all checks would have to be repeated after it.
- **Pictures:** in the same `pcb` folder: `preview.png` (all parts and connections) and `placement-3d.png`; `routing-top.png`, `routing-inner1.png`, `routing-inner2.png` and `routing-bottom.png` from the editor; `route-top.png` and `route-bottom.png` drawn by script, with the pads; `j6-top.png`, `j6-bottom.png`, `j7-top.png`, `j7-bottom.png` `zoom-u4.png` and `zoom-receiver.png`, close-ups of the headers, the power switch and the Eder receiver.
- **What to reuse:** only `SensorNodeC6` was ever built. USB flashing works, LoRa probably too; 1-Wire is untested. The buck converter of the old Eder and Pyromat designs was never built.

Steps, each reviewed by the user before the next:

1. Schematic: done. The editor's netlist matches a separately written list of all 47 nets. Its rule check gives one warning, about the library's IPEX socket, which v1.0 already used.
2. Placement and board outline: done and checked (see "Placement" and "Sanity check"). The 3D-printed case comes after it.
3. Routing and design check: done (see "Routing"), approved. Gerber files: done (see "Gerber files"). Order list: done (`order-list.md`). The user uploads them, checks the JLCPCB preview and pays.
4. Order the minimum quantity, and fully test one board before soldering the rest. Test the buck converter first, without the ESP32. Solder the small parts first and the D-Sub last: F1, D1 and D2 sit right next to its 12 mm tall body.
5. Firmware: a `boards.toml` entry with the pins below, and `pyromat-gateway` switched to it. So far, the `pyromat` source has only been built for the S3.

## Schematic

Two pages: "Power and CAN" and "Node".

| ESP32-C6 pin | Use |
|---|---|
| IO0 | RS-485 DE (J6) |
| IO1 | sensor supply: low = off |
| IO2, IO3 | RS-485 TX, RX (J6) |
| IO4, IO5 | RS-232 RX, TX (J7) |
| IO6 | 1-Wire |
| IO8 | 10 kΩ pull-up, otherwise unused |
| IO9 | BOOT button |
| IO10, IO11 | CAN TX (through R16), CAN RX |
| IO12, IO13 | USB D−, D+ |
| IO15 | LED |
| IO16, IO17 | debug pins TX, RX |
| IO18, 19, 20, 21, 22, 23 | LoRa MISO, MOSI, SCK, CS, RST, DIO0 |

Added or changed while drawing:

- **IO8 pull-up:** IO8 must be high for flashing, and the chip has no pull-up there. v1.0 had one only because a 1-Wire bus was on that pin.
- **Sensor supply on by default** (100 kΩ pull-up on its enable pin), so the sensors work before the firmware can switch it.
- **1-Wire pull-up 2.2 kΩ** instead of 4.7 kΩ: left over from v1.0, and better for long cables.
- **118 kΩ made of 100 kΩ + 18 kΩ,** both left over. LCSC has only 200 of the single resistor.
- **100 nF, 100 V:** one at the converter's input, as its datasheet asks. A second one connects the D-Sub's metal shell to GND for interference only.
- **Debug pins:** four holes for 3.3 V, GND, TX and RX. They show the boot log and allow flashing if USB drops out, as on v1.0.
- **Second SD05** on the USB supply, against spikes when plugging in.
- **Test points:** 24 V, converter output, 3.3 V and GND.
- **R16, 0 Ω in CAN TX** (added by the sanity check): fitted, so the firmware can still acknowledge frames. Remove it, and the transceiver's TXD pull-up keeps the bus recessive: the node can never send. Worth doing if the ACK test in `plan.md` shows that other controllers acknowledge the boiler's frames.

## Placement

The board is 66 × 53 mm, seen from above with the D-Sub at the bottom. Free space doesn't help here: the board makes well under 1 W of heat, and the radio is about 20 mm from the converter. Positions are in mm from the bottom left corner.

- **Edges:** D-Sub and RJ11 at the bottom, so both cables leave the case on one side; they set the width. USB-C on the left.
- **Groups:** converter and CAN at the bottom left, the ESP32 above them. Power switch and 3.3 V regulator below the ESP32's right half. Radio at the right, with BOOT, LED and antenna socket below it, the debug pins above it.
- **For the case:**
  - M3 holes at (4, 4), (62, 4), (4, 49) and (62, 49), each with 7 mm kept free.
  - BOOT at (48.0, 23.4), its top 1.5 mm above the board. LED at (54.2, 26.6).
  - No metal washer on the screw at (62, 49): a 3.3 V trace passes 3.4 mm from its centre.
  - J6 (RS-485, not fitted) along the top edge, pins at x = 46.7 to 56.9, y = 50.6. Leave room there for a later adapter or its cable, and a way out for the pump's cable.
  - J7 (RS-232, not fitted) at the top left, pins at x = 9.7 to 17.3, y = 50.9. The same applies there.
  - The plugs' centres: D-Sub x = 23.5, RJ11 x = 49.7, USB-C y = 34.
  - They stick out past the edge: D-Sub 6.5 mm, RJ11 2.5 mm, USB-C 0.9 mm (the last two as on v1.0).
  - Tighten the D-Sub's hex screws with nuts, and let the case hold its flange, so cable forces don't reach the solder joints.
  - Closed, against wood-ash dust.
  - The parts are rated for 85 °C around them: check once at full fire that the spot behind the boiler stays well below, say under 60 °C.
  - EasyEDA has no 3D model of the WROOM: add its height by hand.
- **Capacitors at their pins:** C15 (EN) sits about 3 mm from the EN pin, against random resets. C10 sits right at U5's input, C21 and C22 at U4's two inputs.
- **USB-C:** at least 2 mm free between its pads and the next parts, for the soldering iron.
- **WROOM ground pad:** a via (0.4 mm hole) in each of its 9 small pads, and a 3.6 mm bare copper square below them on the bottom. Heat the square and feed solder there with flux: it runs up through the vias. It heats slowly, because the ground plane takes the heat.
- **Checked:** the editor's netlist still matches the plan (40 nets), and its design check reported only the missing traces.
- **Design rules:** set from JLCPCB's limits for 4 layers, with some reserve: traces and gaps at least 0.15 mm (default 0.2), vias 0.3 / 0.6 mm, 0.5 mm from copper to the board edge, 0.28 mm from holes to copper.
- **Changed footprints,** only inside `PCB1` (`fix_footprints.py`): USB-C pads 0.4 mm longer, test points 1.5 mm instead of 0.5 mm. After importing the schematic again, check that they're still there.
- **No room for the ESP32-C6-WROOM-1 (built-in antenna):** the user has enough WROOM-1U modules, and DigiKey sells them too.

## Routing (2026-12-20, again 2026-12-21, additions 2026-12-22 and 2026-12-23)

The critical parts are routed by hand (in `manual.py`), the rest by EasyEDA's autorouter around them. The design check finds no errors and no missing connections, and the netlist still matches the plan (47 nets).

- **Layers:** traces on top and bottom; inner 2 has only three short traces, the 3.3 V strip and the Eder receiver's output. Inner 1 is a solid GND plane without traces. Top, inner 2 and bottom are filled with GND too.
- **Widths:** 24 V, SW and 5 V 0.5–0.8 mm, narrowed to 0.25 mm only right at the 0.5 mm pins of U4 and U5. 3V3 0.4 mm, CAN 0.25 mm, other signals 0.2 mm. At least 0.2 mm between copper of different nets.
- **3.3 V strip on inner 2:** 2 mm wide, from U5 below U6 to C12, C14 and the ESP32, with two vias at each end, so one bad via can't cut the supply. The autorouted path (four single vias in a row, past R10, R9 and C13) stays as a second one.
- **Protection parts sit in the path** (plug, then diode, then chip): 24 V runs D-Sub, F1, TP1, D1, C4, C5, U2. CAN runs D-Sub, D2, U1. USB runs through U3's pins to R7/R8, 1-Wire through D4 to R14.
- **Converter (U2), as in TI's layout example:** short SW trace (0.6–0.8 mm). GND vias right at C5, C4 and C7, and two under U2 for its GND pin: the GND plane closes the input loop. The feedback runs from C7 on the bottom layer, below the GND plane, to R2. The 5 V power path to U4 has its own via, apart from the feedback.
- **CAN:** CAN-H goes around the right side of D-Sub pin 2, so both CAN traces reach D2 and U1 without crossing. D2's GND via sits under its body. CAN-L reaches R1 on the bottom, straight from the D-Sub pin.
- **Under U6 and U7:** no traces on the top layer (keep-out areas). The USB-C body has none on any layer.
- **LoRa's SPI traces** cross between U6 and U7 with short hops to the bottom.
- **Antenna trace** from U7 to J4: straight, about 1.5 mm between the pads, 14 mil wide (50 Ω on the JLC04161H-7628 stackup), with GND all around.
- **Vias:** 185, all 0.3 / 0.6 mm except the 9 in U6's ground pad (0.4 / 0.7 mm). 119 are GND: at the GND pads, plus stitching vias about every 5 mm, which tie the outer GND areas to the plane. None sit in a pad, except the 9 in U6's ground pad.
- **Thermal reliefs (spokes, 0.25 mm)** on every GND pad in a GND area, through-hole pins included (D-Sub pin 3, RJ11, USB-C shell, J3, J6, J7). Otherwise the copper takes the iron's heat and the joints come out cold.
- **Regulators (U5, U8):** GND copper around them for the heat.
- **Labels** placed again, clear of the vias. Only C5, C8, C12, R9 and SW2 print over one: there was no other spot next to their part.
- **Not fitted:** R1, J3, J6, J7 and, at the boiler, the Eder receiver. Routed anyway.

For the order:

- **Vias covered** by solder mask: vias sit about 0.5 mm from the USB-C pads, and solder must not run into them. JLCPCB now only offers "plugged" for that (2026-12-27): covered, and the hole filled with solder mask ink. That's fine for the 0.3 mm vias. The nine 0.4 mm vias in U6's ground pad must stay open, because the solder has to flow through them. The Gerber files leave them open on both sides, and JLCPCB [doesn't fill such vias with ink](https://jlcpcb.com/help/article/pcb-via-covering); a remark in the order says it again. If they get filled anyway, leave the ground pad unsoldered: Espressif allows that, and GND also goes through U6's pins.
- **Stackup:** the editor still has its default layer thicknesses. They don't go into the Gerber files, but choose JLC04161H-7628 ("Specify Stackup") when ordering: the antenna trace's width assumes it. JLCPCB's pages name no surcharge for it (checked 2026-12-20), and their "no requirement" 4-layer stackup lists the same layers. Confirm in the quote.
- **Preview:** check that it shows 4 copper layers (top, inner 1, inner 2, bottom). Thickness 1.6 mm.

The autorouter doesn't see through-hole pins or mounting holes, and puts vias into large SMD pads. So `reroute.sh` routes those spots by hand and deletes such vias (`padvias.py`), and the design check must pass after every run.

## RS-485 and RS-232 headers (2026-12-21)

The heating pump next to the boiler (Grundfos MAGNA3, the model before the one with Bluetooth) can be read over Modbus RTU with its CIM 200 module. The module costs about 300 €, so it waits. J6 keeps the option open without another board.

- **J6:** 5 holes, not fitted, right above J3. Pins 1–4 line up with J3's: 3V3, GND, TX (IO2), RX (IO3), then DE (IO0). One row of pin names below J3 serves both headers. On the silkscreen: "J6 RS485" and "DEBUG … J3".
- **Pins:** IO2 and IO3 sit right next to J6. IO0 for DE: not a strapping pin, and the board has no 32 kHz crystal on it.
- **J3 moved** down 0.4 mm (to y = 47.6) to make room.
- **Routing, by hand in `manual.py`:** TX on top between the two headers (TXD0 runs there too), RX on the bottom between them, and 3V3 from J3.1 on inner 2. The autorouter had run RX diagonally between J3's pins, which it doesn't see. DE is autorouted: under U6 on the bottom, then on top along the board's top edge.
- **The adapter, later:** a 3.3 V RS-485 transceiver with a failsafe receiver, a surge diode on A and B (e.g. SM712), 120 Ω on a solder jumper, a screw terminal for A, B and GND, and a pull-down on DE (10 kΩ or less), so the transceiver listens while the ESP32 boots. Many ready-made modules use the 5 V MAX485: only a 3.3 V one fits.
- **Firmware, later:** a Modbus RTU master that sets DE around each request, and the pins in `boards.toml`. The register list is in Grundfos's CIM 200 Modbus "functional profile".
- **J7 (RS-232):** 4 holes, not fitted, at the top left above C12, in J3's order: 3V3, GND, TX (IO5), RX (IO4). On the silkscreen: "J7 RS232" to its right; no room for pin names. The board title shrank to 1.0 mm and moved right to make room.
- **Why IO4 and IO5:** the C6 has two normal UARTs and a low-power one, whose pins are fixed on IO4 and IO5. So J6 and J7 both work even if the log keeps a normal UART for J3. They are strapping pins, but only for the SDIO slave mode, which this board never uses, so an adapter on them doesn't disturb booting.
- **J7's routing, by hand:** 3V3 from C12 on top between C12's pads and J7's; TX and RX through a via each right next to U6, then on the bottom up to J7. J7's outline comes 0.7 mm close to the board edge (its pads 1.3 mm): `layout.py` allows that for J7 only, since C12 below leaves no more room.
- **The RS-232 adapter, later:** a MAX3232 board running from 3.3 V (its charge pump makes the RS-232 voltages). RS-232 needs no direction pin. Never on the SensoStar (see `next-board.md`).

## Receiver for the Eder (2026-12-25)

The same circuit board also serves as the Eder gateway (`eder-board.md`). Five parts read the Eder's RS-232 data line without an RS-232 chip. For the boiler they stay unfitted; for the Eder, the CAN parts U1, D2, C2 and R16 do. The silkscreen lists both groups at the bottom right.

| Part | Value | Between |
|---|---|---|
| R17 | 22 kΩ | D-Sub pin 1 (net `RS232_IN`) and the base (net `RX_BASE`) |
| R18 | 10 kΩ | base and GND |
| D5 | 1N4148W, SOD-123, C81598 | cathode (pin 1, at the printed bar) at the base, anode at GND |
| Q1 | MMBT3904, SOT-23, C20526 | 1 = base, 2 = emitter at GND, 3 = collector at `RS232_RX` (J7 pin 4, IO4) |
| R19 | 4.7 kΩ | `RS232_RX` and 3V3 |

- **Why D-Sub pin 1:** it's the only pin the boiler leaves unused (see "Measured"), and it's far from the 24 V on pins 8 and 9.
- **Where:** one column between the D-Sub and the RJ11, x = 41.2 (D5: 41.55), from bottom to top R17, R18, D5, Q1, R19 (y = 2.3 to 12.2).
- **Traces, by hand:** `RS232_IN` on the bottom from D-Sub pin 1 to R17. `RS232_RX` on inner 2, 43 mm long, to the via that already joined IO4 and J7: slow enough at 38,400 baud. 3V3 on the bottom from the trace at R11.
- **GND vias:** three stitching vias were under the new parts and had to go. Two new ones sit at the parts.
- **Labels:** R17, R18, D5 and J1 are printed under the D-Sub, for lack of room. Solder the D-Sub last.
- **J7 is unchanged.** Its TX pin (IO5) is for a later adapter that sends to the Eder (see "Later: sending to the Eder" in `eder-board.md`).
- **Checked:** design check without errors, netlist matches the plan, all 614 older trace pieces unchanged, at least 0.24 mm between the new traces and other traces, vias and pads. The exported Gerber files from before and after differ only at the new parts, their traces and their labels.

## Sanity check (2026-12-20)

Checked against the datasheets of the LMR51610, TCAN3413, LM66200, ESP32-C6 and WROOM-1U, with long-term reliability in mind. No circuit errors.

- **Converter:** the X version switches at 400 kHz. 33 µH, 22 µF / 25 V and 118 k / 22.1 k are TI's values for 5 V at that frequency. VREF is 0.8 V ±1.5 %, so 5.07 V, and at most about 5.3 V with tolerances and light load: under the 5.5 V of the LM66200 and RT9080. EN may be tied to VIN, VIN takes up to 70 V, and a short makes it pause 150 ms and retry.
- **CAN:** TXD and STB have built-in pull-ups, STB low means normal mode. So the bus stays quiet while the ESP32 boots, and a TXD stuck low frees the bus after 1.2–4 ms. Unpowered, the bus pins draw nothing.
- **Plugging in while the boiler runs:** if the 24 V pin touches before GND, D2 still doesn't conduct, because it's a 24 V part.
- **LM66200:** ON has no internal pull, so it must be tied (it is, to GND = on). ST is open drain and may stay open.
- **ESP32:** EN 10 kΩ + 1 µF is Espressif's recommendation. IO8 floats by default, so R10 is needed. IO15 is only read with an eFuse burnt, so the LED's pull-down is harmless.
- **Current:** Wi-Fi sends at up to 382 mA and LoRa at about 120 mA: together about 0.5 A of U5's 0.6 A, and only in debug mode (Espressif asks for at least 0.5 A). At 24 V that's 0.13 A at most, normally about 15 mA.
- **Failures stay safe:** a short on the 24 V side (cracked capacitor, dead diode or converter) trips F1, so the boiler's supply is never overloaded.
- **Changed:** C10 moved next to U5's input, C15 and C13 swapped, R16 added (see "Schematic"), routing notes added (now built, see "Routing"). R16 sits between C2 and the WROOM; U1's TXD is now the net CAN_TXD.

## Footprint check (2026-12-22)

The library footprints were compared with the manufacturers' drawings: pad positions, pin order and pin names. No errors found.

- **Same footprint as on the built v1.0:** WROOM, SX1276, USB-C (pads only made longer), RJ11, IPEX, LM66200, SMAJ33A. The WROOM, USB-C and IPEX were compared with their drawings on 2026-12-23.
- **D3 and D4 (SD05):** the library numbers the pins the other way round than the datasheet (there, pin 1 is the cathode), but the wiring and the printed bar are right. Go by the cathode, not the pin number: it belongs at the bar, on VBUS (D3) and the 1-Wire line (D4). The datasheet's picture shows no mark on the part: if there is none, find the cathode with a multimeter's diode test. Backwards, D3 shorts the USB supply and D4 the 1-Wire line.

## Last check (2026-12-23)

Everything once more before ordering, this time on the finished board file and on exported Gerber files: circuit, pins, nets, footprints, gaps, holes and GND areas. No errors found.

- **Added: C21 and C22,** 1 µF at each input of the power switch U4, as on the temp-station board. TI wants them close to the chip. The nearest capacitors were 13 mm (converter) and 25 mm (USB) away, now they're about 2 mm away.
- **C19: solder 10 µF instead of 1 µF.** The regulator U8 needs at least 1 µF at its output even after tolerances, and a 1 µF capacitor can fall below that. Same footprint. The schematic still says 1 µF.
- **Printed pin numbers at the D-Sub** stand upside down: with the D-Sub at the bottom, the 9 looks like a 6. Pin 9 (24 V) is the left one in the row of four.
- **Holes for plastic pegs** (RJ11, USB-C): GND copper ended 0.15 mm from them, and JLCPCB wants 0.2 mm. Fixed on 2026-12-25, see "Gerber files".

## Gerber files (2026-12-25)

For all three new boards, in `Documents\EasyEDA-Pro\Gerber 2026-12-25`: one ZIP per board to upload at JLCPCB as it is, and pictures of both sides drawn from it.

| Board | Size | Layers | Thickness |
|---|---|---|---|
| Pyromat Node (also the Eder's) | 66 × 53 mm | 4 | 1.6 mm |
| Temp Node | 92 × 33 mm | 4 | 1.6 mm |
| Heatmeter Node | 27 × 56 mm | 4 | **1.2 mm** |

- **Choose by hand when ordering,** since the files don't contain it: thickness, the 7628 stackup, and the via covering ("plugged", see `order-list.md`, part 3).
- **Checked on the ZIPs themselves:** the connections, rebuilt from copper and holes alone, match every net of the editor (no break, no short). All holes are there, all pads are free of solder mask, the vias are covered, and the text on the back reads the right way round. The editor's design check finds 0 errors.
- **Every via is in two drill files.** EasyEDA does that on purpose: the second one is for JLCPCB.
- **More space at the plastic pegs** (2026-12-25), so JLCPCB has no reason to ask: round no-copper areas on all layers keep GND 0.35 mm from the pegs of the RJ11 jacks and the cell holder. At the USB-C pegs it's 0.21 mm, because the socket's own pads are the nearest copper there. Its two GND pads are 0.05 mm shorter for that, at the end under the socket. Traces, vias and nets are unchanged. Backups: `Documents\EasyEDA-Pro\… Node backup before peg gap 2026-12-25`.
- **If a board gets routed again,** `reroute.sh` deletes the no-copper areas: run `pegs.js` afterwards, with `pegs_Pyromat.json` or `pegs_Temp.json`. If the schematic is imported again, check that the two pads are still short; if not, run `usb_pads.py` with the project closed, then refill GND. All in `Gerber scripts`.
- **EasyEDA Pro 4.1.140** (2026-12-23) fixes two bugs of 4.1.128 that could have hit these files: holes shifted in the Gerber export, and GND too close to holes. Checked in the three ZIPs on 2026-12-27: neither did. All holes sit within 0.001 mm of their pads or footprints, and copper keeps at least 0.2 mm from peg and mounting holes, 0.3 mm from all others. So no new export is needed before ordering; update the editor afterwards.
- **After a change to a board:** export again with `Documents\EasyEDA-Pro\Gerber scripts\export.sh <Pyromat|Temp|Heatmeter> <empty work folder>`. It works on a copy, runs all these checks and takes about 30 s.

## Decided

- **Job:** read the boiler's CAN bus (listen-only) and send over LoRa. Plus one 1-Wire port for DS18B20s near the boiler.
- **Always on, never a battery.** So no charger, battery connector or voltage divider.
- **Place:** in a 3D-printed case at the back of the boiler, on the existing D-Sub 9 cable. The board size is free.
- **CAN and power:** D-Sub 9 socket on the board edge. A buck converter makes 5 V from the cable's supply; USB works too, and the LM66200 picks one.
- **CAN transceiver:** a 3.3 V type. Footprint for a 120 Ω termination, not fitted: the boiler and its cable each have an end resistor (see "Measured"). Wire its TX to the ESP32 too, although the node only listens: if no other controller acknowledges the boiler's frames, the node has to, and then that's only a firmware change. R16 in that line can cut it later.
- **Antenna:** inside the case, on the IPEX socket.
- **RS-485 header J6,** holes only: to read the Grundfos MAGNA3 next to the boiler over Modbus RTU later. **RS-232 header J7,** holes only, for a later RS-232 device (see "RS-485 and RS-232 headers").
- **Debug mode over Wi-Fi** (step 10 in `plan.md`): a small 2.4 GHz antenna on the WROOM-1U's own socket, and a 22 µF capacitor next to the ESP32 for Wi-Fi's current peaks.
- **Case:** no buttons or light guides. BOOT sits under a 3 mm hole in the lid, to press with a pen. The LED sits under a spot where the lid is only about 0.6 mm thick, so it shines through. RESET stays inside: unplugging the cable restarts the node too.
- **Sensor port:** RJ11 jack, with v1.0's pinout so the daisy-chain boards fit, but 3.3 V instead of 5 V, and 100 Ω plus an ESD diode on data.
- **Regulators:** RT9080 for the main 3.3 V, a second one for the switched sensor supply.
- **LED:** WS2812B-2020-V6.
- **Buttons (BOOT and RESET):** XKB TS-1187A, 5.1 × 5.1 mm and 1.5 mm tall, soldered on the surface with four legs. v1.0's were tiny and flimsy, and the 6 × 6 mm Omron B3F (first choice) looked too big on the board. Its pins 1–2 and 3–4 are joined inside: the circuit uses pins 1 and 4, which sit on opposite corners.
- **PCB:** 4 layers, 0805 resistors and capacitors, parts on one side.

## Parts

How many to order for all boards together, with newer stock and prices: `order-list.md`.

**Left over** (from v1.0 or bought before): ESP32-C6-WROOM-1U, SX1276 modules, USB-C, plenty of RJ11 jacks, resistors and capacitors, 868 MHz and 2.4 GHz antennas. Plenty of IPEX sockets, but only one LM66200: enough for the first board.

**To order at LCSC** (JLCPCB's parts supplier), stock and smallest pack checked on 2026-12-23. Check again before ordering.

| Part | LCSC | Package | Stock | Pack |
|---|---|---|---|---|
| Buck converter LMR51610XDBVR | C20539658 | SOT-23-6 | 3,807 | 1 |
| Coil 33 µH, 2 A (YSPI0630A-330M) | C497874 | 7.1 × 6.6 mm | 7,060 | 5 |
| Input capacitor 4.7 µF, 100 V | C697607 | 1210 | 84,860 | 5 |
| Capacitor 22 µF, 25 V (converter output, and next to the ESP32) | C6119968 | 1206 | 186,640 | 10 |
| Feedback resistor 22.1 kΩ | C17552 | 0805 | 8,500 | 100 |
| Resettable fuse 0.2 A, 60 V | C47753339 | 1210 | 78,290 | 10 |
| Surge diode SMAJ33A | C86820 | SMA | 17,480 | 10 |
| CAN transceiver TCAN3413DR | C22433320 | SOIC-8 | 1,093 | 1 |
| CAN ESD diode NUP2105LT1G | C14486 | SOT-23 | 194,200 | 10 |
| D-Sub 9 socket, right angle (DS1037-09FNAKT74-0CC) | C75749 | through hole | 6,990 | 1 |
| Power switch LM66200DRLR | C3235556 | SOT-583 | 36,775 | 5 |
| 3.3 V regulator RT9080-33GJ5 (2 per board) | C841192 | TSOT-23-5 | 3,660 | 5 |
| LED WS2812B-2020-V6 | C52917434 | 2 × 2 mm | 916,635 | 5 |
| Button XKB TS-1187A-B-A-B (2 per board), JLCPCB Basic part | C318884 | 5.1 × 5.1 mm | 313,640 | 20 |
| USB ESD protection USBLC6-2SC6 | C7519 | SOT-23-6 | 39,645 | 5 |
| ESD diode SD05 (1-Wire and USB supply) | C502527 | SOD-323 | 639,280 | 20 |
| Capacitor 100 nF, 100 V (2 per board) | C28233 | 0805 | 945,670 | 10 |
| 10 kΩ (3 per board) | C17414 | 0805 | 24,706,900 | 100 |
| 0 Ω (R16), JLCPCB Basic part | C17477 | 0805 | 2,508,100 | 100 |
| 100 Ω, 22 Ω (2 per board) | C17408, C17561 | 0805 | over 370,000 each | 100 |

- **Order soon:** within three days, the stock of the converter fell from 24,587 to 3,807, and that of the CAN transceiver from 2,170 to 1,093. On 2026-12-24 only 2,252 converters were left.
- **For all three new boards together** (this one, `temp-station-board.md`, `heatmeter-board.md`), one set takes 5 RT9080 and 2 LM66200. A pack of 5 RT9080 leaves no spare: take two. A second Pyromat board for the Eder (`eder-board.md`) takes 1 more LM66200, 1 or 2 more RT9080, and one more of everything else except the CAN parts.
- **Cost (LCSC prices on 2026-12-20, before shipping and VAT):** the smallest packs of the parts above come to about $10.60 without the LM66200, which is $1.90 for 5. One spare each of the three parts sold singly (converter, transceiver, D-Sub) adds about $2.10. The 2.4 GHz antenna is left over, so it's no longer on the list (it was KH-FPC2.4G-1.13IPEX-240, C4943394, $0.66).
- **Check the leftovers:** per board 3 × 100 kΩ, 1 × 18 kΩ, 1 × 2.2 kΩ, 2 × 5.1 kΩ, 6 × 100 nF, 6 × 1 µF, 4 × 10 µF (one of them as C19), 1 × 22 µF (0805).
- **Scarce leftovers:** LCSC has no ESP32-C6-WROOM-1U at all, and only 71 of the SX1276 module (C718834, about $8). Other leftovers are in stock there (RJ11 jack C189737: 650).
- **If the WROOM-1U runs out:** buy it elsewhere (DigiKey has the N4 and N8). The WROOM-1 with built-in antenna no longer fits the board.

## Measured (2026-12-20 and 2026-12-27)

- **D-Sub 9:** the board gets a socket (holes), like the old one. The boiler has a socket too, so the cable has pins at both ends.
- **Pinout,** traced on the old board: 2 = CAN-L, 3 = GND, 7 = CAN-H, 9 = +24 V. This is the usual CAN pinout.
- **The boiler's manual says the same** (terminal X15): 2 = CAN-L, 7 = CAN-H, 3 + 6 = CAN GND, 8 + 9 = 24 V plus, 4 + 5 = 24 V minus, 1 = unused. The [forum thread](https://www.holzheizer-forum.de/forum/thread/55272-k%C3%B6b-pyromat-eco-4-visualisierung/) names pins 8 and 5 for the supply, which is the same pinout.
- **Checked at the boiler's socket on 2026-12-27:** 24 V from pin 9 to pin 3 and to pin 5, CAN-H 3.0 V and CAN-L 1.88 V against pin 3. With the boiler off, each of the pairs 3–5, 4–5, 3–6 and 8–9 has about 0.5 Ω.
- **The cable is homemade** and only has the wires the old board used: 2, 3, 7 and 9, plus the end resistor. The new board needs the same four. Anything on another pin would first need a new wire in the cable.
- **Pin 3 is enough as GND:** the boiler joins CAN GND and 24 V minus. So the board leaves pins 4, 5, 6 and 8 open. Pin 1 only gets the Eder receiver, whose parts stay unfitted at the boiler.
- **Supply:** 24 V at idle. An old manual allows a wider range. Other owners also run their boards from it; nobody knows its maximum current.
- **End resistors:** 120 Ω in the boiler, about 100 Ω in the cable, together the 54 Ω measured on 2026-12-20. So R1 stays empty **as long as this cable is used**. With another cable that has no resistor inside, fit R1 (120 Ω).

## Why these parts

- **Buck converter: LMR51610X,** 4–65 V in, 1 A, visible legs, no external diode. Its datasheet gives 33 µH, 22 µF and 118 kΩ / 22.1 kΩ for 5 V.
- **Input protection:** a fuse, then an SMAJ33A surge diode, which limits spikes to about 53 V. An overvoltage has already destroyed the boiler's own board once. The input capacitor has to take that too, so 100 V instead of the leftover 50 V ones.
- **CAN transceiver: TCAN3413** instead of the SN65HVD230 (VP230), which the user's old design used (confirmed 2026-12-20). Its bus pins survive ±58 V, those of the SN65HVD230 only −4 to 16 V, and the same plug carries 24 V. Pins 5 and 8 differ: VIO to 3.3 V, STB to GND.
- **CAN protection:** a NUP2105L ESD diode on CAN-H and CAN-L.
