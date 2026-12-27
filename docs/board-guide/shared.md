# Groups on several boards

The pictures show the Pyromat board. The tables list the part names on each board. "Pyromat" includes the Eder gateway.

1. [USB](#1-usb)
2. [Power switch](#2-power-switch)
3. [3.3 V regulator](#3-33-v-regulator)
4. [ESP32](#4-esp32)
5. [Start-up and buttons](#5-start-up-and-buttons)
6. [LoRa radio](#6-lora-radio)
7. [1-Wire sensors](#7-1-wire-sensors)
8. [Status LED](#8-status-led)
9. [Headers for later](#9-headers-for-later)

## 1. USB

![USB-C schematic](img/usb-c.png)

**What it does:** brings in 5 V, and the data lines for flashing and the log. The two 5.1 kΩ resistors tell a USB-C charger to switch on its 5 V. The protection chip and the SD05 diode catch static and spikes from the cable.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| Socket | J2 | J1 | J1, a small cable plug ([details](heatmeter.md#1-usb-cable-plug)) |
| 5.1 kΩ to GND | R5, R6 | R1, R2 | – |
| Protection chip USBLC6 | U3 | U3 | U1 |
| 22 Ω in the data lines | R7, R8 | R3, R4 | R1, R2 |
| 10 µF on the 5 V | C8 | C1 | C1 |
| SD05 on the 5 V | D3 | D1 | D1 |

**Check:**

- [ ] No solder bridges between the socket's small pins (use a magnifier), and no short from 5 V to GND.
- [ ] The SD05's bar is on the 5 V side.
- [ ] With a USB-C to USB-C cable, the board gets power with the plug either way round. If only one way works, one of the 5.1 kΩ resistors has a bad joint.
- [ ] The computer finds the ESP32, and the connection holds when you move the cable. On v1.0 it dropped.

## 2. Power switch

![Power switch and regulator schematic](img/power-switch-regulator.png)

Left half of the picture: U4. **Not on the heat meter board,** which has only one supply.

**What it does:** takes whichever of two supplies is higher and blocks the other one, so they never feed into each other. It works by itself, without firmware.

| Part | Pyromat | Temp station |
|---|---|---|
| Chip LM66200 | U4 | U4 |
| Input 1, with 1 µF | converter's 5 V, C21 | USB's 5 V, C18 |
| Input 2, with 1 µF | USB's 5 V, C22 | cell, C19 |
| Output, with 22 µF | "5V", C9 | "VSYS", C6 |

**Check:**

- [ ] No solder bridges between its pins. They are only 0.5 mm apart.
- [ ] Each supply alone gives 3.3 V.
- [ ] With only one supply connected, the other input stays near 0 V. Measure at that input's 1 µF capacitor. (On the temp station, test this with the cell connected and USB unplugged. The other way round, the charger puts about 4.2 V on the cell input.)
- [ ] With both connected, unplug one: the node keeps running without a restart.

## 3. 3.3 V regulator

Right half of the picture above: U5.

**What it does:** makes the 3.3 V for the ESP32, the radio and the LED. It can give 0.6 A, enough for Wi-Fi and LoRa at the same time, and needs only 2 µA itself.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| Chip RT9080 | U5 | U5 | U2 |
| Input capacitor, 1 µF | C10 | C7 | C2 |
| Output capacitor, 1 µF | C11 | C8 | C3 |
| Test pad 3.3 V | TP3 | TP2 | TP1 |
| Test pad GND | TP4 | TP3 | TP2 |

**Check:**

- [ ] 3.3 V to GND isn't shorted.
- [ ] The 3.3 V pad shows 3.2 to 3.4 V, **before** the ESP32 and the radio are soldered.
- [ ] The chip stays cool. If it gets hot, there's a short behind it.

## 4. ESP32

![ESP32 schematic](img/esp32.png)

**What it does:** reads the data sources, builds the packet and hands it to the radio. The three capacitors next to it cover short current peaks, the 22 µF one mainly those of Wi-Fi.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| Module ESP32-C6-WROOM-1U | U6 | U6 | U3 |
| 22 µF | C12 (1206 size) | C9 (1206 size) | C6 (0805 size) |
| 10 µF | C13 | C10 | C7 |
| 100 nF | C14 | C11 | C8 |

**Check:**

- [ ] It's a **1U** module, with a tiny antenna socket. The one with a printed antenna doesn't fit.
- [ ] Right way round: the printed circle marks pin 1, and the module's antenna socket sits over the small printed square.
- [ ] No bridges between neighbouring pins.
- [ ] **Ground pad, Pyromat and temp station:** heat the bare copper square on the back and feed in solder with flux. It flows up through the holes. It takes a while, because the ground layer takes the heat.
- [ ] **Ground pad, heat meter board:** leave it unsoldered. The radio sits there on the back, and the module's other GND pins are enough.
- [ ] The computer finds it over USB and it can be flashed. If the connection keeps coming and going, the flash is probably still empty: hold BOOT while plugging in.

The module's own antenna socket is only for Wi-Fi in the later debug mode. LoRa has its own.

## 5. Start-up and buttons

![Buttons and headers schematic](img/buttons-headers.png)

**What it does:** a resistor and a capacitor hold the ESP32 in reset until its supply is stable. RESET restarts it. BOOT held during a restart starts flash mode. Later, holding BOOT for 3 seconds will open the debug Wi-Fi. On the heat meter board, unplugging the 5 V and plugging it in again will do that, because BOOT is inside the closed meter. The pull-up on IO8 is needed for flashing.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| RESET button | SW1 | SW1 | none: unplug the 5 V |
| Reset line: 10 kΩ and 1 µF | R9, C15 | R12, C13 | R10, C10 |
| BOOT button | SW2 | SW2 | SW1 |
| IO8 pull-up, 10 kΩ | R10 | R13 | R11 |

**Check:**

- [ ] The reset line is at 3.3 V, and drops to 0 V while RESET is pressed. Measure at the reset line's 1 µF capacitor.
- [ ] IO8 is at 3.3 V. Measure at its 10 kΩ resistor: both ends show 3.3 V.
- [ ] Hold BOOT, press and release RESET: the ESP32 waits for flashing. On the heat meter board, hold BOOT while plugging in the 5 V.

## 6. LoRa radio

![LoRa schematic](img/lora.png)

**What it does:** sends the packets at 868 MHz. The 10 kΩ resistor keeps the radio quiet while the ESP32 starts. The trace to the antenna socket has a fixed width that suits the antenna, so don't scratch or patch it.

| Part | Pyromat | Temp station | Heat meter (on the back) |
|---|---|---|---|
| Radio module SX1276 | U7 | U7 | U4 |
| 10 kΩ on its select line | R11 | R14 | R13 (on the front) |
| 10 µF and 100 nF | C16, C17 | C14, C15 | C11, C12 |
| Antenna socket | J4 | J2 | J2 |

**Check:**

- [ ] Right way round: the printed dot is pin 1, and the module's antenna pin goes to the corner marked "ANT".
- [ ] Before soldering the radio: the middle contact of the antenna socket has no connection to GND.
- [ ] The 868 MHz antenna is on the **board's** socket, not on the ESP32's. Plug it in before the first packet goes out: sending without an antenna can damage the radio.
- [ ] Packets arrive. Compare RSSI and SNR in Home Assistant with the old node in the same place.

## 7. 1-Wire sensors

![1-Wire schematic](img/one-wire.png)

**What it does:** connects the DS18B20 temperature sensors. The 2.2 kΩ resistor pulls the data line up, as 1-Wire needs. 100 Ω and an SD05 diode protect the ESP32 from what comes in over the cable. On two boards, a second regulator feeds only the sensors, so the ESP32 can switch them off and on again when one hangs.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| Plug | J5, RJ11 | J4, J5, J8, RJ11 | J5, 3-pin JST |
| Pull-up 2.2 kΩ | R13 | R16, R17, R18 | R14 |
| 100 Ω in the data line | R14 | R19, R20, R21 | R15 |
| SD05 diode | D4 | D2, D3, D4 | D3 |
| Sensor regulator RT9080 | U8 | U8 | none: always on |
| Its input and output capacitor | C18, C19 | C16, C17 | C13 at the plug |
| On/off resistor 100 kΩ | R12: **on** by default | R15: **off** by default | – |

**RJ11 pins:** 1 = 3.3 V, 2 = GND, 3 = data, 4 = GND.

**Check:**

- [ ] **C19 (Pyromat) and C17 (temp station): solder 10 µF,** although the schematic says 1 µF. The regulator needs it to run steadily.
- [ ] The SD05's bar is on the data line's side.
- [ ] Sensor supply 3.3 V: on the Pyromat board right away, on the temp station only once it's switched on ([how](temp-station.md#11-sensor-supply-and-the-3-buses)).
- [ ] With the supply on, the data line rests at 3.3 V.
- [ ] The log lists every sensor. A steady 85 °C means the sensor lost power or never measured: check the cable.

## 8. Status LED

![Status LED schematic](img/status-led.png)

**What it does:** one LED that can show any colour, for the later debug mode. When dark it needs less than 1 µA. The 100 kΩ resistor keeps its data line quiet while the ESP32 sleeps.

| Part | Pyromat | Temp station | Heat meter |
|---|---|---|---|
| LED WS2812B-2020-V6 | LED1 | LED1 | LED1 |
| 100 kΩ to GND | R15 | R11 | R12 |
| 100 nF | C20 | C12 | C9 |

**Check:**

- [ ] It's the **V6** type. Others need more than 3.3 V, or draw current all the time.
- [ ] The printed "+" is its supply pad, pin 4. Compare with the drawing in the datasheet.
- [ ] Solder it quickly: it overheats easily. That's why the order has spares.
- [ ] A light test has to wait for the firmware.

## 9. Headers for later

In the picture of [group 5](#5-start-up-and-buttons), bottom row.

**What they do:** holes only, nothing to solder now.

- **J3, debug:** the boot log, and a second way to flash if USB fails. On the heat meter board: the test pads TX and RX.
- **J6, RS-485:** for an adapter, for example to the heating pump.
- **J7, RS-232:** for an adapter to a serial device.

Pins: 1 = 3.3 V, 2 = GND, 3 = TX, 4 = RX. J6 also has 5 = DE (switches between sending and listening).

**Check:**

- [ ] Leave them empty for now.
- [ ] Using J3: only a USB-serial adapter with 3.3 V signals. Its RX goes to our TX, its TX to our RX. Leave its supply pin off when the board has its own power.
- [ ] **Temp station:** pin 1 of J6 and J7 is the switched sensor supply, so an adapter works only while that is on.
- [ ] **Eder gateway:** pin 4 of J7 is already used by the receiver. Don't connect an adapter's output there.
