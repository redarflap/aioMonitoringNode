// Tests for decode.js: `node --test decoder/`. No npm packages.

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const CODE = fs.readFileSync(path.join(__dirname, "decode.js"), "utf8");
const SCHEMAS = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "schemas.json"), "utf8"));

// A schema with every type: kind 200 "test", next to the real battery.
const TEST_SCHEMAS = {
    kinds: {
        4: SCHEMAS.kinds[4],
        200: {
            source: "test",
            fields: [
                { key: "a", type: "u8", divisor: 1 },
                { key: "b", type: "i8", divisor: 1 },
                { key: "c", type: "u16", divisor: 10 },
                { key: "d", type: "i16", divisor: 100 },
                { key: "e", type: "u32", divisor: 1 },
                { key: "f", type: "i32", divisor: 1000 },
            ],
        },
    },
    nodes: {
        100: { name: "both", heartbeat: 60, sources: ["battery", "test"] },
        101: { name: "battery-only", heartbeat: 300, sources: ["battery"] },
    },
    devices: {},
    reserved_node_ids: [0, 124],
};

// Kinds with a repeated group: the real ds18b20 (kind 1), and kind 201
// "multi" with a fixed field and a two-field group under a 1-byte key.
const GROUP_SCHEMAS = {
    kinds: {
        1: SCHEMAS.kinds[1],
        4: SCHEMAS.kinds[4],
        201: {
            source: "multi",
            fields: [{ key: "n", type: "u8", divisor: 1 }],
            group: {
                key: "id",
                key_type: "u8",
                fields: [
                    { key: "a", type: "u8", divisor: 1 },
                    { key: "b", type: "i16", divisor: 10, unit: "°C" },
                ],
            },
        },
    },
    nodes: {
        100: { name: "temps", heartbeat: 60, sources: ["battery", "ds18b20"] },
        101: { name: "battery-only", heartbeat: 300, sources: ["battery"] },
        102: { name: "multi", heartbeat: 60, sources: ["multi"] },
    },
    devices: {},
    reserved_node_ids: [0, 124],
};

// Kind 202 "flags": a plain field between two bit fields, one of them a
// u32 with its top bit as a flag.
const BIT_SCHEMAS = {
    kinds: {
        202: {
            source: "flags",
            fields: [
                {
                    key: "flags", type: "u8", divisor: 1,
                    bits: [{ key: "error", bit: 1, device_class: "problem" }, { key: "pump", bit: 3 }],
                },
                { key: "mode", type: "u8", divisor: 1 },
                { key: "more", type: "u32", divisor: 1, bits: [{ key: "top", bit: 31 }] },
            ],
        },
    },
    nodes: { 100: { name: "flagged", heartbeat: 60, sources: ["flags"] } },
    devices: {},
    reserved_node_ids: [0, 124],
};

// A ds18b20 body: sensor 0x0001 at -10.125 °C, sensor 0x3fa2 at 21.5 °C.
const TWO_SENSORS = "0100" + "5eff" + "a23f" + "5801";

// The body of a kind 200 section, as hex.
function testBody(a, b, c, d, e, f) {
    const body = Buffer.alloc(14);
    body.writeUInt8(a, 0);
    body.writeInt8(b, 1);
    body.writeUInt16LE(c, 2);
    body.writeInt16LE(d, 4);
    body.writeUInt32LE(e, 6);
    body.writeInt32LE(f, 10);
    return body.toString("hex");
}

// A fresh decode.js, run the way Node-RED runs a function node, with its own
// flow context. `send` hands it one message and returns what it outputs.
// `context` is the flow context.
function decoder(schemas) {
    const run = new Function("msg", "node", "flow", CODE);
    const context = new Map();
    const warnings = [];
    const node = { warn: (text) => warnings.push(String(text)) };
    const flow = { get: (key) => context.get(key), set: (key, value) => context.set(key, value) };
    const send = (msg) => run(msg, node, flow);
    if (schemas) {
        send({ topic: "aio/schemas", payload: schemas });
    }
    return { send, warnings, context };
}

// A packet as OpenMQTTGateway publishes it.
function packet(hex, rssi = -71, snr = 9.5) {
    return { topic: "omg/openmqttgateway/LORAtoMQTT", payload: { rssi, snr, hex } };
}

// The state message among the messages on output 2.
function stateOf(output) {
    assert.ok(output, "no output");
    assert.equal(output[0], null);
    const states = output[1].filter((msg) => msg.topic.endsWith("/state"));
    assert.equal(states.length, 1);
    return states[0];
}

test("the message from dev-c6, with the real schemas.json", () => {
    const { send, warnings } = decoder(SCHEMAS);
    // Battery, then one DS18B20: sensor 3fa2 at 21.5 °C.
    const msg = {
        topic: "omg/openmqttgateway/LORAtoMQTT",
        payload: { rssi: -94, snr: 11.25, pferror: 9739, packetSize: 8, hex: "64044001a23f5801" },
    };
    assert.deepEqual(stateOf(send(msg)), {
        topic: "aio/100/state",
        payload: { battery: { voltage: 1.28 }, ds18b20: { "3fa2": 21.5 }, rssi: -94, snr: 11.25 },
        retain: false,
    });
    assert.deepEqual(warnings, []);
});

test("the eder gateway's packet, with the real schemas.json", () => {
    const { send, warnings } = decoder(SCHEMAS);
    // The golden bytes of crates/proto/src/eder.rs.
    const body = "09000227141e" + "c800bc00f8008813c000f4fff503350c2b00" + "40e201001503000004030201";
    assert.deepEqual(stateOf(send(packet(`0302${body}`))).payload.eder, {
        warning: true, error: false, refill: false, pump1: true, rapid_degassing: false,
        refill_mode: 0, degassing_status: 2, level: 39, refill_start: 20, refill_stop: 30,
        pressure: 2, pressure_target_min: 1.88, pressure_target_max: 2.48, pump1_speed: 50,
        temperature: 19.2, pressure_bottom: -12, pressure_top: 1013, pcb_temperature: 31.25,
        refill_rest: 43, pump1_seconds: 123456, refill_total: 789, degassing_seconds: 0x01020304,
    });
    assert.deepEqual(warnings, []);
});

test("the pyromat gateway's packet, with the real schemas.json", () => {
    const { send, warnings } = decoder(SCHEMAS);
    // The golden bytes of crates/proto/src/pyromat.rs.
    const body = "0402e101e70207029b01f0052003cd003c00fc085a001e0038ff9101";
    assert.deepEqual(stateOf(send(packet(`0403${body}`))).payload.pyromat, {
        temp_system: 51.6, temp_return: 48.1, temp_buffer_top: 74.3, temp_buffer_middle: 51.9,
        temp_buffer_bottom: 41.1, temp_exhaust: 152, temp_system_target: 80, rest_o2: 20.5,
        rest_o2_target: 6, fan_rpm: 2300, air_primary: 90, air_secondary: 30,
        valve_return_mixing: -200, valve_buffer: 401,
    });
    assert.deepEqual(warnings, []);
});

test("the heat meter's packet, with the real schemas.json", () => {
    const { send, warnings } = decoder(SCHEMAS);
    // The golden bytes of crates/proto/src/heatmeter.rs.
    const body = "e7910000b88f08008e0d1f02b9270812b11510";
    // The node's two DS18B20s come last: 0001 at -10.125 °C, 3fa2 at 21.5 °C.
    const state = stateOf(send(packet(`0505${body}` + "01" + "01005eff" + "a23f5801"))).payload;
    assert.deepEqual(state.heatmeter, {
        energy: 37351, volume: 561.08, power: 34.7, flow: 0.543, temp_flow: 101.69,
        temp_return: 46.16, temp_diff: 55.53, sensor1_break: false, sensor1_short: false, sensor2_break: false,
        sensor2_short: false, flow_error: true, electronics_error: false, reset: false,
        battery_low: false,
    });
    assert.deepEqual(state.ds18b20, { "0001": -10.125, "3fa2": 21.5 });
    assert.deepEqual(warnings, []);
});

test("battery 0xb9 is 3.7 V", () => {
    const { send } = decoder(SCHEMAS);
    const state = stateOf(send(packet("6404b9"))).payload;
    assert.deepEqual(state.battery, { voltage: 3.7 });
    assert.equal(state.rssi, -71);
    assert.equal(state.snr, 9.5);
});

test("battery 0xff is null", () => {
    const { send } = decoder(SCHEMAS);
    assert.deepEqual(stateOf(send(packet("6404ff"))).payload.battery, { voltage: null });
});

test("every type, with negative values", () => {
    const { send, warnings } = decoder(TEST_SCHEMAS);
    const body = testBody(200, -5, 1234, -1234, 4000000000, -123456);
    const state = stateOf(send(packet(`6404b9c8${body}`))).payload;
    assert.deepEqual(state.test, { a: 200, b: -5, c: 123.4, d: -12.34, e: 4000000000, f: -123.456 });
    assert.deepEqual(warnings, []);
});

test("little-endian", () => {
    const { send } = decoder(TEST_SCHEMAS);
    // c = 0x0102 = 258, d = 0x0304 = 772, e = 0x05060708, f = 0x090a0b0c.
    const body = "0000" + "0201" + "0403" + "08070605" + "0c0b0a09";
    const state = stateOf(send(packet(`6404b9c8${body}`))).payload;
    assert.equal(state.test.c, 25.8);
    assert.equal(state.test.d, 7.72);
    assert.equal(state.test.e, 0x05060708);
    assert.equal(state.test.f, 0x090a0b0c / 1000);
});

test("missing values are null, their neighbours aren't", () => {
    const { send } = decoder(TEST_SCHEMAS);
    const missing = testBody(0xff, -0x80, 0xffff, -0x8000, 0xffffffff, -0x80000000);
    assert.deepEqual(stateOf(send(packet(`6404b9c8${missing}`))).payload.test, {
        a: null, b: null, c: null, d: null, e: null, f: null,
    });

    const edges = testBody(0xfe, -0x7f, 0xfffe, -0x7fff, 0xfffffffe, -0x7fffffff);
    assert.deepEqual(stateOf(send(packet(`6404b9c8${edges}`))).payload.test, {
        a: 254, b: -127, c: 6553.4, d: -327.67, e: 4294967294, f: -2147483.647,
    });
});

test("unknown kind is dropped", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send(packet("640900")), null);
    assert.deepEqual(warnings, ["packet 640900 from node 100 dropped: unknown kind 9 at byte 1"]);
});

test("too short is dropped", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send(packet("6404")), null);
    assert.equal(send(packet("64")), null);
    assert.deepEqual(warnings, [
        "packet 6404 from node 100 dropped: kind 4 needs 1 bytes, but only 0 are left",
        "packet 64 from node 100 dropped: no sections",
    ]);
});

test("too long is dropped", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send(packet("6404b900")), null);
    assert.deepEqual(warnings, ["packet 6404b900 from node 100 dropped: unknown kind 0 at byte 3"]);
});

test("a kind twice is dropped", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send(packet("6404b904b9")), null);
    assert.deepEqual(warnings, ["packet 6404b904b9 from node 100 dropped: kind 4 twice"]);
});

test("a reserved node ID goes to output 1, unchanged", () => {
    const { send, warnings } = decoder(SCHEMAS);
    const legacy = packet("7cdfa1f901a000000102");
    const output = send(legacy);
    assert.equal(output[0], legacy);
    assert.equal(output[1], null);
    assert.deepEqual(legacy, packet("7cdfa1f901a000000102"));
    assert.deepEqual(warnings, []);
});

test("without schemas.json, packets are dropped", () => {
    const { send, warnings } = decoder();
    assert.equal(send(packet("6404b9")), null);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /no schemas\.json yet/);
});

test("a source missing from the packet is published as null", () => {
    const { send, warnings } = decoder(TEST_SCHEMAS);
    const state = stateOf(send(packet("6404b9"))).payload;
    assert.deepEqual(state.battery, { voltage: 3.7 });
    assert.deepEqual(state.test, { a: null, b: null, c: null, d: null, e: null, f: null });
    assert.deepEqual(warnings, ["node both (100) sent [battery], but nodes.toml gives it [battery, test]"]);
});

test("a source the node doesn't have is still published", () => {
    const { send, warnings } = decoder(TEST_SCHEMAS);
    const body = testBody(1, 2, 3, 4, 5, 6);
    const state = stateOf(send(packet(`65c8${body}04b9`))).payload;
    assert.deepEqual(state.battery, { voltage: 3.7 });
    assert.equal(state.test.a, 1);
    assert.deepEqual(warnings, [
        "node battery-only (101) sent [test, battery], but nodes.toml gives it [battery]",
    ]);
});

test("a node that isn't in schemas.json is still decoded", () => {
    const { send } = decoder(SCHEMAS);
    assert.deepEqual(stateOf(send(packet("6904b9"))), {
        topic: "aio/105/state",
        payload: { battery: { voltage: 3.7 }, rssi: -71, snr: 9.5 },
        retain: false,
    });
});

test("a message without a packet is dropped", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send({ topic: "omg/openmqttgateway/LORAtoMQTT", payload: '{"hex":"6404b9"}' }), null);
    assert.equal(send(packet("6404b")), null);
    assert.equal(warnings.length, 2);
});

test("ds18b20: one value per sensor, under its ID in hex", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    assert.deepEqual(stateOf(send(packet(`6404b901${TWO_SENSORS}`))).payload, {
        battery: { voltage: 3.7 },
        ds18b20: { "0001": -10.125, "3fa2": 21.5 },
        rssi: -71,
        snr: 9.5,
    });
    assert.deepEqual(warnings, []);
});

test("ds18b20 without sensors is empty", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    assert.deepEqual(stateOf(send(packet("6404b901"))).payload.ds18b20, {});
    assert.deepEqual(warnings, []);
});

test("a missing temp is null, its neighbour isn't", () => {
    const { send } = decoder(GROUP_SCHEMAS);
    const state = stateOf(send(packet("64010100" + "0080" + "a23f5801"))).payload;
    assert.deepEqual(state.ds18b20, { "0001": null, "3fa2": 21.5 });
});

test("a ds18b20 section missing from the packet is empty", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    assert.deepEqual(stateOf(send(packet("6404b9"))).payload.ds18b20, {});
    assert.deepEqual(warnings, ["node temps (100) sent [battery], but nodes.toml gives it [battery, ds18b20]"]);
});

test("a wrong entry length is dropped", () => {
    const { send, warnings, context } = decoder(GROUP_SCHEMAS);
    assert.equal(send(packet("640101005effa23f")), null);
    // Nothing may follow a group.
    assert.equal(send(packet("6401a23f580104b9")), null);
    assert.deepEqual(warnings, [
        "packet 640101005effa23f from node 100 dropped: kind 1's entries take 4 bytes each, but 6 are left",
        "packet 6401a23f580104b9 from node 100 dropped: kind 1's entries take 4 bytes each, but 6 are left",
    ]);
    // A dropped packet teaches no sensor IDs.
    assert.equal(context.get("aio_group_keys"), undefined);
});

test("a sensor twice is dropped", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    assert.equal(send(packet("6401a23f5801a23f5901")), null);
    assert.deepEqual(warnings, ["packet 6401a23f5801a23f5901 from node 100 dropped: sensor_id 3fa2 twice"]);
});

test("a group with two fields: <key>_<field>, next to the fixed fields", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    // n = 5; entry 07: a = 1, b = -0.5; entry 0a: a missing, b = 12.3.
    const output = send(packet("66c9" + "05" + "07" + "01" + "fbff" + "0a" + "ff" + "7b00"));
    assert.deepEqual(stateOf(output).payload.multi, { n: 5, "07_a": 1, "07_b": -0.5, "0a_a": null, "0a_b": 12.3 });
    assert.deepEqual(warnings, []);

    const components = discoveryOf(output, "aio_102").payload.components;
    assert.deepEqual(Object.keys(components), [
        "aio_102_multi_n",
        "aio_102_multi_07_a", "aio_102_multi_07_b",
        "aio_102_multi_0a_a", "aio_102_multi_0a_b",
        "aio_102_rssi", "aio_102_snr",
    ]);
    assert.deepEqual(components.aio_102_multi_07_b, {
        platform: "sensor",
        unique_id: "aio_102_multi_07_b",
        name: "multi 07 b",
        state_topic: "aio/102/state",
        value_template: "{{ value_json.multi.get('07_b') }}",
        unit_of_measurement: "°C",
        expire_after: 150,
    });
});

// The discovery message for `id` (`aio_<node_id>` or `aio_<key>`) among the
// messages on output 2.
function discoveryOf(output, id) {
    assert.ok(output, "no output");
    assert.equal(output[0], null);
    const found = output[1].filter((msg) => msg.topic === `homeassistant/device/${id}/config`);
    assert.equal(found.length, 1, `discovery of ${id}`);
    return found[0];
}

// The topics of the messages on output 2.
function topics(output) {
    return output[1].map((msg) => msg.topic);
}

test("dev-c6's discovery, from the real schemas.json", () => {
    const output = decoder().send({ topic: "aio/schemas", payload: SCHEMAS });
    assert.deepEqual(discoveryOf(output, "aio_100"), {
        topic: "homeassistant/device/aio_100/config",
        payload: {
            device: { identifiers: ["aio_100"], name: "dev-c6" },
            origin: { name: "aio decoder" },
            components: {
                aio_100_battery_voltage: {
                    platform: "sensor",
                    unique_id: "aio_100_battery_voltage",
                    name: "battery voltage",
                    state_topic: "aio/100/state",
                    value_template: "{{ value_json.battery.voltage }}",
                    unit_of_measurement: "V",
                    device_class: "voltage",
                    state_class: "measurement",
                    expire_after: 150,
                },
                aio_100_rssi: {
                    platform: "sensor",
                    unique_id: "aio_100_rssi",
                    name: "RSSI",
                    state_topic: "aio/100/state",
                    value_template: "{{ value_json.rssi }}",
                    unit_of_measurement: "dBm",
                    device_class: "signal_strength",
                    state_class: "measurement",
                    entity_category: "diagnostic",
                    expire_after: 150,
                },
                aio_100_snr: {
                    platform: "sensor",
                    unique_id: "aio_100_snr",
                    name: "SNR",
                    state_topic: "aio/100/state",
                    value_template: "{{ value_json.snr }}",
                    unit_of_measurement: "dB",
                    state_class: "measurement",
                    entity_category: "diagnostic",
                    expire_after: 150,
                },
            },
        },
        retain: true,
    });
    // One message per node, nothing else.
    assert.deepEqual(topics(output), [
        "homeassistant/device/aio_3/config",
        "homeassistant/device/aio_4/config",
        "homeassistant/device/aio_5/config",
        "homeassistant/device/aio_6/config",
        "homeassistant/device/aio_100/config",
        "homeassistant/device/aio_101/config",
        "homeassistant/device/aio_102/config",
        "homeassistant/device/aio_103/config",
    ]);
});

test("a declared device takes the source; RSSI and SNR stay", () => {
    const schemas = {
        ...TEST_SCHEMAS,
        devices: {
            heating: {
                name: "Heating",
                sources: [{ node: 100, source: "battery" }, { node: 101, source: "battery" }],
            },
        },
    };
    const output = decoder().send({ topic: "aio/schemas", payload: schemas });
    assert.deepEqual(topics(output), [
        "homeassistant/device/aio_100/config",
        "homeassistant/device/aio_101/config",
        "homeassistant/device/aio_heating/config",
    ]);

    const both = discoveryOf(output, "aio_100").payload.components;
    assert.deepEqual(Object.keys(both), [
        "aio_100_test_a", "aio_100_test_b", "aio_100_test_c",
        "aio_100_test_d", "aio_100_test_e", "aio_100_test_f",
        "aio_100_rssi", "aio_100_snr",
    ]);
    const batteryOnly = discoveryOf(output, "aio_101").payload.components;
    assert.deepEqual(Object.keys(batteryOnly), ["aio_101_rssi", "aio_101_snr"]);

    const heating = discoveryOf(output, "aio_heating").payload;
    assert.deepEqual(heating.device, { identifiers: ["aio_heating"], name: "Heating" });
    // The unique_id stays the node's, so the sensor keeps its history.
    assert.deepEqual(Object.keys(heating.components), ["aio_100_battery_voltage", "aio_101_battery_voltage"]);
    // Each from its own node's state topic and heartbeat (60 s and 300 s).
    const fromBoth = heating.components.aio_100_battery_voltage;
    const fromBatteryOnly = heating.components.aio_101_battery_voltage;
    assert.equal(fromBoth.state_topic, "aio/100/state");
    assert.equal(fromBoth.expire_after, 150);
    assert.equal(fromBatteryOnly.state_topic, "aio/101/state");
    assert.equal(fromBatteryOnly.expire_after, 750);
});

test("fields without a unit or class leave those out", () => {
    const output = decoder().send({ topic: "aio/schemas", payload: TEST_SCHEMAS });
    assert.deepEqual(discoveryOf(output, "aio_100").payload.components.aio_100_test_a, {
        platform: "sensor",
        unique_id: "aio_100_test_a",
        name: "test a",
        state_topic: "aio/100/state",
        value_template: "{{ value_json.test.a }}",
        expire_after: 150,
    });
});

test("HA online republishes discovery", () => {
    const { send } = decoder(SCHEMAS);
    const output = send({ topic: "homeassistant/status", payload: "online" });
    assert.deepEqual(output, send({ topic: "aio/schemas", payload: SCHEMAS }));
    assert.equal(send({ topic: "homeassistant/status", payload: "offline" }), null);
    // Before schemas.json there's nothing to publish.
    assert.equal(decoder().send({ topic: "homeassistant/status", payload: "online" }), null);
});

test("an unknown node gets a default device on its first packet", () => {
    const { send, warnings } = decoder(SCHEMAS);
    const first = send(packet("6904b9"));
    // Discovery first, so HA knows the sensors when the state arrives.
    assert.deepEqual(topics(first), ["homeassistant/device/aio_105/config", "aio/105/state"]);
    const device = discoveryOf(first, "aio_105").payload;
    assert.deepEqual(device.device, { identifiers: ["aio_105"], name: "aio 105" });
    assert.deepEqual(Object.keys(device.components), ["aio_105_battery_voltage", "aio_105_rssi", "aio_105_snr"]);
    // Without a heartbeat, nothing expires.
    for (const component of Object.values(device.components)) {
        assert.equal(component.expire_after, undefined);
    }
    assert.deepEqual(warnings, []);

    // Later packets only bring state.
    assert.deepEqual(topics(send(packet("6904ba"))), ["aio/105/state"]);

    // HA online and new schemas republish it.
    const online = send({ topic: "homeassistant/status", payload: "online" });
    assert.deepEqual(discoveryOf(online, "aio_105"), discoveryOf(first, "aio_105"));
    const schemas = send({ topic: "aio/schemas", payload: SCHEMAS });
    assert.deepEqual(discoveryOf(schemas, "aio_105"), discoveryOf(first, "aio_105"));
});

test("an unknown node that joins nodes.toml gets its real device", () => {
    const { send } = decoder(SCHEMAS);
    send(packet("6904b9"));
    const joined = {
        ...SCHEMAS,
        nodes: { ...SCHEMAS.nodes, 105: { name: "new", heartbeat: 60, sources: ["battery"] } },
    };
    const output = send({ topic: "aio/schemas", payload: joined });
    assert.equal(discoveryOf(output, "aio_105").payload.device.name, "new");
});

test("a new sensor ID brings discovery before the state", () => {
    const { send, warnings, context } = decoder(GROUP_SCHEMAS);
    const first = send(packet("6404b901a23f5801"));
    assert.deepEqual(topics(first), ["homeassistant/device/aio_100/config", "aio/100/state"]);
    const components = discoveryOf(first, "aio_100").payload.components;
    assert.deepEqual(Object.keys(components), [
        "aio_100_battery_voltage", "aio_100_ds18b20_3fa2", "aio_100_rssi", "aio_100_snr",
    ]);
    assert.deepEqual(components.aio_100_ds18b20_3fa2, {
        platform: "sensor",
        unique_id: "aio_100_ds18b20_3fa2",
        name: "ds18b20 3fa2",
        state_topic: "aio/100/state",
        value_template: "{{ value_json.ds18b20.get('3fa2') }}",
        unit_of_measurement: "°C",
        device_class: "temperature",
        state_class: "measurement",
        expire_after: 150,
    });

    // The same sensors again, or fewer: state only.
    assert.deepEqual(topics(send(packet("6404b901a23f5901"))), ["aio/100/state"]);
    assert.deepEqual(topics(send(packet("6404b901"))), ["aio/100/state"]);

    // A new sensor: discovery again, with both.
    const second = send(packet(`6404b901${TWO_SENSORS}`));
    assert.deepEqual(topics(second), ["homeassistant/device/aio_100/config", "aio/100/state"]);
    assert.deepEqual(Object.keys(discoveryOf(second, "aio_100").payload.components), [
        "aio_100_battery_voltage", "aio_100_ds18b20_0001", "aio_100_ds18b20_3fa2", "aio_100_rssi", "aio_100_snr",
    ]);
    // Kept sorted per node and source, whatever order they came in.
    assert.deepEqual(context.get("aio_group_keys"), { "100.ds18b20": ["0001", "3fa2"] });
    assert.deepEqual(warnings, []);
});

test("a new sensor ID republishes the declared device with it, and the node's own", () => {
    const schemas = {
        ...GROUP_SCHEMAS,
        devices: { heating: { name: "Heating", sources: [{ node: 100, source: "ds18b20" }] } },
    };
    const { send } = decoder(schemas);
    const first = send(packet("6404b901a23f5801"));
    assert.deepEqual(topics(first), [
        "homeassistant/device/aio_100/config",
        "homeassistant/device/aio_heating/config",
        "aio/100/state",
    ]);
    assert.deepEqual(Object.keys(discoveryOf(first, "aio_100").payload.components), [
        "aio_100_battery_voltage", "aio_100_rssi", "aio_100_snr",
    ]);
    assert.deepEqual(Object.keys(discoveryOf(first, "aio_heating").payload.components), ["aio_100_ds18b20_3fa2"]);

    const second = send(packet(`6404b901${TWO_SENSORS}`));
    assert.deepEqual(topics(second), topics(first));
    assert.deepEqual(Object.keys(discoveryOf(second, "aio_heating").payload.components), [
        "aio_100_ds18b20_0001", "aio_100_ds18b20_3fa2",
    ]);
});

test("aio/schemas and HA online republish the sensor IDs seen so far", () => {
    const { send } = decoder(GROUP_SCHEMAS);
    send(packet(`6404b901${TWO_SENSORS}`));
    const online = send({ topic: "homeassistant/status", payload: "online" });
    const schemas = send({ topic: "aio/schemas", payload: GROUP_SCHEMAS });
    for (const output of [online, schemas]) {
        assert.deepEqual(Object.keys(discoveryOf(output, "aio_100").payload.components), [
            "aio_100_battery_voltage", "aio_100_ds18b20_0001", "aio_100_ds18b20_3fa2", "aio_100_rssi", "aio_100_snr",
        ]);
    }

    // Before any packet there are none.
    const fresh = decoder().send({ topic: "aio/schemas", payload: GROUP_SCHEMAS });
    assert.deepEqual(Object.keys(discoveryOf(fresh, "aio_100").payload.components), [
        "aio_100_battery_voltage", "aio_100_rssi", "aio_100_snr",
    ]);
});

test("an unknown node that sends ds18b20", () => {
    const { send, warnings } = decoder(GROUP_SCHEMAS);
    const first = send(packet("6901a23f5801"));
    assert.deepEqual(topics(first), ["homeassistant/device/aio_105/config", "aio/105/state"]);
    assert.deepEqual(stateOf(first).payload, { ds18b20: { "3fa2": 21.5 }, rssi: -71, snr: 9.5 });
    const components = discoveryOf(first, "aio_105").payload.components;
    assert.deepEqual(Object.keys(components), ["aio_105_ds18b20_3fa2", "aio_105_rssi", "aio_105_snr"]);
    assert.equal(components.aio_105_ds18b20_3fa2.expire_after, undefined);

    // A new sensor: its device again, with both.
    const second = send(packet(`6901${TWO_SENSORS}`));
    assert.deepEqual(topics(second), ["homeassistant/device/aio_105/config", "aio/105/state"]);
    assert.deepEqual(Object.keys(discoveryOf(second, "aio_105").payload.components), [
        "aio_105_ds18b20_0001", "aio_105_ds18b20_3fa2", "aio_105_rssi", "aio_105_snr",
    ]);
    assert.deepEqual(warnings, []);
});

test("a broken schemas.json is ignored", () => {
    const { send, warnings } = decoder(SCHEMAS);
    assert.equal(send({ topic: "aio/schemas", payload: "" }), null);
    assert.equal(warnings.length, 1);
    // The old one still decodes.
    assert.equal(stateOf(send(packet("6404b9"))).payload.battery.voltage, 3.7);
});

test("a bit field gives one true or false per flag, and not the number", () => {
    const { send, warnings } = decoder(BIT_SCHEMAS);
    // flags 0x0a: bits 1 and 3; mode 7; more 0x80000000: bit 31.
    assert.deepEqual(stateOf(send(packet("64ca" + "0a" + "07" + "00000080"))).payload.flags, {
        error: true, pump: true, mode: 7, top: true,
    });
    // flags 0x02: bit 1 only; more 0x7fffffff: everything but bit 31.
    assert.deepEqual(stateOf(send(packet("64ca" + "02" + "07" + "ffffff7f"))).payload.flags, {
        error: true, pump: false, mode: 7, top: false,
    });
    // Other bits don't matter.
    assert.deepEqual(stateOf(send(packet("64ca" + "f5" + "07" + "00000000"))).payload.flags, {
        error: false, pump: false, mode: 7, top: false,
    });
    assert.deepEqual(warnings, []);
});

test("a missing bit field makes all its flags null", () => {
    const { send } = decoder(BIT_SCHEMAS);
    assert.deepEqual(stateOf(send(packet("64ca" + "ff" + "07" + "ffffffff"))).payload.flags, {
        error: null, pump: null, mode: 7, top: null,
    });
});

test("a bit field's source missing from the packet makes its flags null", () => {
    const schemas = { ...BIT_SCHEMAS, kinds: { ...BIT_SCHEMAS.kinds, 4: SCHEMAS.kinds[4] } };
    schemas.nodes = { 100: { name: "flagged", heartbeat: 60, sources: ["battery", "flags"] } };
    const { send } = decoder(schemas);
    assert.deepEqual(stateOf(send(packet("6404b9"))).payload.flags, {
        error: null, pump: null, mode: null, top: null,
    });
});

test("a bit field becomes one binary_sensor per flag", () => {
    const output = decoder().send({ topic: "aio/schemas", payload: BIT_SCHEMAS });
    const components = discoveryOf(output, "aio_100").payload.components;
    assert.deepEqual(Object.keys(components), [
        "aio_100_flags_error", "aio_100_flags_pump", "aio_100_flags_mode", "aio_100_flags_top",
        "aio_100_rssi", "aio_100_snr",
    ]);
    assert.deepEqual(components.aio_100_flags_error, {
        platform: "binary_sensor",
        unique_id: "aio_100_flags_error",
        name: "flags error",
        state_topic: "aio/100/state",
        value_template: "{{ value_json.flags.error }}",
        device_class: "problem",
        expire_after: 150,
        payload_on: "True",
        payload_off: "False",
    });
    // Without a device class, the flag has none.
    assert.equal(components.aio_100_flags_pump.platform, "binary_sensor");
    assert.equal("device_class" in components.aio_100_flags_pump, false);
    assert.equal(components.aio_100_flags_mode.platform, "sensor");
});
