// Metric screws. The origin is where the screw sits: under the head, or flush with the top of a flat head.
const [size, pitch] = METRIC[settings.size];
const radius = (size - settings.clearance) / 2 * mm;
const length = settings.length * mm;
if (settings.threads) {
    tell(`${settings.size} coarse, ${pitch} mm pitch`);
    if (!settings.clearance) tell("No print clearance, so it'll be tight if you print it");
}

// Head sizes in millimeters.
const HEADS = {
    // width, height, hex key, socket depth (ISO 4762)
    "Socket Head": {
        "M2": [3.8, 2, 1.5, 1], "M2.5": [4.5, 2.5, 2, 1.1], "M3": [5.5, 3, 2.5, 1.3], "M4": [7, 4, 3, 2],
        "M5": [8.5, 5, 4, 2.5], "M6": [10, 6, 5, 3], "M8": [13, 8, 6, 4], "M10": [16, 10, 8, 5], "M12": [18, 12, 10, 6],
    },
    // width, height, hex key, socket depth (ISO 7380)
    "Button Head": {
        "M3": [5.7, 1.65, 2, 1.04], "M4": [7.6, 2.2, 2.5, 1.3], "M5": [9.5, 2.75, 3, 1.56], "M6": [10.5, 3.3, 4, 2.08],
        "M8": [14, 4.4, 5, 2.6], "M10": [17.5, 5.5, 6, 3.12], "M12": [21, 6.6, 8, 4.16],
    },
    // width, height, hex key, socket depth (ISO 10642). The width is the biggest a real head may be. The cone is 90
    // degrees and would come to a sharp edge a bit wider than that, so cut the countersink to the sharp width.
    "Flat Head": {
        "M2": [4.09, 1.35, 1.3, 0.75], "M2.5": [5.08, 1.69, 1.5, 1], "M3": [5.81, 1.86, 2, 1.1], "M4": [7.96, 2.48, 2.5, 1.5],
        "M5": [10.07, 3.1, 3, 1.9], "M6": [12.16, 3.72, 4, 2.2], "M8": [16.43, 4.96, 5, 3], "M10": [20.69, 6.2, 6, 3.6],
        "M12": [24.81, 7.44, 8, 4.3],
    },
    // wrench size, height (ISO 4017)
    "Hex Head": {
        "M2": [4, 1.4], "M2.5": [5, 1.7], "M3": [5.5, 2], "M4": [7, 2.8], "M5": [8, 3.5], "M6": [10, 4],
        "M8": [13, 5.3], "M10": [16, 6.4], "M12": [18, 7.5],
    },
};
const found = HEADS[settings.head][settings.size];
if (!found) ask(`${settings.head} screws start at M3`);
const [width, height, key, depth] = found.map(value => value * mm);

const flat = settings.head === "Flat Head";
const seat = flat ? -height : 0; // where the head stops and the threads start
if (length < (flat ? height : 0) + pitch * 2 * mm) ask(`That's too short for ${settings.size}`);
const rod = threadedRod({
    radius, pitch: pitch * mm, bottom: -length, top: seat + height * 0.08, threads: settings.threads,
});

let head;
if (settings.head === "Socket Head") {
    const blank = op.makeCylinders(width / 2, height, level(0));
    head = op.fillet(rim(blank, EndCap), height * 0.1).results;
    if (settings.knurl) {
        head = straightKnurl(head, { radius: width / 2, from: height * 0.1, to: height * 0.85, spacing: Math.max(width / 15.5, 0.3 * mm) });
    }
} else if (settings.head === "Button Head") {
    // The dome runs from the top of the rim to the edge of the socket, so the socket can't shorten the head.
    const edge = height * 0.12, mouth = key * 0.61;
    const middle = (width * width / 4 + edge * edge - mouth * mouth - height * height) / (2 * (edge - height));
    const ball = Math.hypot(width / 2, edge - middle);
    head = overlap(op.makeCylinders(width / 2, height, level(0)).results, op.makeSpheres(ball, level(middle)).results);
} else if (flat) {
    const blank = op.makeCylinders(width / 2, height, level(-height));
    head = op.chamfer(rim(blank, StartCap), width / 2 - size / 2 * mm).results;
} else {
    const corner = width / Math.sqrt(3);
    const sheet = op.makeSheetPolygons(corner, 6, level(0)).results;
    const hex = op.extrude(sheet, axes.Z, { distances: height }).results;
    op.delete(sheet);
    const round = op.makeCylinders(corner, height, level(0));
    head = overlap(hex, op.chamfer(rim(round, EndCap), corner - width * 0.48).results);
}
if (key) head = hexSocket(head, { key, depth, top: flat ? 0 : height });
return join(rod, head);
