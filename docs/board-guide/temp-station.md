# Temp-station board

Reads up to 3 sensor cables (1-Wire buses) with DS18B20s and sends their temperatures over LoRa. It runs from one 18650 cell and sleeps most of the time. USB charges the cell and powers the board meanwhile.

![Map of the temp-station board](img/temp-station-map.png)

The dashed line is the cell holder on the back. Its two pins come through at the oval pads marked 1.

| No. | Group | Parts | Explained in |
|---|---|---|---|
| 1 | Cell and wrong-way-round protection | BT1, Q1, Q3, R22, TP1 | [below](#1-cell-and-wrong-way-round-protection) |
| 2 | Battery protection | U1, Q2, R5, R6, C2 | [below](#2-battery-protection) |
| 3 | Charger | U2, R9, R10, LED2, C4, C5 | [below](#3-charger) |
| 4 | Battery measurement | R7, R8, C3 | [below](#4-battery-measurement) |
| 5 | USB | J1, U3, D1, C1, R1–R4 | [shared](shared.md#1-usb) |
| 6 | Power switch | U4, C6, C18, C19 | [shared](shared.md#2-power-switch) |
| 7 | 3.3 V regulator | U5, C7, C8, TP2, TP3 | [shared](shared.md#3-33-v-regulator) |
| 8 | ESP32 | U6, C9–C11 | [shared](shared.md#4-esp32) |
| 9 | Start-up and buttons | SW1, SW2, R12, R13, C13 | [shared](shared.md#5-start-up-and-buttons) |
| 10 | LoRa radio | U7, J2, R14, C14, C15 | [shared](shared.md#6-lora-radio) |
| 11 | Sensor supply and the 3 buses | U8, J4, J5, J8, D2–D4, R15–R21, C16, C17 | [below](#11-sensor-supply-and-the-3-buses) and [shared](shared.md#7-1-wire-sensors) |
| 12 | Status LED | LED1, R11, C12 | [shared](shared.md#8-status-led) |
| 13 | Headers, stay empty | J3, J6, J7 | [shared](shared.md#9-headers-for-later) |

## Order of soldering and testing

1. **Cell side:** groups 1 and 2, but not the holder. Use a lab supply instead of a cell: 3.7 V, limit 0.1 A, plus on the left oval pad, minus on the right one. TP1 against TP3 must show 3.7 V.
   - It shows 0 V? The protection chip may still be asleep. Connect the right oval pad to TP3 with a wire for a moment, which usually wakes it. If not, plug in USB once in step 2.
2. **USB, charger and 3.3 V:** groups 3, 5, 6 and 7. TP2 must show 3.3 V, once from USB alone and once from the lab supply alone.
3. **ESP32:** groups 8 and 9, and its ground pad from the back. Keep that solder flat, or the holder won't sit flush. Flash it.
4. **The rest:** radio, sensors, LED, jacks.
5. **Holder last.** It covers the ESP32's ground pad, so test everything first.

| Measure against GND (TP3) | Good |
|---|---|
| TP1, "VBAT" | the cell's voltage, 3.0 to 4.2 V. On USB without a cell about 4.2 V |
| TP2, "3V3" | 3.2 to 3.4 V |
| C6, "VSYS" | about 5 V on USB, otherwise the cell's voltage |
| C17, sensor supply | 0 V until it's switched on |

GND is TP3, **not** the cell's minus. The battery protection sits between the two.

## Groups 1, 2 and 4: cell side

![Cell and protection schematic](img/temp-cell-protection.png)

### 1. Cell and wrong-way-round protection

**What it does:** Q1 is an electronic switch in the cell's plus line. It turns on only when the cell is in the right way round. Q3 keeps it off with a reversed cell even while USB is plugged in. Without Q3, the charger would work on a reversed cell, a fire risk.

**Check:**

- [ ] The holder's plus end is on the left, next to Q1, where the USB socket is. Check it with the multimeter before the first cell goes in.
- [ ] **Wrong way round, without USB:** swap the lab supply's wires (3.7 V, limit 50 mA). Less than 1 mA flows.
- [ ] **Wrong way round, with USB:** the same, once with USB plugged in before and once after. Use a power bank as the USB source, so the computer isn't involved. This protection has never been tried on real hardware, so don't skip it.
- [ ] Afterwards, the right way round, everything still works.
- [ ] Standoffs under the board: at least 15 mm long, at most 6 mm wide.

Not a fault: a fairly empty cell put in while USB is plugged in may not charge. Unplug and replug USB.

### 2. Battery protection

**What it does:** U1 watches the cell, and Q2 cuts its minus line when something is wrong: cell empty (about 2.5 V), overcharged (4.3 V), or a short (about 3 A). So a plain cell without its own protection is fine. It's the last resort: the firmware should stop much earlier, at about 3.2 V.

**Check:**

- [ ] Q2 is exactly the ordered part (LCSC C908265). Others with the same name have a different pinout.
- [ ] **No solder bridge between the cell's minus pad (right oval pad) and Q2.** They are only 0.43 mm apart, and a bridge switches the protection off without any sign. Without supply, the multimeter must not beep between that pad and TP3.
- [ ] Turn the lab supply down slowly: at 2.4 to 2.6 V, the voltage from TP1 to TP3 collapses. It returns above about 2.9 V, perhaps only after plugging in USB once.

Not a fault: a new cell may give nothing until USB is plugged in once.

### 4. Battery measurement

**What it does:** two equal resistors halve the cell's voltage, because the ESP32 can't measure 4.2 V directly. C3 keeps the value steady. It draws about 2 µA all the time, under 1 % of the cell per year.

**Check:**

- [ ] At C3, about half of TP1's voltage. A normal multimeter shows about 5 % too little here, because it loads the big resistors itself.
- [ ] The voltage in Home Assistant is within about 50 mV of TP1.

## 3. Charger

![Charger schematic](img/temp-charger.png)

**What it does:** charges the cell from USB with 370 mA up to 4.2 V, about 9 hours for 3000 mAh. R9 sets the current. The green LED2 is on while charging and off when the cell is full. It runs from USB, never from the cell.

**Check:**

- [ ] R9 = 2.7 kΩ (2701). A smaller value charges faster than planned.
- [ ] LED2 the right way round: the printed arrow points to its cathode, on the left.
- [ ] While charging, about 370 mA flow into the cell, less near the end.
- [ ] When LED2 goes off, TP1 shows about 4.2 V (4.15 to 4.25 V).
- [ ] Watch the whole first charge. U2 gets warm at the start, which is normal. The cell must not.
- [ ] Never charge below 0 °C: the charger doesn't measure the temperature.

Not a fault: without a cell, LED2 may flicker.

## 11. Sensor supply and the 3 buses

![1-Wire schematic of the temp station](img/temp-one-wire.png)

**What it does:** U8 feeds only the sensors, and only while the ESP32 sets IO1 high. Between two readings they get no power at all, which saves about a third of the board's idle current. J4 is bus 1, J5 bus 2 and J8 bus 3. The general part is in [shared.md](shared.md#7-1-wire-sensors).

**Check:**

- [ ] C17 is 10 µF, not 1 µF.
- [ ] Without firmware, the sensor supply (C17) is at 0 V.
- [ ] **By hand:** connect the lower pad of R15 (plugs at the bottom) to TP2 with a wire. C17 shows 3.3 V, and so does pin 1 of all three jacks. Remove the wire, and it drops to 0 V. Do this before the ESP32 is soldered, or with its flash still empty.
- [ ] One sensor per jack works without any extra board. Two per jack need the daisy-chain board, which has never been built or checked.

## At the very end: sleep current

- [ ] With the finished firmware, measure in the cell's line: about 15 µA between two readings. Much more? First check the log for `radio didn't go to sleep`. Then measure the radio's lines during sleep: the firmware should hold CS and RST at 3.3 V, SCK and MOSI at 0 V.
