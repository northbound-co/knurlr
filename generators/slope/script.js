// Slopes a round face, like the top of a rim. One edge stays put and the other goes where you say.
const picked = list(selection.faces);
if (!picked.length) {
    wait(selection.solids.length ? "You've got the whole part selected. Click it again to pick just the round face."
        : "Click a round flat or sloped face in Plasticity");
}
if (picked.length > 1) wait("Pick just one face at a time");
const [face] = picked, [body] = find.bodies([face]).bodies;
const scale = { mm: 0.001, cm: 0.01, in: 0.0254 }[settings.units];
const say = length => `${Math.round(Math.abs(length) / scale * 100) / 100} ${settings.units}`;

const kind = ev.geometryClasses([face]).classes[0];
const { Plane, Cone, Circle, Line, Cylinder } = enums.Class;
if (kind !== Plane && kind !== Cone) ask("This only works on flat faces and straight slopes, not curved ones");

// The circles around the face, and the axis they share. `z` points out of the part.
const edges = list(find.edges([face]).edges), shapes = list(ev.geometryClasses(edges).classes);
const circles = edges.filter((_, i) => shapes[i] === Circle);
if (!circles.length || shapes.some(shape => shape !== Circle && !(kind === Cone && shape === Line))) {
    ask("This only works on round faces, like a disc or a ring");
}
const around = ev.axes(circles), centers = list(around.origins), radii = list(ev.radii(circles).radii);
const inner_spot = ev.facesNormals([face], list(ev.facesInteriorPoints([face]).uvs), [0]);
let z = unit(list(around.axes).slice(0, 3));
const facing = dot(list(inner_spot.normals), z);
if (facing < 0) z = z.map(v => -v);
const origin = centers.slice(0, 3), x = unit(cross(Math.abs(z[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0], z)), y = cross(z, x);
const axis = { origin, x, y, z };
const reach = (thing, direction, a, b) => dot(list(ev.extremes([thing], [...direction, ...a, ...b]).extremes).map((v, i) => v - origin[i]), direction);
const rings = circles.map((edge, i) => {
    const away = centers.slice(i * 3, i * 3 + 3).map((v, k) => v - origin[k]), height = dot(away, z), radius = radii[i];
    const centered = Math.hypot(...move(away, z, -height)) < 1e-6;
    const closed = [x, y, x.map(v => -v), y.map(v => -v)].every(side => Math.abs(reach(edge, side, z, cross(z, side)) - radius) < 1e-6);
    if (!centered || !closed) ask("This only works on whole, plain rings. This one has something cut into it.");
    return { edge, radius, height };
}).sort((a, b) => a.radius - b.radius);
if (rings.length > 2) ask("This only works on whole, plain rings. This one has something cut into it.");
if (rings.length === 1) {
    // A disc or a point has no inner edge, so its middle counts as one.
    const [only] = rings, down = z.map(v => -v);
    const top = reach(face, z, x, y), bottom = -reach(face, down, x, y);
    rings.unshift({ radius: 0, height: Math.abs(top - only.height) > Math.abs(bottom - only.height) ? top : bottom });
}
const [inside, outside] = rings, width = outside.radius - inside.radius;
if (width < 1e-6) ask("That's a wall, not a slope");

const moving = settings.moves === "Inner" ? inside : outside, staying = moving === inside ? outside : inside;
const name = ring => ring === outside ? "outer edge" : ring.radius ? "inner edge" : "middle";
const way = settings.way === "Lower" ? -1 : 1, goal = staying.height + way * settings.distance * scale;
const change = goal - moving.height;
if (Math.abs(change) < 1e-7) ask("It's already exactly like that. Change the distance.");

// Points along the slope this would make, from the edge that stays to the edge that moves.
const skin = Math.min(width * 1e-3, 5e-5);
const along_slope = (end, lift, places) => places.map(k => solidShare(axis, body,
    staying.radius + (moving.radius - staying.radius) * k, [staying.height + (end - staying.height) * k + lift]));
const places = [0.03, 0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 0.95, 0.995];
if (change < 0) {
    const holds = end => along_slope(end, -skin, places).every(share => share === 1);
    if (!holds(goal)) {
        let good = moving.height, bad = goal;
        for (let i = 0; i < 14; i++) { const half = (good + bad) / 2; if (holds(half)) good = half; else bad = half; }
        const most = Math.floor((staying.height - good) / scale * 100) / 100;
        ask(`That would cut right through the part. ${most > 0 ? `The ${name(moving)} can go about ${most} ${settings.units} lower than the ${name(staying)}, and no further.` : "It's too thin to go any lower here."}`);
    }
} else {
    const middle = [0.3, 0.6, 0.9].flatMap(up => places.map(k => solidShare(axis, body,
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
const profile = sketch({ origins: origin, xAxes: x, zAxes: y.map(v => -v) }, wire).results;
const wedge = op.revolve(profile, origin, z, 2 * Math.PI, 0).results;
const beside = moving.edge === undefined ? [] : list(find.faces([moving.edge]).faces).filter(other => other !== face);
const straight = list(beside.length ? ev.geometryClasses(beside).classes : []).every(shape => shape === Cylinder);
const done = change < 0 ? cut([body], wedge) : join([body], wedge);
op.delete([wire, ...profile]);
if (done.length !== 1) ask("That would cut the part in two");
if (!straight) warn(`The wall next to the ${name(moving)} isn't straight up and down, so check how they meet`);

const slope = Math.atan(Math.abs(goal - staying.height) / width) * 180 / Math.PI;
const degrees = Math.round(slope * 100) / 100;
const title = name(moving)[0].toUpperCase() + name(moving).slice(1);
tell(settings.distance ? `${title}: ${say(goal - staying.height)} ${settings.way.toLowerCase()}, ${degrees}\u00b0 slope` : `${title}: Level, flat all the way across`);

// How to get the same thing without Knurlr.
if (kind === Plane && change < 0 && moving.radius) {
    tell(`By hand, that's a chamfer. Pick the ${name(moving)}, press B, then A. Go ${say(change)} down and ${say(width)} across.`);
} else if (kind === Cone && settings.distance) {
    // Draft Face counts from standing straight up. Under 90 keeps the way it leans now, over 90 leans it the other way.
    const leans = outside.height > inside.height, will = (goal > staying.height) === (moving === outside);
    const angle = Math.round((leans === will ? 90 - slope : 90 + slope) * 100) / 100;
    const up = z[2] > 0.99999, height = at(0, staying.height)[2];
    tell(`By hand, use Draft Face. The neutral face is any flat face level with the ${name(staying)}${up && height > 0 ? `, so ${say(height)} off the ground` : ""}. No flat face there? Make a pillar. Then type ${angle}\u00b0.`);
}

// Slice the preview open, because a slope is hard to see from outside.
if (previewing) {
    const box = list(ev.boxes(done).bboxes), size = Math.hypot(box[3] - box[0], box[4] - box[1], box[5] - box[2]) * 2;
    const front = [0.3, -1, 0.4], side = move(front, z, -dot(front, z));
    const toward = Math.hypot(...side) > 0.1 ? unit(side) : x;
    return cut(done, op.makeCylinders(size, size, { origins: origin, xAxes: z, zAxes: toward }).results);
}
return done;
