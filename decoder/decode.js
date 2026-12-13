// aio decoder: turns LoRa packets into Home Assistant sensors, driven by
// schemas.json, with no per-kind code. ARCHITECTURE.md, "Decoding & Home
// Assistant", has the rules.
//
// Set it up once in Node-RED:
// 1. A function node with 2 outputs, and this whole file pasted in as its
//    body (the "On Message" tab).
// 2. Three MQTT in nodes, each with output "auto-detect", into the function
//    node: `aio/schemas`, `homeassistant/status` and
//    `omg/openmqttgateway/LORAtoMQTT`.
// 3. Output 1 (legacy packets, unchanged) into the legacy flow, in place of
//    its own MQTT in node.
// 4. Output 2 into an MQTT out node with Topic, QoS and Retain left empty,
//    so they come from each message.
// 5. Deploy, then `cargo xtask schemas --publish`.
// Paste this file again only when it changes; changes to nodes.toml arrive
// over `aio/schemas`.
// To keep sensor IDs across Node-RED restarts, set a persistent default
// context store (`contextStorage` with `localfilesystem` in settings.js);
// without it, they come back with each node's next packet.

// Flow context keys: the latest schemas.json; node ID -> sources of the
// nodes that send but aren't in schemas.json; and `<node_id>.<source>` ->
// the repeated-group keys (like DS18B20 sensor IDs) seen so far, sorted.
const SCHEMAS = "aio_schemas";
const UNKNOWN = "aio_unknown_nodes";
const GROUP_KEYS = "aio_group_keys";

// The wire types: size in bytes, how to read one (little-endian), and the
// missing value (MAX unsigned, MIN signed).
const TYPES = {
    u8: { size: 1, read: (view, i) => view.getUint8(i), missing: 0xff },
    i8: { size: 1, read: (view, i) => view.getInt8(i), missing: -0x80 },
    u16: { size: 2, read: (view, i) => view.getUint16(i, true), missing: 0xffff },
    i16: { size: 2, read: (view, i) => view.getInt16(i, true), missing: -0x8000 },
    u32: { size: 4, read: (view, i) => view.getUint32(i, true), missing: 0xffffffff },
    i32: { size: 4, read: (view, i) => view.getInt32(i, true), missing: -0x80000000 },
};

if (msg.topic === "aio/schemas") {
    return keepSchemas(msg.payload);
}
if (msg.topic === "homeassistant/status") {
    // HA has restarted: it needs the discovery messages again.
    const schemas = flow.get(SCHEMAS);
    return msg.payload === "online" && schemas ? [null, discovery(schemas)] : null;
}
return decodePacket(msg);

// Keeps a new schemas.json in flow context and publishes discovery from it.
// The retained one also arrives when Node-RED starts.
function keepSchemas(schemas) {
    const valid =
        schemas && typeof schemas === "object" && schemas.kinds && schemas.nodes && schemas.devices
        && Array.isArray(schemas.reserved_node_ids);
    if (!valid) {
        node.warn("aio/schemas holds no schemas.json; is the MQTT in node set to auto-detect?");
        return null;
    }
    flow.set(SCHEMAS, schemas);
    return [null, discovery(schemas)];
}

// One packet from OpenMQTTGateway: a legacy packet goes to output 1 as it
// is, every other packet becomes the state JSON of its node.
function decodePacket(msg) {
    const schemas = flow.get(SCHEMAS);
    if (!schemas) {
        node.warn("no schemas.json yet, so the packet is dropped; run `cargo xtask schemas --publish`");
        return null;
    }
    const hex = msg.payload && msg.payload.hex;
    if (typeof hex !== "string" || !/^([0-9a-f]{2})+$/i.test(hex)) {
        node.warn(`no packet in the message on ${msg.topic}; is the MQTT in node set to auto-detect?`);
        return null;
    }
    const bytes = Uint8Array.from(hex.match(/../g), (byte) => parseInt(byte, 16));
    const nodeId = bytes[0];
    if (schemas.reserved_node_ids.includes(nodeId)) {
        return [msg, null];
    }

    let read;
    try {
        read = readSections(schemas, bytes);
    } catch (e) {
        node.warn(`packet ${hex} from node ${nodeId} dropped: ${e.message}`);
        return null;
    }
    const { sections, keys } = read;

    // New sensors to announce: a group key not seen before, or an unknown
    // node's first packet.
    let announce = learnKeys(nodeId, keys);
    const known = schemas.nodes[nodeId];
    if (!known) {
        // Not in nodes.toml: on its first packet, a default device with the
        // sources it sent.
        const unknown = flow.get(UNKNOWN) || {};
        if (!(nodeId in unknown)) {
            unknown[nodeId] = Object.keys(sections);
            flow.set(UNKNOWN, unknown);
            announce = true;
        }
    } else {
        const sent = Object.keys(sections);
        const same = sent.length === known.sources.length && sent.every((s) => known.sources.includes(s));
        if (!same) {
            node.warn(
                `node ${known.name} (${nodeId}) sent [${sent.join(", ")}], `
                + `but nodes.toml gives it [${known.sources.join(", ")}]`,
            );
        }
        // A missing source's fixed fields become null, so HA shows them as
        // unknown instead of keeping an old value. Its group entries need
        // nothing: their sensors show a missing entry as unknown anyway.
        for (const source of known.sources) {
            const kind = kindOf(schemas, source);
            if (kind && !(source in sections)) {
                sections[source] = Object.fromEntries(
                    kind.fields.flatMap(stateKeys).map((key) => [key, null]),
                );
            }
        }
    }

    // Discovery first, so HA knows the sensors when the state arrives.
    const out = announce ? devicesOf(schemas, nodeId) : [];
    const state = { ...sections, rssi: msg.payload.rssi ?? null, snr: msg.payload.snr ?? null };
    out.push({ topic: `aio/${nodeId}/state`, payload: state, retain: false });
    return [null, out];
}

// Remembers the group keys of one packet, per `<node_id>.<source>`, and
// never forgets them. Returns whether one of them is new.
function learnKeys(nodeId, keys) {
    const remembered = flow.get(GROUP_KEYS) || {};
    let learned = false;
    for (const [source, sent] of Object.entries(keys)) {
        const id = `${nodeId}.${source}`;
        const old = remembered[id] || [];
        const fresh = sent.filter((key) => !old.includes(key));
        if (fresh.length > 0) {
            remembered[id] = [...old, ...fresh].sort();
            learned = true;
        }
    }
    if (learned) {
        flow.set(GROUP_KEYS, remembered);
    }
    return learned;
}

// The discovery messages of every device that holds a sensor of the node:
// its default device, and each declared device with one of its sources.
function devicesOf(schemas, nodeId) {
    const topic = `aio/${nodeId}/state`;
    return discovery(schemas).filter((msg) =>
        Object.values(msg.payload.components).some((component) => component.state_topic === topic),
    );
}

// One retained discovery message per HA device: each node's default device
// with its sources that no declared device takes, plus RSSI and SNR; each
// declared device; and each unknown node seen so far.
function discovery(schemas) {
    // `<node_id>.<source>` of every source in a declared device.
    const declared = new Set();
    for (const device of Object.values(schemas.devices)) {
        for (const { node: nodeId, source } of device.sources) {
            declared.add(`${nodeId}.${source}`);
        }
    }

    const messages = [];
    for (const [nodeId, known] of Object.entries(schemas.nodes)) {
        const components = {};
        for (const source of known.sources) {
            if (!declared.has(`${nodeId}.${source}`)) {
                Object.assign(components, sourceComponents(schemas, nodeId, source, known.heartbeat));
            }
        }
        Object.assign(components, signalComponents(nodeId, known.heartbeat));
        messages.push(deviceConfig(`aio_${nodeId}`, known.name, components));
    }
    for (const [key, device] of Object.entries(schemas.devices)) {
        const components = {};
        for (const { node: nodeId, source } of device.sources) {
            const heartbeat = schemas.nodes[nodeId].heartbeat;
            Object.assign(components, sourceComponents(schemas, nodeId, source, heartbeat));
        }
        messages.push(deviceConfig(`aio_${key}`, device.name, components));
    }
    for (const [nodeId, sources] of Object.entries(flow.get(UNKNOWN) || {})) {
        if (!(nodeId in schemas.nodes)) {
            messages.push(unknownDevice(schemas, nodeId, sources));
        }
    }
    return messages;
}

// The default device of a node that isn't in schemas.json. Without a
// heartbeat, its sensors never expire.
function unknownDevice(schemas, nodeId, sources) {
    const components = {};
    for (const source of sources) {
        Object.assign(components, sourceComponents(schemas, nodeId, source, null));
    }
    Object.assign(components, signalComponents(nodeId, null));
    return deviceConfig(`aio_${nodeId}`, `aio ${nodeId}`, components);
}

// The discovery message of one device. `id` is `aio_<node_id>` or `aio_<key>`.
function deviceConfig(id, name, components) {
    return {
        topic: `homeassistant/device/${id}/config`,
        payload: {
            device: { identifiers: [id], name },
            origin: { name: "aio decoder" },
            components,
        },
        retain: true,
    };
}

// One sensor per fixed field of a node's source (one binary_sensor per
// flag of a bit field), then one per group key seen so far and group field.
// None while the source isn't ported yet.
function sourceComponents(schemas, nodeId, source, heartbeat) {
    const components = {};
    // `key` is where the value sits in the source's state object.
    const add = (key, name, path, field) => {
        const id = `aio_${nodeId}_${source}_${key}`;
        components[id] = sensor(id, name, nodeId, path, heartbeat, {
            unit_of_measurement: field.unit,
            device_class: field.device_class,
            state_class: field.state_class,
        });
    };
    const kind = kindOf(schemas, source);
    if (!kind) {
        return components;
    }
    for (const field of kind.fields) {
        if (!field.bits) {
            add(field.key, `${source} ${field.key}`, `${source}.${field.key}`, field);
            continue;
        }
        for (const bit of field.bits) {
            const id = `aio_${nodeId}_${source}_${bit.key}`;
            components[id] = binarySensor(
                id, `${source} ${bit.key}`, nodeId, `${source}.${bit.key}`, heartbeat, bit.device_class,
            );
        }
    }
    const group = kind.group;
    const keys = (group && (flow.get(GROUP_KEYS) || {})[`${nodeId}.${source}`]) || [];
    for (const hex of keys) {
        for (const field of group.fields) {
            const key = entryKey(group, hex, field);
            // `.get` renders None for an entry missing from a packet, which
            // HA shows as unknown.
            add(key, `${source} ${entryKey(group, hex, field, " ")}`, `${source}.get('${key}')`, field);
        }
    }
    return components;
}

// RSSI and SNR of a node's packets, from OpenMQTTGateway, as diagnostics.
function signalComponents(nodeId, heartbeat) {
    const rssi = `aio_${nodeId}_rssi`;
    const snr = `aio_${nodeId}_snr`;
    return {
        [rssi]: sensor(rssi, "RSSI", nodeId, "rssi", heartbeat, {
            unit_of_measurement: "dBm",
            device_class: "signal_strength",
            state_class: "measurement",
            entity_category: "diagnostic",
        }),
        [snr]: sensor(snr, "SNR", nodeId, "snr", heartbeat, {
            unit_of_measurement: "dB",
            state_class: "measurement",
            entity_category: "diagnostic",
        }),
    };
}

// One sensor component. `path` is where its value sits in the node's state
// JSON, for example `battery.voltage`. Options without a value are left
// out. HA marks the sensor unavailable after 2.5 heartbeats without a packet.
function sensor(uniqueId, name, nodeId, path, heartbeat, options) {
    const component = {
        platform: "sensor",
        unique_id: uniqueId,
        name,
        state_topic: `aio/${nodeId}/state`,
        value_template: `{{ value_json.${path} }}`,
    };
    for (const [key, value] of Object.entries(options)) {
        if (value != null) {
            component[key] = value;
        }
    }
    if (heartbeat) {
        component.expire_after = Math.ceil(2.5 * heartbeat);
    }
    return component;
}

// One binary_sensor component for a flag of a bit field. The state holds
// true, false or null, which the template renders as True, False or None;
// HA shows None as unknown.
function binarySensor(uniqueId, name, nodeId, path, heartbeat, deviceClass) {
    return {
        ...sensor(uniqueId, name, nodeId, path, heartbeat, { device_class: deviceClass }),
        platform: "binary_sensor",
        payload_on: "True",
        payload_off: "False",
    };
}

// Reads the sections `{ [kind] [body] }+` after the node ID. Returns
// `sections`, source -> { field key or entry key -> value }, and `keys`,
// source -> the group keys in the packet, for kinds with a repeated group.
// A value is raw / divisor, or null when missing. Throws if the packet
// doesn't match the schemas.
function readSections(schemas, bytes) {
    if (bytes.length < 2) {
        throw new Error("no sections");
    }
    const view = new DataView(bytes.buffer);
    const sections = {};
    const keys = {};
    let i = 1;
    while (i < bytes.length) {
        const number = bytes[i];
        const kind = schemas.kinds[number];
        if (!kind) {
            throw new Error(`unknown kind ${number} at byte ${i}`);
        }
        if (kind.source in sections) {
            throw new Error(`kind ${number} twice`);
        }
        i += 1;
        const size = sizeOf(kind.fields);
        if (i + size > bytes.length) {
            throw new Error(`kind ${number} needs ${size} bytes, but only ${bytes.length - i} are left`);
        }
        const values = {};
        i = readFields(view, i, kind.fields, values, (field) => field.key);
        if (kind.group) {
            // No count field: the entries run to the end of the packet.
            keys[kind.source] = readEntries(view, i, number, kind.group, values);
            i = bytes.length;
        }
        sections[kind.source] = values;
    }
    return { sections, keys };
}

// Reads a repeated group's entries from byte i to the end of the packet
// into `values`. Each entry is the key, then the group's fields. Returns
// the keys as hex.
function readEntries(view, i, number, group, values) {
    const keySize = typeOf({ type: group.key_type }).size;
    const entrySize = keySize + sizeOf(group.fields);
    const left = view.byteLength - i;
    if (left % entrySize !== 0) {
        throw new Error(`kind ${number}'s entries take ${entrySize} bytes each, but ${left} are left`);
    }
    const keys = [];
    while (i < view.byteLength) {
        const hex = hexKey(view, i, keySize);
        if (keys.includes(hex)) {
            throw new Error(`${group.key} ${hex} twice`);
        }
        keys.push(hex);
        i = readFields(view, i + keySize, group.fields, values, (field) => entryKey(group, hex, field));
    }
    return keys;
}

// Reads `fields` in order from byte i into `values`, each under the name
// `nameOf(field)`. A bit field gives one true or false per flag instead,
// under the flag's key (only fixed fields have bits). Returns the byte
// after them.
function readFields(view, i, fields, values, nameOf) {
    for (const field of fields) {
        const type = typeOf(field);
        const raw = type.read(view, i);
        const missing = raw === type.missing;
        if (field.bits) {
            for (const bit of field.bits) {
                // `>>>` reads bit 31 of a u32 as 1, not as a sign.
                values[bit.key] = missing ? null : ((raw >>> bit.bit) & 1) === 1;
            }
        } else {
            values[nameOf(field)] = missing ? null : raw / field.divisor;
        }
        i += type.size;
    }
    return i;
}

// Where a fixed field's values sit in its source's state object: under its
// key, or under its flags' keys if it's a bit field.
function stateKeys(field) {
    return field.bits ? field.bits.map((bit) => bit.key) : [field.key];
}

// A group key as lowercase hex, 2 digits per byte, highest byte first: the
// u16 0x3fa2, sent as a2 3f, becomes "3fa2". A key is never missing.
function hexKey(view, i, size) {
    let hex = "";
    for (let at = i + size - 1; at >= i; at--) {
        hex += view.getUint8(at).toString(16).padStart(2, "0");
    }
    return hex;
}

// Where one field of a group entry sits in its source's state object: the
// entry's hex key, plus the field's key if the group has more than one
// field. `_` joins them in the state (`0001_a`), a space in sensor names.
function entryKey(group, hex, field, separator = "_") {
    return group.fields.length === 1 ? hex : `${hex}${separator}${field.key}`;
}

// The bytes `fields` take on the wire.
function sizeOf(fields) {
    return fields.reduce((sum, field) => sum + typeOf(field).size, 0);
}

function typeOf(field) {
    const type = TYPES[field.type];
    if (!type) {
        throw new Error(`decode.js doesn't know type ${field.type}; paste the new decode.js into Node-RED`);
    }
    return type;
}

// The kind of a source, or undefined while the source isn't ported yet.
function kindOf(schemas, source) {
    return Object.values(schemas.kinds).find((kind) => kind.source === source);
}
