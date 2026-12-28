// Threads the round walls you've selected. The outside of a peg gets bolt threads, the inside of a hole gets tapped.
const walls = pickedWalls();
if (!walls.length) {
    wait(selection.solids.length ? "You've got the whole part selected. Click it again to pick just the round wall."
        : "Click a round wall in Plasticity");
}
const round = value => Math.round(value * 100) / 100;

// A hole drilled for M8 is about 6.8 mm wide, so holes match on the drill size and pegs on the full size.
const drill = ([size, pitch], hole) => hole ? size - pitch : size;
const custom = settings.thread === "Custom", fine = settings.thread === "Fine";

// The standard thread that goes with this wall, and whether the wall is really the right width for it.
function match(wall) {
    const width = wall.radius * 2 / mm, off = found => Math.abs(drill(found.sizes, wall.hole) - width);
    const every = (table, kind) => Object.entries(table).map(([name, sizes]) => ({ name, sizes, kind }));
    const options = custom
        ? [...every(METRIC, "coarse"), ...every(FINE, "fine")].filter(found => Math.abs(found.sizes[1] - settings.pitch) < 1e-9)
        : fine ? every(FINE, "fine") : every(METRIC, "coarse");
    if (!options.length) return null;
    const fits = found => off(found) <= (wall.hole ? found.sizes[1] * 0.15 : 0.05);
    const nearest = options.reduce((best, next) => off(next) < off(best) ? next : best);
    if (fits(nearest)) return { ...nearest, fits: true };
    // An 8 mm hole is most likely meant for an M8 bolt.
    const meant = wall.hole && options.find(found => Math.abs(found.sizes[0] - width) <= 0.25);
    return { ...(meant || nearest), fits: false, slides: !!meant };
}

// Says how thick the wall really is, how deep the threads go, and what would fit instead.
function tooThin(wall, solidTo, cuts, needs, slack) {
    let thick = 0, past = needs;
    for (let i = 0; i < 12; i++) {
        const half = (thick + past) / 2;
        if (solidTo(half)) thick = half; else past = half;
    }
    const most = (thick - slack) / 0.5913 / mm; // the coarsest pitch that still leaves a little wall
    const pitches = [...new Set([...Object.values(METRIC), ...Object.values(FINE)].map(sizes => sizes[1]))];
    const best = Math.max(...pitches.filter(pitch => pitch <= most));
    const width = wall.radius * 2 / mm;
    const fineFits = !custom && !fine && Object.values(FINE).some(sizes =>
        Math.abs(drill(sizes, wall.hole) - width) <= (wall.hole ? sizes[1] * 0.15 : 0.05) && sizes[1] <= most);
    const what = wall.hole ? `There's only ${round(thick / mm)} mm of material around this hole` : `This wall is only ${round(thick / mm)} mm thick`;
    const fix = fineFits ? "Switch to Fine, or make it thicker."
        : best > 0 ? `Try Custom with a ${best} mm pitch or finer, or make it thicker.` : "Make it thicker.";
    return `${what}, and these threads cut ${round(cuts / mm)} mm deep, so they'd break through. ${fix}`;
}

function thread(body, wall) {
    const found = match(wall), out = wall.hole ? -1 : 1, standard = found?.fits;
    const pitch = (custom ? settings.pitch : found.sizes[1]) * mm;
    const slack = settings.clearance / 2 * mm;
    const full = standard && wall.hole ? found.sizes[0] / 2 * mm - wall.radius : 0.5413 * pitch;
    const surface = wall.radius - out * slack, deepest = surface - out * full;
    const width = `${round(wall.radius * 2 / mm)} mm ${wall.hole ? "hole" : "wall"}`;
    if (deepest <= pitch * 0.2) ask(`A ${round(pitch / mm)} mm pitch is too coarse for a ${width}`);

    // Right under a smooth wall it's all solid. Under old threads it's mostly grooves.
    const under = Array.from({ length: 9 }, (_, i) => wall.from + (wall.to - wall.from) * (i + 0.7) / 9.4);
    const skin = out * Math.min(pitch * 0.05, 0.02 * mm);
    if (solidShare(wall, body, wall.radius - skin, under) < 0.6 || solidShare(wall, body, wall.radius + skin, under) > 0.4) {
        ask("This wall already has threads");
    }

    // How far to go, and whether each end is open air or runs into something.
    let from = wall.from, to = wall.to;
    const cut_short = !settings.whole && settings.length * mm < to - from;
    if (cut_short && settings.flip) from = to - settings.length * mm;
    else if (cut_short) to = from + settings.length * mm;
    if (to - from < pitch) ask(`That's too short for a ${round(pitch / mm)} mm pitch`);
    const blocked = (end, way) => Math.abs(end - (way < 0 ? wall.from : wall.to)) > 1e-9
        || solidShare(wall, body, wall.radius + out * pitch * 0.1, [0.25, 0.5, 1, 1.5].map(k => end + way * k * pitch)) > 0;
    const stops = [blocked(from, -1), blocked(to, 1)];
    const low = from + pitch * (stops[0] ? 0.05 : -1.5), high = to + pitch * (stops[1] ? -0.05 : 1.5);

    const heights = [0.03, 0.15, 0.3, 0.5, 0.7, 0.85, 0.97].map(k => from + (to - from) * k);
    const solidTo = deep => solidShare(wall, body, wall.radius - out * deep, heights) === 1;
    const cuts = out * (wall.radius - deepest), needs = cuts + pitch * 0.05;
    if (!solidTo(needs)) ask(tooThin(wall, solidTo, cuts, needs, slack));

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
    if (standard) {
        tell(`${width}: ${found.name} ${found.kind}, ${round(pitch / mm)} mm pitch`);
    } else {
        tell(`${width}: ${found?.slides ? `too wide for ${found.name}` : "not a standard size"}, ${round(pitch / mm)} mm pitch`);
        const wanted = found && `For ${found.name} ${found.kind}, make it ${Math.round(drill(found.sizes, wall.hole) * 10) / 10} mm wide.`;
        if (found?.slides) warn(`An ${found.name} bolt just slides through this hole. ${wanted}`);
        else warn(`Store-bought ${wall.hole ? "bolts" : "nuts"} won't fit this ${wall.hole ? "hole" : "wall"}. ${wanted || "It only fits a part made to match."}`);
    }
    return done[0];
}

if (!settings.clearance) tell("No print clearance, so it'll be tight if you print it");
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
