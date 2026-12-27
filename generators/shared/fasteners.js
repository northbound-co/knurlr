// Helpers for anything with threads. Everything here is in meters.
const mm = 0.001;
const { StartCap, EndCap } = enums.TrackRole;
const level = z => ({ ...csys.XY, origins: [0, 0, z] });
const rim = (report, cap) => q.edges(q.of(q.faces(q.madeBy(report, cap))));
const cut = (bodies, tools) => op.boolean(bodies, tools, { operations: enums.OperationType.Difference }).results;
const join = (bodies, more) => op.boolean(bodies, more, { operations: enums.OperationType.Union }).results;
const overlap = (bodies, more) => op.boolean(bodies, more, { operations: enums.OperationType.Intersection }).results;

// ISO metric coarse threads: diameter and pitch, in millimeters.
const METRIC = {
    "M2": [2, 0.4], "M2.5": [2.5, 0.45], "M3": [3, 0.5], "M4": [4, 0.7], "M5": [5, 0.8],
    "M6": [6, 1], "M8": [8, 1.25], "M10": [10, 1.5], "M12": [12, 1.75], "M14": [14, 2], "M16": [16, 2],
    "M18": [18, 2.5], "M20": [20, 2.5], "M22": [22, 2.5], "M24": [24, 3], "M27": [27, 3], "M30": [30, 3.5],
    "M33": [33, 3.5], "M36": [36, 4], "M42": [42, 4.5], "M48": [48, 5], "M56": [56, 5.5], "M64": [64, 6],
};

// The usual ISO metric fine pitches. Some sizes have more than one, so always show the pitch too.
const FINE = {
    "M2": [2, 0.25], "M2.5": [2.5, 0.35], "M3": [3, 0.35], "M4": [4, 0.5], "M5": [5, 0.5], "M6": [6, 0.75],
    "M8": [8, 1], "M10": [10, 1.25], "M12": [12, 1.25], "M14": [14, 1.5], "M16": [16, 1.5], "M18": [18, 1.5],
    "M20": [20, 1.5], "M22": [22, 1.5], "M24": [24, 2], "M27": [27, 2], "M30": [30, 2], "M33": [33, 2],
    "M36": [36, 3], "M42": [42, 3], "M48": [48, 3], "M56": [56, 4], "M64": [64, 4],
};

// A rod standing on z = bottom, with its tip chamfered. The threads run up past `top` on purpose, so whatever
// sits on top of it hides where they stop.
function threadedRod({ radius, pitch, bottom, top, threads = true }) {
    const depth = 0.5413 * pitch, root = radius - depth;
    const rod = op.makeCylinders(radius, top - bottom, level(bottom));
    const body = op.chamfer(rim(rod, StartCap), depth * 1.15).results;
    if (!threads) return body;

    // The cutter is a 60 degree V with a flat bottom, swept up a helix. Its angle is locked to the rod's axis.
    const inner = pitch / 8, outer = inner + depth * Math.tan(Math.PI / 6), extra = pitch * 0.2;
    const start = bottom - pitch * 1.5, turns = (top + pitch * 0.6 - start) / pitch;
    const [path] = op.makeHelices(root, pitch * turns, turns, level(start)).results;
    const at = (r, z) => [r, 0, start + z];
    const [wire] = op.makePolylines([
        ...at(root, -inner), ...at(radius, -outer), ...at(radius + extra, -outer),
        ...at(radius + extra, outer), ...at(radius, outer), ...at(root, inner), ...at(root, -inner),
    ]).results;
    const profile = sketch({ origins: [0, 0, start], xAxes: axes.X, zAxes: axes._Y }, wire).results;
    const cutter = op.sweep(profile, path, { lockDirections: axes.Z, topologyForm: enums.BodyTopology.Minimal }).results;
    const threaded = cut(body, cutter);
    op.delete([path, wire, ...profile]);
    return threaded;
}

// Cuts a hex key socket down from z = top, with a drill point below it and a small lead-in.
function hexSocket(body, { key, depth, top }) {
    const sheet = op.makeSheetPolygons(key / Math.sqrt(3), 6, level(top - depth)).results;
    const hex = op.extrude(sheet, axes.Z, { distances: depth + key * 0.05 }).results;
    op.delete(sheet);
    const drill = op.makeCylinders(key * 0.49, key * 0.25, level(top - depth - key * 0.18));
    const point = op.chamfer(rim(drill, StartCap), key * 0.17).results;
    const sink = op.makeCylinders(key * 0.608, key * 0.1, level(top - key * 0.06));
    const lead = op.chamfer(rim(sink, StartCap), key * 0.058).results;
    return cut(body, [...hex, ...point, ...lead]);
}

// Straight knurling: little grooves up the side of something round.
function straightKnurl(body, { radius, from, to, spacing }) {
    const count = Math.round(2 * Math.PI * radius / spacing), size = spacing * 0.36, origins = [];
    for (let i = 0; i < count; i++) {
        const angle = i * 2 * Math.PI / count, r = radius + size * 0.4;
        origins.push(r * Math.cos(angle), r * Math.sin(angle), from);
    }
    return cut(body, op.makeCylinders(size, to - from, { origins, xAxes: axes.X, zAxes: axes.Z }).results);
}
