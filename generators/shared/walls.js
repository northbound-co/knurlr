// Helpers for working on round walls you've selected in Plasticity.
const list = value => Array.from(value);
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = a => { const size = Math.hypot(...a); return a.map(v => v / size); };
const move = (point, direction, distance) => point.map((v, i) => v + direction[i] * distance);

// Every selected cylinder wall: where its axis runs, how big it is, and whether it's the inside of a hole.
// `from` and `to` are distances along the axis.
function pickedWalls() {
    const walls = [];
    for (const face of list(selection.faces)) {
        if (ev.geometryClasses([face]).classes[0] !== enums.Class.Cylinder) continue;
        const axis = ev.axes([face]);
        const origin = list(axis.origins).slice(0, 3), z = unit(list(axis.axes).slice(0, 3));
        const x = unit(cross(Math.abs(z[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0], z)), y = cross(z, x);
        const radius = ev.radii([face]).radii[0];

        const farthest = direction => dot(list(ev.extremes([face], [...direction, ...x, ...y]).extremes).map((v, i) => v - origin[i]), z);
        const from = farthest(z.map(v => -v)), to = farthest(z);

        const inner = ev.facesNormals([face], list(ev.facesInteriorPoints([face]).uvs), [0]);
        const spot = list(inner.positions), normal = list(inner.normals);
        const away = spot.map((v, i) => v - origin[i]);
        const hole = dot(normal, move(away, z, -dot(away, z))) < 0;
        walls.push({ face, body: find.bodies([face]).bodies[0], origin, x, y, z, radius, from, to, hole });
    }
    return walls;
}

// Is the body solid anywhere on these circles around the wall's axis?
function solidAt(wall, body, radius, heights, every = false) {
    const points = [];
    for (const height of heights) for (let i = 0; i < 12; i++) {
        const angle = i * Math.PI / 6 + 0.1;
        const side = wall.x.map((v, k) => v * Math.cos(angle) + wall.y[k] * Math.sin(angle));
        points.push(...move(move(wall.origin, wall.z, height), side, radius));
    }
    const found = list(ev.containsPoints([body], points, [0]).enclosures).map(where => where === enums.Enclosure.Inside);
    return every ? found.every(Boolean) : found.some(Boolean);
}

const along = (wall, height) => ({ origins: move(wall.origin, wall.z, height), xAxes: wall.x, zAxes: wall.z });
