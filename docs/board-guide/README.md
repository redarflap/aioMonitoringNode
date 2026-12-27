# Board guide

What each group of parts on the new boards does, and what to check. State of 2026-12-25, taken from the finished schematics and layouts.

| File | What's in it |
|---|---|
| [pyromat.md](pyromat.md) | Pyromat board, and the same board as Eder gateway |
| [temp-station.md](temp-station.md) | Temp-station board |
| [heatmeter.md](heatmeter.md) | Heat meter board |
| [shared.md](shared.md) | Groups that sit on several boards: USB, power switch, 3.3 V, ESP32, buttons, LoRa, 1-Wire, LED, headers |

**How to use it:** open the file of your board. It starts with a map: every part carries the number of its group. The table below the map says what each number is and where it's explained.

The same name means different parts on different boards. J4 is the antenna on the Pyromat board, a sensor jack on the temp station and the meter plug on the heat meter board. So always look at the right board's map.

Why things were decided this way is in the longer files: [pyromat-board.md](../pyromat-board.md), [temp-station-board.md](../temp-station-board.md), [heatmeter-board.md](../heatmeter-board.md), [eder-board.md](../eder-board.md).

## Before you order

The circuits and layouts are checked. These points need your hands or eyes:

- [x] **Leftovers:** enough of everything, checked on 2026-12-27 ([order-list.md](../order-list.md), part 1).
- [x] **Boiler plug:** measured on 2026-12-27, matches the board and the boiler's manual ([pyromat-board.md](../pyromat-board.md), "Measured").
- [ ] **Radio for the heat meter board:** at most 3 mm high. Yours measured 2 mm.
- [ ] **18650 cell:** a normal Li-ion cell (full at 4.2 V, not LiFePO4), 65 mm long, without its own protection circuit.
- [ ] **RJ11 cables:** straight ones, not crossed. Test: hold both plugs side by side, clips facing the same way. The left contact of one must beep to the left contact of the other.
- [x] **JLCPCB form** (ordered on 2026-12-27): 4 layers, 1.6 mm, but **1.2 mm for the heat meter board** ([order-list.md](../order-list.md), part 3).

The Eder is checked too (2026-12-27): the board fits, and its plug supplies 11.2 V.

## Rules for every board

1. **Power parts first.** Solder the supply, measure it, and only then add the ESP32 and the radio. A wrong voltage kills both.
2. **Before the first power-up,** measure the resistance from 3.3 V to GND. It may start low and climb while the capacitors charge, but it must not stay near 0 Ω.
3. **Use a lab supply with a current limit** (about 0.1 A) for the first test, not the boiler or a cell.
4. **Chips have a dot** at pin 1, and so does the print on the board.
5. **Capacitors have no print.** Take out only one value at a time. The 100 V types look like the 50 V ones.
6. **Resistors have a 4-digit code:** three digits, then the number of zeros. 1002 is 10 kΩ. Easy to mix up: 2212 is 22.1 kΩ, 2202 is 22 kΩ.
7. **SD05 diodes:** the side with the bar (cathode) goes to the printed bar. If yours have no bar, use the multimeter's diode test: it shows about 0.7 V when the **black** probe is on the cathode. Backwards, the diode shorts its line to GND.

## What can't be tested yet

The firmware still lacks these, so don't look for a fault in the board:

- **Pins of the new boards:** each needs its entry in `boards.toml` before you flash the node's firmware.
- **Status LED:** there's no code for it yet, so it stays dark.
- **Sensor supply of the temp station:** nothing switches it on yet, so its sensors get no power. [temp-station.md](temp-station.md#11-sensor-supply-and-the-3-buses) shows how to test it by hand.
