// Threads the round walls you've selected. The outside of a peg gets bolt threads, the inside of a hole gets tapped.
const walls = pickedWalls();
if (!walls.length) ask("Click a round wall in Plasticity");
const round = value => Math.round(value * 100) / 100;

// A hole drilled for M8 is about 6.8 mm wide, so holes match on the drill size and pegs on the full size.
const drill = ([size, pitch], hole) => hole ? size - pitch : size;
function closest(wall) {
    const width = wall.radius * 2 / mm;
    const [name, sizes] = Object.entries(METRIC).reduce((best, next) =>
        Math.abs(drill(next[1], wall.hole) - width) < Math.abs(drill(best[1], wall.hole) - width) ? next : best);
    const fits = Math.abs(drill(sizes, wall.hole) - width) <= (wall.hole ? sizes[1] * 0.15 : 0.05);
    return { name, size: sizes[0], pitch: sizes[1], fits };
}

function thread(body, wall) {
    const match = closest(wall), out = wall.hole ? -1 : 1;
    const pitch = (settings.auto ? match.pitch : settings.pitch) * mm;
    const standard = match.fits && Math.abs(match.pitch * mm - pitch) < 1e-9;
    const slack = settings.clearance / 2 * mm;
    const full = standard && wall.hole ? match.size / 2 * mm - wall.radius : 0.5413 * pitch;
    const surface = wall.radius - out * slack, deepest = surface - out * full;
    const width = `${round(wall.radius * 2 / mm)} mm ${wall.hole ? "hole" : "wall"}`;
    if (deepest <= pitch * 0.2) ask(`A ${round(pitch / mm)} mm pitch is too coarse for a ${width}`);

    // How far to go, and whether each end is open air or runs into something.
    let from = wall.from, to = wall.to;
    const cut_short = !settings.whole && settings.length * mm < to - from;
    if (cut_short && settings.flip) from = to - settings.length * mm;
    else if (cut_short) to = from + settings.length * mm;
    if (to - from < pitch) ask(`That's too short for a ${round(pitch / mm)} mm pitch`);
    const blocked = (end, way) => Math.abs(end - (way < 0 ? wall.from : wall.to)) > 1e-9
        || solidAt(wall, body, wall.radius + out * pitch * 0.1, [0.25, 0.5, 1, 1.5].map(k => end + way * k * pitch));
    const stops = [blocked(from, -1), blocked(to, 1)];
    const low = from + pitch * (stops[0] ? 0.05 : -1.5), high = to + pitch * (stops[1] ? -0.05 : 1.5);

    const middle = [0.1, 0.3, 0.5, 0.7, 0.9].map(k => from + (to - from) * k);
    if (!solidAt(wall, body, deepest - out * pitch * 0.05, middle, true)) {
        ask(`This ${wall.hole ? "part" : "wall"} is too thin for a ${round(pitch / mm)} mm pitch. Try a finer one.`);
    }

    // Print clearance shaves the wall first, then the threads go into what's left.
    if (slack) {
        const shave = op.makeCylinders(wall.hole ? surface : wall.radius + pitch * 0.3, high - low, along(wall, low)).results;
        [body] = cut([body], wall.hole ? shave : cut(shave, op.makeCylinders(surface, high - low, along(wall, low)).results));
    }

    // The cutter is a 60 degree V with a flat bottom, swept up a helix.
    const extra = pitch * 0.2 + slack, inner = pitch / 8, outer = inner + full * Math.tan(Math.PI / 6);
    const start = low - pitch, turns = (high - low) / pitch + 2;
    const [path] = op.makeHelices(deepest, pitch * turns, turns, along(wall, start)).results;
    const at = (radius, height) => move(move(wall.origin, wall.z, start + height), wall.x, radius);
    const [wire] = op.makePolylines([
        ...at(deepest, -inner), ...at(surface, -outer), ...at(surface + out * extra, -outer),
        ...at(surface + out * extra, outer), ...at(surface, outer), ...at(deepest, inner), ...at(deepest, -inner),
    ]).results;
    const profile = sketch({ origins: along(wall, start).origins, xAxes: wall.x, zAxes: wall.y.map(v => -v) }, wire).results;
    const swept = op.sweep(profile, path, { lockDirections: wall.z, topologyForm: enums.BodyTopology.Minimal }).results;
    const reach = Math.max(deepest, wall.radius) + pitch;
    const cutter = overlap(swept, op.makeCylinders(reach, high - low, along(wall, low)).results);
    const done = cut([body], cutter);
    op.delete([path, wire, ...profile]);
    if (done.length !== 1) ask("That would cut the part in two. Try a finer pitch.");
    tell(`${width}, ${standard ? `threaded for ${match.name}` : `${round(pitch / mm)} mm pitch`}`);
    return done[0];
}

const bodies = new Map();
for (const wall of walls) bodies.set(wall.body, thread(bodies.get(wall.body) ?? wall.body, wall));
let finished = [...bodies.values()];

// You can't see into a hole, so the preview slices the part open.
if (previewing && walls.some(wall => wall.hole)) {
    const wall = walls.find(found => found.hole), [body] = [bodies.get(wall.body)];
    const box = list(ev.boxes([body]).bboxes), size = Math.hypot(box[3] - box[0], box[4] - box[1], box[5] - box[2]) * 2;
    // Slice off the half that faces the camera.
    const front = [0.3, -1, 0.4], side = move(front, wall.z, -dot(front, wall.z));
    const toward = Math.hypot(...side) > 0.1 ? unit(side) : wall.x;
    const slab = op.makeCylinders(size, size, {
        origins: move(wall.origin, wall.z, (wall.from + wall.to) / 2), xAxes: wall.z, zAxes: toward,
    }).results;
    finished = [...finished.filter(other => other !== body), ...cut([body], slab)];
}
return finished;
