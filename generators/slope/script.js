// Slopes things, like Plasticity's Draft but with less to know. You pick faces and the edge that stays put, and say how
// far the other side goes. There are three ways to get there: a rim gets a wedge spun around it, one flat face gets
// tilted, and walls get drafted.
const picked = list(selection.faces), held = list(selection.edges);
if (!picked.length) {
    wait(selection.solids.length ? "You've got the whole part selected. Click it again to pick just one face."
        : "Click a flat face or a round wall in Plasticity");
}
if (held.length > 1) wait("Pick just one edge to stay put");
const parts = [...new Set([...list(find.bodies(picked).bodies), ...(held.length ? list(find.bodies(held).bodies) : [])])];
if (parts.length > 1) wait("Stick to one part at a time");
const [body] = parts, [face] = picked, [hinge] = held;

const scale = { mm: 0.001, cm: 0.01, in: 0.0254 }[settings.units];
const say = length => `${Math.round(Math.abs(length) / scale * 100) / 100}${settings.units}`;
const lower = settings.way.startsWith("Lower"), way = lower ? -1 : 1, target = way * settings.distance * scale;
const degrees = angle => Math.round(Math.abs(angle) * 18000 / Math.PI) / 100;

const { Plane, Cone, Circle, Line, Cylinder } = enums.Class;
const shapeOf = thing => ev.geometryClasses([thing]).classes[0];
const edgesOf = one => list(find.edges([one]).edges);
const facesOn = edge => [...new Set(list(find.faces([edge]).faces))];
const isSeam = edge => shapeOf(edge) === Line && facesOn(edge).length === 1;
const normalOf = one => list(ev.facesNormals([one], list(ev.facesInteriorPoints([one]).uvs), [0]).normals);
const flip = v => v.map(n => -n);
const sides = z => { const x = unit(cross(Math.abs(z[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0], z)); return [x, cross(z, x)]; };
const tip = (thing, direction) => list(ev.extremes([thing], [...direction, ...sides(direction).flat()]).extremes);
const far = (things, direction, from) => Math.max(...things.map(thing => dot(tip(thing, direction).map((v, i) => v - from[i]), direction)));

const shapes = picked.map(shapeOf);
if (shapes.some(shape => ![Plane, Cylinder, Cone].includes(shape))) ask("This only works on flat faces and round walls, not curvy ones");
if (picked.length === 1 && shapes[0] === Plane) {
    const edges = edgesOf(face).filter(edge => !isSeam(edge)), cornered = edges.some(edge => shapeOf(edge) === Line);
    // The solid top of a cylinder has no inner edge, so it tips over like any other flat face. Holding its edge dishes it.
    const tips = settings.moves === "One side" || (edges.length === 1 && settings.moves === "Inner edge");
    if (cornered || (hinge === undefined && tips)) return tilt(cornered);
}
if (picked.length === 1 && shapes[0] !== Cylinder && !(shapes[0] === Cone && hinge !== undefined && isSteep())) return rim();
return draft();

// A cone that's more wall than rim, like a peg that already has some draft.
function isSteep() {
    const z = unit(list(ev.axes([face]).axes).slice(0, 3));
    return Math.abs(dot(normalOf(face), z)) < Math.SQRT1_2;
}

// Tries it on a copy first. It worked if the copy is still healthy and what you picked still touches
// the same faces. Breaking out the bottom touches a new one. `measure` gets the copy's
// version of the face, if you want a number back instead of a yes.
function works(change, measure) {
    const touching = (some, all) => some.map(one => [...new Set(edgesOf(one).flatMap(facesOn))].map(next => all.indexOf(next)).sort().join()).join(";");
    const before = list(find.faces([body]).faces), met = touching(picked, before), sick = ev.faults([body]).states.length;
    let copy;
    try {
        [copy] = list(op.copy([body]).results);
        const after = list(find.faces([copy]).faces);
        change(faces => faces.map(one => after[before.indexOf(one)]));
        const fine = list(find.faces([copy]).faces).length === before.length && touching(picked.map(one => after[before.indexOf(one)]), after) === met
            && ev.faults([copy]).states.length <= sick;
        return fine && (measure ? measure(after[before.indexOf(face)]) : true);
    } catch {
        return false;
    } finally {
        try { op.delete([copy]); } catch { /* it never got made */ }
    }
}

// Does it, or says how far it could go. `now` is where it sits already, and `build` makes the change for any distance.
function apply(now, build, word) {
    if (!works(build(target))) {
        let good = now, bad = target;
        for (let i = 0; i < 14; i++) { const half = (good + bad) / 2; if (works(build(half))) good = half; else bad = half; }
        const most = Math.floor(way * good / scale * 100 + 1e-6) / 100;
        const why = lower ? "That would cut right through the part." : "Something's in the way there.";
        ask(`${why} ${most > 0 ? `It can go about ${most}${settings.units} ${word}, and no further.` : "It can't go that way at all here."}`);
    }
    build(target)(faces => faces);
}

// One flat face, turned around the edge that stays. A round one has no straight edge to turn around, so it turns around
// the spot across from where it's aimed.
function tilt(cornered) {
    if (cornered) {
        idle("moves", "turn");
        if (hinge === undefined) wait("Now Shift+click the edge that should stay put");
        if (!edgesOf(face).includes(hinge)) wait("That edge isn't on this face. Shift+click one that is.");
        if (shapeOf(hinge) !== Line) ask("Pick a straight edge to stay put");
    }
    const normal = normalOf(face), axisOf = one => unit(list(ev.axes([one]).axes).slice(0, 3));

    // Level is square to the walls around the face, so a slope you already made can be changed or taken out again.
    // Rounded edges aren't walls, so look past them to the wall on the other side.
    const isRounding = one => ![Plane, Cylinder, Cone].includes(shapeOf(one)) || (shapeOf(one) === Cylinder && Math.abs(dot(axisOf(one), normal)) < 0.5);
    const beside = edgesOf(face).flatMap(facesOn).filter(one => one !== face);
    const around = beside.flatMap(one => isRounding(one) ? edgesOf(one).flatMap(facesOn).filter(next => next !== face && !isRounding(next)) : [one]);
    const flats = around.filter(one => shapeOf(one) === Plane).map(normalOf);
    const rounds = around.filter(one => shapeOf(one) !== Plane).map(axisOf);
    const guesses = [...rounds, ...flats.flatMap((a, i) => flats.slice(i + 1).map(b => cross(a, b)).filter(c => Math.hypot(...c) > 1e-3).map(unit))];
    const fits = guess => flats.length + rounds.length === around.length && Math.abs(dot(guess, normal)) > 0.17
        && flats.every(one => Math.abs(dot(one, guess)) < 1e-6) && rounds.every(one => Math.hypot(...cross(one, guess)) < 1e-6);
    let up = guesses.find(fits) ?? normal;
    if (dot(up, normal) < 0) up = flip(up);

    let at, across;
    if (cornered) {
        const line = ev.axes([hinge]), along = axisOf(hinge);
        at = list(line.origins).slice(0, 3);
        up = unit(move(up, along, -dot(up, along)));
        across = unit(cross(along, up));
        if (far([face], flip(across), at) > far([face], across, at)) across = flip(across);
        if (far([face], flip(across), at) > 1e-6) ask("Some of this face is on the other side of that edge. Pick an edge along the outside.");
    } else {
        // Aimed at the front to begin with, and it goes around from there.
        const front = Math.abs(up[1]) < 0.9 ? [0, -1, 0] : [0, 0, -1], start = unit(move(front, up, -dot(front, up)));
        const aim = settings.turn * Math.PI / 180, side = cross(up, start);
        across = start.map((v, i) => v * Math.cos(aim) + side[i] * Math.sin(aim));
        at = tip(face, flip(across));
    }
    const width = far([face], across, at);

    // The way the face should point for any distance, and the turn that gets it there.
    const facing = distance => { const angle = Math.atan2(distance, width); return up.map((v, i) => v * Math.cos(angle) - across[i] * Math.sin(angle)); };
    const turn = aim => {
        const axis = cross(normal, aim), s = Math.hypot(...axis), c = dot(normal, aim), spin = s < 1e-12 ? up : axis.map(v => v / s);
        const spun = v => { const side = cross(spin, v), k = dot(spin, v) * (1 - c); return v.map((n, i) => n * c + side[i] * s + spin[i] * k); };
        return [...spun([1, 0, 0]), 0, ...spun([0, 1, 0]), 0, ...spun([0, 0, 1]), 0, ...at.map((v, i) => v - spun(at)[i]), 1];
    };
    if (Math.hypot(...cross(normal, facing(target))) < 1e-7) ask("It's already exactly like that. Change the distance.");

    const lean = distance => twins => op.transformFaces(twins([face]), turn(facing(distance)));
    // Rounded edges and leaning walls slide the far side around, so aim a bit past or short until it lands on the number.
    const drop = one => dot(tip(one, across).map((v, i) => v - tip(one, flip(across))[i]), up);
    let extra = 0;
    for (let i = 0; i < 6; i++) {
        const got = works(lean(target + extra), drop);
        if (got === false || Math.abs(target - got) < 1e-8) break;
        extra += target - got;
    }
    const sideways = Math.abs(up[2]) < 0.5, word = sideways ? (lower ? "in" : "out") : (lower ? "lower" : "higher");
    const now = -dot(normal, across) / dot(normal, up) * width;
    apply(way * now > 0 && way * now < way * target ? now : 0, distance => lean(distance + (distance === target ? extra : 0)), word);

    const run = dot(tip(face, across).map((v, i) => v - tip(face, flip(across))[i]), across);
    tell(settings.distance ? `Other side: ${say(drop(face))} ${word}, ${degrees(Math.atan2(drop(face), run))}\u00b0 slope` : "Level again");
    if (settings.distance && edgesOf(face).filter(edge => !isSeam(edge)).length === 1) tell("Want a dish instead? Shift+click its edge.");
    return [body];
}

// One wall or a bunch of them, leaning in or out from the edge that stays.
function draft() {
    idle("moves", "turn");
    if (hinge === undefined) wait("Now Shift+click the edge that should stay put");
    const cap = facesOn(hinge).find(one => !picked.includes(one) && shapeOf(one) === Plane);
    if (!facesOn(hinge).some(one => picked.includes(one))) wait("That edge isn't on what you picked. Shift+click one that is.");
    if (cap === undefined) ask("There's no flat face along that edge to measure from. Try the edge at the other end.");
    const at = tip(hinge, axes.X);
    let pull = normalOf(cap), height = far(picked, pull, at), behind = far(picked, flip(pull), at);
    if (behind > height) [pull, height, behind] = [flip(pull), behind, height];
    if (behind > 1e-6) ask("These walls go both ways from that edge. Pick an edge at one end.");
    for (const [i, one] of picked.entries()) {
        const lean = shapes[i] === Plane ? Math.abs(dot(normalOf(one), pull)) : Math.hypot(...cross(unit(list(ev.axes([one]).axes).slice(0, 3)), pull));
        if (lean > (shapes[i] === Plane ? 0.87 : 1e-6)) ask("One of those isn't a wall going up from that edge");
    }
    const straight = picked.every((one, i) => shapes[i] === Cylinder || (shapes[i] === Plane && Math.abs(dot(normalOf(one), pull)) < 1e-7));
    if (straight && !target) ask("It's already straight. Change the distance.");
    apply(0, distance => twins => {
        const [bottom, ...walls] = twins([cap, ...picked]);
        op.draftFaces(walls, walls.map(() => bottom), pull, Math.atan2(-distance, height));
    }, lower ? "in" : "out");
    tell(settings.distance ? `Other end: ${say(target)} ${lower ? "in" : "out"}, ${degrees(Math.atan2(target, height))}\u00b0 draft` : "Straight again");
    if (picked.length > 1 || shapes[0] === Plane) return [body];

    const axis = ev.axes([face]), middle = list(axis.origins).slice(0, 3), end = tip(face, pull);
    const wide = spot => { const away = spot.map((v, i) => v - middle[i]); return Math.hypot(...move(away, pull, -dot(away, pull))); };
    const spot = list(ev.facesNormals([face], list(ev.facesInteriorPoints([face]).uvs), [0]).positions).map((v, i) => v - middle[i]);
    const hole = dot(normalOf(face), move(spot, pull, -dot(spot, pull))) < 0;
    tell(`${hole ? "Hole" : "Peg"}: ${say(2 * wide(at))} wide here, ${say(2 * wide(end))} at the other end`);
    return previewing && hole ? sliced([body], middle, pull) : [body];
}

// Cuts the preview open, because some of these are hard to see from outside.
function sliced(done, middle, z) {
    const box = list(ev.boxes(done).bboxes), size = Math.hypot(box[3] - box[0], box[4] - box[1], box[5] - box[2]) * 2;
    const front = [0.3, -1, 0.4], side = move(front, z, -dot(front, z));
    const toward = Math.hypot(...side) > 0.1 ? unit(side) : sides(z)[0];
    return cut(done, op.makeCylinders(size, size, { origins: middle, xAxes: z, zAxes: toward }).results);
}

// A disc or a ring, like the top of a rim. One edge stays and the other goes up or down.
function rim() {
    idle("turn");
    if (hinge !== undefined) idle("moves");
    const kind = shapes[0], edges = edgesOf(face).filter(edge => !isSeam(edge)), circles = edges.filter(edge => shapeOf(edge) === Circle);
    if (!edges.length) ask("This only works on flat faces and round walls, not curvy ones");
    // The axis its edges share. `z` points out of the part.
    const around = circles.length ? ev.axes(circles) : ev.axes([face]), origin = list(around.origins).slice(0, 3);
    let z = unit(list(around.axes).slice(0, 3));
    if (dot(normalOf(face), z) < 0) z = flip(z);
    const [x, y] = sides(z), axis = { origin, x, y, z };
    const reach = (thing, direction, a, b) => dot(list(ev.extremes([thing], [...direction, ...a, ...b]).extremes).map((v, i) => v - origin[i]), direction);
    // An edge can be a perfect circle without being stored as one, so go by where it is.
    const rings = edges.map(edge => {
        const outs = [x, y, flip(x), flip(y)].map(side => reach(edge, side, z, cross(z, side)));
        const top = reach(edge, z, x, y), bottom = -reach(edge, flip(z), x, y), radius = outs[0], near = Math.max(1e-6, radius * 1e-6);
        if (outs.some(out => Math.abs(out - radius) > near) || top - bottom > near) {
            ask("This only works on whole, plain rings. This one has something cut into it. To tilt it flat, pick One side.");
        }
        return { edge, radius, height: (top + bottom) / 2 };
    }).sort((a, b) => a.radius - b.radius);
    if (rings.length > 2) ask("This only works on whole, plain rings. This one has something cut into it. To tilt it flat, pick One side.");
    if (rings.length === 1) {
        // A disc or a point has no inner edge, so its middle counts as one.
        const [only] = rings, top = reach(face, z, x, y), bottom = -reach(face, flip(z), x, y);
        rings.unshift({ radius: 0, height: Math.abs(top - only.height) > Math.abs(bottom - only.height) ? top : bottom });
    }
    const [inside, outside] = rings, width = outside.radius - inside.radius;
    if (width < 1e-6) ask("That's a wall. Shift+click the edge that should stay put.");
    if (hinge !== undefined && !rings.some(ring => ring.edge === hinge)) wait("That edge isn't on this face. Shift+click one that is.");

    const other = ring => ring === inside ? outside : inside;
    const staying = hinge === undefined ? other(settings.moves === "Inner edge" ? inside : outside) : rings.find(ring => ring.edge === hinge);
    const moving = other(staying);
    const name = ring => ring === outside ? "outer edge" : ring.radius ? "inner edge" : "middle";
    const goal = staying.height + target, change = goal - moving.height;
    if (Math.abs(change) < 1e-7) ask("It's already exactly like that. Change the distance.");

    // Points along the slope this would make, from the edge that stays to the edge that moves.
    const skin = Math.min(width * 1e-3, 5e-5);
    const along_slope = (end, lift, places) => places.map(k => solidShare(axis, body,
        staying.radius + (moving.radius - staying.radius) * k, [staying.height + (end - staying.height) * k + lift]));
    const places = [0.03, 0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 0.95, 0.995, 0.9999];
    if (change < 0) {
        const holds = end => along_slope(end, -skin, places).every(share => share === 1);
        if (!holds(goal)) {
            let good = moving.height, bad = goal;
            for (let i = 0; i < 16; i++) { const half = (good + bad) / 2; if (holds(half)) good = half; else bad = half; }
            const most = Math.floor((staying.height - good) / scale * 100) / 100;
            ask(`That would cut right through the part. ${most > 0 ? `The ${name(moving)} can go about ${most}${settings.units} lower than the ${name(staying)}, and no further.` : "It's too thin to go any lower here."}`);
        }
    } else {
        const middle = [0.3, 0.6, 0.9].flatMap(up => places.slice(0, 9).map(k => solidShare(axis, body,
            staying.radius + (moving.radius - staying.radius) * k, [staying.height + (moving.height + change * up - staying.height) * k])));
        if (middle.some(share => share > 0)) ask("Another bit of the part is in the way up there");
    }

    // The difference between the old slope and the new one is a thin wedge, spun around the axis.
    const at = (radius, height) => move(move(origin, x, radius), z, height);
    const start = at(staying.radius, staying.height);
    // Spinning a corner that only touches the axis doesn't work, so there it gets a sliver of thickness, on the side that changes nothing.
    const spare = staying.radius ? 0 : (change < 0 ? 1 : -1) * width * 0.01;
    const [wire] = op.makePolylines([
        ...start, ...(spare ? at(0, staying.height + spare) : []), ...at(moving.radius, moving.height + spare), ...at(moving.radius, goal), ...start,
    ]).results;
    const profile = sketch({ origins: origin, xAxes: x, zAxes: flip(y) }, wire).results;
    const wedge = op.revolve(profile, origin, z, 2 * Math.PI, 0).results;
    const beside = moving.edge === undefined ? [] : facesOn(moving.edge).filter(one => one !== face);
    const straight = beside.every(one => shapeOf(one) === Cylinder);
    const done = change < 0 ? cut([body], wedge) : join([body], wedge);
    op.delete([wire, ...profile]);
    if (done.length !== 1) ask("That would cut the part in two");
    if (!straight) warn(`The wall next to the ${name(moving)} isn't straight up and down, so check how they meet`);

    const slope = Math.atan(Math.abs(goal - staying.height) / width) * 180 / Math.PI;
    const title = name(moving)[0].toUpperCase() + name(moving).slice(1);
    tell(settings.distance ? `${title}: ${say(target)} ${lower ? "lower" : "higher"}, ${Math.round(slope * 100) / 100}\u00b0 slope` : `${title}: Level, flat all the way across`);

    // How to get the same thing without Knurlr.
    if (kind === Plane && change < 0 && moving.radius) {
        teach(`It's a chamfer. Pick the ${name(moving)}, press B, then A. Go ${say(change)} down and ${say(width)} across.`);
    } else if (kind === Cone && settings.distance) {
        // Draft Face counts from standing straight up. Under 90 keeps the way it leans now, over 90 leans it the other way.
        const leans = outside.height > inside.height, will = (goal > staying.height) === (moving === outside);
        const angle = Math.round((leans === will ? 90 - slope : 90 + slope) * 100) / 100;
        const up = z[2] > 0.99999, height = at(0, staying.height)[2];
        teach(`Use Draft Face. The neutral face is any flat face level with the ${name(staying)}${up && height > 0 ? `, so ${say(height)} off the ground` : ""}. No flat face there? Make a pillar. Then type ${angle}\u00b0.`);
    }
    return previewing ? sliced(done, origin, z) : done;
}
