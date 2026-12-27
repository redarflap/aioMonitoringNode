# Heat meter board

Sits inside the SensoStar U, plugged onto its module connector. It asks the meter for its values and sends them over LoRa, together with two DS18B20s. It runs from 5 V over a thin USB cable.

**Two parts stay empty at first: R16 and R7.** R16 is a safety matter, see [group 5](#5-meter-supply-and-backup-battery).

| Front | Back |
|---|---|
| ![Map of the front](img/heatmeter-map.png) | ![Map of the back](img/heatmeter-map-bottom.png) |

The parts on the back have no printed names. In the picture: the big one is the radio U4, the square one above it the antenna socket J2, and C12 (upper) and C11 (lower) are to the left of J2. C13 is the 9 at the bottom.

| No. | Group | Parts | Explained in |
|---|---|---|---|
| 1 | USB cable plug | J1, U1, D1, C1, R1, R2 | [below](#1-usb-cable-plug) |
| 2 | 3.3 V regulator | U2, C2, C3, TP1, TP2 | [shared](shared.md#3-33-v-regulator) |
| 3 | Meter plug | J4, R9 | [below](#3-meter-plug) |
| 4 | Serial lines to the meter | U5, R5–R8, C5 | [below](#4-serial-lines-to-the-meter) |
| 5 | Meter supply and backup battery | J3, D2, R16, R3, R4, C4 | [below](#5-meter-supply-and-backup-battery) |
| 6 | ESP32 | U3, C6–C8 | [shared](shared.md#4-esp32) |
| 7 | Start-up, BOOT and test pads | SW1, R10, R11, C10, TP3, TP4 | [shared](shared.md#5-start-up-and-buttons) |
| 8 | LoRa radio | U4, J2, C11, C12 on the back, R13 | [shared](shared.md#6-lora-radio) |
| 9 | Sensor plug | J5, D3, R14, R15, C13 | [below](#9-sensor-plug) |
| 10 | Status LED | LED1, R12, C9 | [shared](shared.md#8-status-led) |

## Order of soldering and testing

1. **Supply:** groups 1 and 2. TP1 must show 3.3 V.
2. **ESP32:** groups 6 and 7. Flash it.
3. **Back:** radio, antenna socket, C11 to C13. Now, while the front is still fairly flat.
4. **Meter side and sensors:** groups 3, 4, 5 and 9, without R16 and R7.
5. **On the bench, over USB:** the log runs and packets arrive.
6. **Into the meter:** 5 V unplugged, antenna plugged in, spacer (3.5 mm) on the meter's pins, then the board. Plug in the 5 V last.

| Measure against GND (TP2) | Good |
|---|---|
| TP1, "3V3" | 3.2 to 3.4 V |
| J4 pin 3 | no 3.3 V, because R16 is empty |
| J4 pin 5 | about 3.3 V |

**Check the fit:**

- [ ] The circuit board is 1.2 mm thick, not 1.6 mm.
- [ ] The radio is at most 3 mm high.
- [ ] The antenna's cable is plugged in before mounting: you can't reach it afterwards.
- [ ] Optional, for the later debug mode: the small 2.4 GHz antenna on the ESP32 module's own socket fits under the lid, too.

## 1. USB cable plug

![USB cable plug schematic](img/heatmeter-usb-plug.png)

**What it does:** one thin cable brings 5 V and USB data. In a phone charger it powers the node, in a laptop it also flashes it, without opening the meter. The cable is a cut USB cable soldered to a small 4-wire JST cable (Qwiic type). U1 and D1 catch static and spikes, as on the other boards.

| J1 pin | Signal | Usual USB wire | Wire in a Qwiic cable |
|---|---|---|---|
| 1 | GND | black | black |
| 2 | 5 V | red | red |
| 3 | D− | white | blue |
| 4 | D+ | green | yellow |

**Check:**

- [ ] USB wire colours aren't always the usual ones. Measure the cut cable before soldering: 5 V between red and black.
- [ ] After soldering, before plugging in: pin 2 of the small plug has 5 V against pin 1.
- [ ] No short from 5 V to GND on the board, and D1's bar is on the 5 V side.
- [ ] Never plug a Qwiic sensor into J1: it carries 5 V.

The other parts are explained in [shared.md](shared.md#1-usb).

## Groups 3, 4 and 5: the meter

![Schematic of the meter plug and the serial lines](img/heatmeter-serial.png)

### 3. Meter plug

**What it does:** J4 connects to the meter's 12 pins, which come through holes in the board from below. R9 (56 kΩ) tells the meter that a module is there. Only then does the meter switch on its data line.

Seen from above, with the USB plug at the bottom: pin 1 is bottom **right**, pin 2 bottom left. Odd numbers are on the right.

| Pin | Use |
|---|---|
| 2, 12 | GND |
| 3 | meter's supply, not connected while R16 is empty |
| 5 | data to the meter |
| 6 | data from the meter |
| 10 | R9 to GND |

**Check, before plugging it onto the meter:**

- [ ] Pins 2 and 12 beep to TP2 (GND).
- [ ] Pin 10 has 56 kΩ to TP2.
- [ ] Pin 3 beeps to nothing, neither TP1 nor TP2.

### 4. Serial lines to the meter

**What it does:** U5 passes the data on in both directions. Its real job comes when the 5 V is off: it then blocks both lines, so the meter's battery can't feed our switched-off ESP32. R5 and R6 (1 kΩ) limit the current. R8 keeps the line to the meter quiet while the ESP32 starts.

**Check:**

- [ ] R7 stays empty: the meter's data line needs no pull-up.
- [ ] On the meter: pin 6 rests at about 3.2 V.
- [ ] **On the meter, with the 5 V unplugged:** 0 mV across R5 and across R6. Each mV means 1 µA from the meter's battery.
- [ ] The log shows the meter's first reply, and the values match its display.

If nothing answers, see "Open hardware checks" in [plan.md](../../plan.md).

### 5. Meter supply and backup battery

![Schematic of the meter supply](img/heatmeter-supply.png)

**What it does:** prepared for later. If you ever want to spare the meter's battery, the board can power the meter. The battery then moves to J3 as a backup. D2 takes whichever is higher, our 3.3 V or the battery, and never charges the battery. R3 and R4 halve the battery's voltage so the ESP32 can measure it. R16 is the bridge that connects all this to the meter.

**Check now:**

- [ ] **R16 is empty.** With the battery still in the meter, a fitted R16 would charge it, and this type can leak or burst.
- [ ] Nothing is plugged into J3. The connector itself can stay off.
- [ ] R16's left pad shows about 3.1 V (3.0 to 3.3 V). That proves D2 works.

**Later, when the battery moves:**

- [ ] Follow "Moving the battery" in [heatmeter-board.md](../heatmeter-board.md) step by step. The meter may be without power for at most 1 minute.
- [ ] J3: plus is the pin marked "+". Check the battery's plug with the multimeter first.

## 9. Sensor plug

![1-Wire schematic of the heat meter board](img/heatmeter-one-wire.png)

**What it does:** one plug for two DS18B20s, which are joined in its cable. Unlike on the other boards, the sensors run from the main 3.3 V and are always on. The other parts work as in [shared.md](shared.md#7-1-wire-sensors).

J5 pins: 1 = 3.3 V, 2 = data, 3 = GND. They're also printed on the back.

**Check:**

- [ ] Check the 3 wires of your cable with the multimeter: the colours of ready-made JST cables aren't standard.
- [ ] No short between 3.3 V and GND in the sensor cable. It would stop the whole node.
- [ ] D3's bar is on the data line's side.
- [ ] The log lists both sensors.
