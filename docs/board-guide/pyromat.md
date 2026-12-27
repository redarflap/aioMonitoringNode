# Pyromat board (and Eder gateway)

Sits behind the wood boiler, listens to its CAN bus and sends the values over LoRa. It runs from the 24 V in the boiler's cable. The same circuit board, with a few other parts fitted, reads the Eder: see [Eder version](#eder-version).

![Map of the Pyromat board](img/pyromat-map.png)

| No. | Group | Parts | Explained in |
|---|---|---|---|
| 1 | Boiler plug and input protection | J1, F1, D1, C1, TP1 | [below](#1-boiler-plug-and-input-protection) |
| 2 | CAN bus | U1, D2, R16, C2, C3, R1 | [below](#2-can-bus) |
| 3 | 24 V to 5 V converter | U2, L1, C4–C7, R2–R4, TP2 | [below](#3-24-v-to-5-v-converter) |
| 4 | Eder receiver | Q1, D5, R17–R19 | [below](#4-eder-receiver) |
| 5 | USB | J2, U3, D3, C8, R5–R8 | [shared](shared.md#1-usb) |
| 6 | Power switch | U4, C9, C21, C22 | [shared](shared.md#2-power-switch) |
| 7 | 3.3 V regulator | U5, C10, C11, TP3, TP4 | [shared](shared.md#3-33-v-regulator) |
| 8 | ESP32 | U6, C12–C14 | [shared](shared.md#4-esp32) |
| 9 | Start-up and buttons | SW1, SW2, R9, R10, C15 | [shared](shared.md#5-start-up-and-buttons) |
| 10 | LoRa radio | U7, J4, R11, C16, C17 | [shared](shared.md#6-lora-radio) |
| 11 | 1-Wire sensor port | J5, U8, D4, R12–R14, C18, C19 | [shared](shared.md#7-1-wire-sensors) |
| 12 | Status LED | LED1, R15, C20 | [shared](shared.md#8-status-led) |
| 13 | Headers, stay empty | J3, J6, J7 | [shared](shared.md#9-headers-for-later) |

## Order of soldering and testing

1. **Converter:** F1, D1 and group 3. Feed 24 V (limit 0.1 A) into the empty holes of J1: plus into pin 9, minus into pin 3. TP2 must show about 5.1 V.
   - Seen from above with J1 at the bottom, pin 9 is the left hole in the row of four, and pin 3 the middle one in the row of five. The printed numbers are upside down, so the 9 looks like a 6.
2. **3.3 V:** groups 5, 6 and 7. TP3 must show 3.3 V, once from USB alone and once from 24 V alone.
3. **ESP32:** groups 8 and 9. Flash it.
4. **The rest:** radio, CAN, sensor port, LED.
5. **D-Sub J1 last.** It's 12 mm tall, and F1, D1 and D2 sit right next to it.

| Measure against GND (TP4) | Good |
|---|---|
| TP1, "24V" | same as the input |
| TP2, "5V" | 4.9 to 5.3 V |
| TP3, "3V3" | 3.2 to 3.4 V |
| C19, sensor supply | 3.2 to 3.4 V |

## Groups 1 and 2: the boiler's cable

![Boiler plug and CAN schematic](img/pyromat-boiler-plug-can.png)

### 1. Boiler plug and input protection

**What it does:** J1 brings in 24 V and the CAN bus. F1 is a fuse that resets itself: a short on our board can't overload the boiler's supply. D1 limits voltage spikes to about 53 V. C1 connects the plug's metal shell to GND, but only for interference.

**Check:**

- [ ] D1's bar faces TP1. Backwards, it shorts the 24 V.
- [ ] C1 is a 100 V type, the same as C5.
- [ ] 24 V arrives at TP1. If not: F1 may have tripped. Unplug, look for the short, let it cool.
- [ ] J1's two hex screws are held by nuts, so pulling the cable doesn't strain the solder joints.

### 2. CAN bus

**What it does:** U1 translates between the bus and the ESP32. D2 catches spikes on the two bus wires. The node only listens. R16 is a bridge in the sending line: take it out, and the node can never send, whatever the firmware does.

**Check:**

- [ ] **R1 stays empty** with today's cable: one end resistor is in the boiler, the other in the cable. With a cable that has none (about 100 Ω between its pins 2 and 7 means it has one), fit R1, 120 Ω.
- [ ] With the cable unplugged, measure between pins 2 and 7 of J1: neither a short nor about 120 Ω, but thousands of ohms or more.
- [ ] U1's dot is at pin 1.
- [ ] R16 is fitted for now.
- [ ] On the boiler, next to the old gateway: the log counts frames without errors, and the old gateway keeps working. The full test is in [plan.md](../../plan.md), under "Open hardware checks".

## 3. 24 V to 5 V converter

![Converter schematic](img/pyromat-converter.png)

**What it does:** U2 switches the 24 V on and off very fast, and L1 and C7 smooth that into 5 V. This wastes far less heat than a simple regulator. R2, R3 and R4 set the voltage: 5.07 V. C4 and C5 steady the input, C6 drives the switch inside U2.

This circuit is new, never built before. **Test it alone, before U4 and U5 are soldered:** both are made for at most 5.5 V.

**Check:**

- [ ] C4 and C5 are the 100 V types, because spikes can reach 53 V.
- [ ] C7 is the bigger 22 µF one (1206 size, 25 V), not the 0805 one for C9.
- [ ] R2 = 100 kΩ (1003), R3 = 18 kΩ (1802), R4 = 22.1 kΩ (2212). A mix-up gives a wrong voltage.
- [ ] TP2 shows 4.9 to 5.3 V, and stays there when you turn the input from 12 to 30 V.
- [ ] Without anything behind it, it draws almost no current, and U2 and L1 stay cool.

## 4. Eder receiver

![Eder receiver schematic](img/pyromat-eder-receiver.png)

**What it does:** reads the Eder's serial data line. RS-232 swings between about +10 V and −10 V, too much for the ESP32. The transistor Q1 turns that into 0 V and 3.3 V. R17 limits the current, D5 takes the negative half, R19 pulls the output up.

**Boiler version: leave all five parts off** (Q1, D5, R17, R18, R19).

The checks are in the next section.

## Eder version

| | Parts |
|---|---|
| Fit in addition | Q1, D5, R17, R18, R19 |
| Leave off | U1, D2, C2, R16 (the CAN parts), and R1 as always |
| Fit as on the boiler's board | everything else, also the RJ11 jack J5 and group 11, for a DS18B20 later |

The board print at the bottom right lists the same.

| Eder pin | Wire | Goes to |
|---|---|---|
| 1, plus | white | J1 pin 9 |
| 2, data from the Eder | yellow | J1 pin 1 |
| 3, data to the Eder | green | nothing, insulate it |
| 4, GND | brown | J1 pin 3 |

**Check on the bench:**

- [ ] D5's bar is at the printed bar, on the side of the RJ11 jack.
- [ ] R17 = 22 kΩ (2202) and R4 = 22.1 kΩ (2212) aren't swapped.
- [ ] Board on USB: J7 pin 4 (the one farthest from the square pad) shows 3.3 V. Now connect J1 pin 1 to 5 V (for example to C8's 5 V side): J7 pin 4 drops to about 0 V.

**Check at the Eder, before connecting anything:**

- [x] The board fits into the housing (2026-12-27). J1 can stay off, with the wires soldered into its holes.
- [x] The supply is 11.2 V (2026-12-27), below the 33 V limit.
- [ ] Take the wires over from the old gateway by where they end, not by colour: its converter's "+", GND, and the wire to its MAX3232's input. Eder's manuals show different pin orders.
- [ ] Switch the Eder off before plugging in.
- [ ] Run it next to the old gateway first, on the same data wire. The receiver has never been tried.
