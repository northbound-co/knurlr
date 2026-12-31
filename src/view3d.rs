//! A small 3D view, drawn on the processor. Parts are tiny, so it's plenty fast, and it spares us a trip through
//! the graphics card's paperwork.

use rayon::prelude::*;

type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalize(a: V3) -> V3 {
    let length = dot(a, a).sqrt().max(1e-12);
    [a[0] / length, a[1] / length, a[2] / length]
}
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Default)]
pub struct Model {
    positions: Vec<V3>,
    normals: Vec<V3>,
    triangles: Vec<[u32; 3]>,
    edges: Vec<Vec<V3>>,
    center: V3,
    radius: f32,
    /// Width, depth and height in meters.
    pub size: V3,
    pub faults: u64,
    /// What the generator had to say about it, like "8 mm wall, threaded for M8".
    pub told: Vec<String>,
    /// What you should know before you make it, like "An M8 bolt just slides through this hole".
    pub warned: Vec<String>,
    /// How to do the same thing in Plasticity, for anyone who'd rather.
    pub taught: Vec<String>,
    /// Settings that do nothing for what you clicked, so there's no point showing them.
    pub idle: Vec<String>,
}

impl Model {
    pub fn add(
        &mut self,
        positions: &[f32],
        normals: &[f32],
        indices: &[u32],
        edges: &[f32],
        groups: &[u32],
    ) {
        let first = self.positions.len() as u32;
        let points = |flat: &[f32]| -> Vec<V3> {
            flat.as_chunks::<3>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2]])
                .collect()
        };
        self.positions.extend(points(positions));
        self.normals.extend(points(normals));
        self.normals.resize(self.positions.len(), [0.0, 0.0, 1.0]);
        let count = self.positions.len() as u32;
        self.triangles.extend(
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| [t[0] + first, t[1] + first, t[2] + first])
                .filter(|t| t.iter().all(|i| *i < count)),
        );
        for group in groups.as_chunks::<2>().0 {
            let (start, length) = (group[0] as usize, group[1] as usize);
            if let Some(line) = edges.get(start..start + length) {
                self.edges.push(points(line));
            }
        }
    }

    pub fn finish(&mut self) {
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        for point in &self.positions {
            for axis in 0..3 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        if self.positions.is_empty() {
            return;
        }
        for axis in 0..3 {
            self.center[axis] = (low[axis] + high[axis]) / 2.0;
            self.size[axis] = high[axis] - low[axis];
        }
        self.radius = self
            .positions
            .iter()
            .map(|p| (0..3).map(|i| (p[i] - self.center[i]).powi(2)).sum::<f32>())
            .fold(0.0, f32::max)
            .sqrt();
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Camera {
    pub turn: f32,
    pub tilt: f32,
    pub zoom: f32,
    /// How far the part is moved right and up, where 1 is the part's own radius.
    pub pan: [f32; 2],
}

/// At normal zoom, the part's radius takes up this much of the picture's short side.
pub const FILL: f32 = 0.45;

impl Default for Camera {
    fn default() -> Self {
        Self {
            turn: -0.95,
            tilt: 0.5,
            zoom: 1.0,
            pan: [0.0; 2],
        }
    }
}

/// What a polished steel part would reflect: a dim room, one big soft light, and a strip light behind.
fn steel(normal: V3) -> [f32; 3] {
    let bounce = [
        2.0 * normal[2] * normal[0],
        2.0 * normal[2] * normal[1],
        2.0 * normal[2] * normal[2] - 1.0,
    ];
    let room = 0.05 + 0.24 * smooth(-0.7, 1.0, bounce[1]);
    let key = smooth(0.45, 0.97, dot(bounce, normalize([-0.55, 0.62, 0.56]))) * 0.75;
    let strip = smooth(0.80, 0.97, dot(bounce, normalize([0.93, 0.18, 0.05]))) * 0.55;
    let soft = 0.17 * dot(normal, normalize([-0.35, 0.65, 0.68])).max(0.0);
    // The strip light is a sunset: orange from the right, a little pink from the left.
    let blush = smooth(0.6, 1.0, dot(bounce, normalize([-0.97, -0.25, -0.1]))) * 0.09;
    let light = room + key + soft;
    let shade = |tint: f32, warm: f32, pink: f32| {
        let x = (light * tint + strip * warm + blush * pink) * 1.15;
        (x * (1.0 + x * 0.25) / (1.0 + x)).powf(1.0 / 2.2) * 255.0
    };
    [
        shade(0.95, 1.5, 1.4),
        shade(0.98, 0.62, 0.35),
        shade(1.05, 0.3, 0.95),
    ]
}

struct Corner {
    x: f32,
    y: f32,
    z: f32,
    normal: V3,
}

/// Draws the model with a see-through background. The bytes are blue, green, red, alpha.
pub fn draw(model: &Model, camera: Camera, width: usize, height: usize) -> Vec<u8> {
    const FINE: usize = 2; // draw it bigger and shrink it, so edges are smooth
    let (wide, tall) = (width * FINE, height * FINE);
    let (turn_sin, turn_cos) = camera.turn.sin_cos();
    let (tilt_sin, tilt_cos) = camera.tilt.sin_cos();
    let right = [-turn_sin, turn_cos, 0.0];
    let eye = [tilt_cos * turn_cos, tilt_cos * turn_sin, tilt_sin];
    let up = [-tilt_sin * turn_cos, -tilt_sin * turn_sin, tilt_cos];
    let scale = FILL * wide.min(tall) as f32 / model.radius.max(1e-9) * camera.zoom;
    let [pan_right, pan_up] = camera.pan.map(|far| far * model.radius);
    let place = |p: V3| {
        let p = [
            p[0] - model.center[0],
            p[1] - model.center[1],
            p[2] - model.center[2],
        ];
        [
            wide as f32 / 2.0 + (dot(p, right) + pan_right) * scale,
            tall as f32 / 2.0 - (dot(p, up) + pan_up) * scale,
            dot(p, eye) * scale,
        ]
    };
    let corners: Vec<Corner> = model
        .positions
        .par_iter()
        .zip(&model.normals)
        .map(|(p, n)| {
            let [x, y, z] = place(*p);
            Corner {
                x,
                y,
                z,
                normal: [dot(*n, right), dot(*n, up), dot(*n, eye)],
            }
        })
        .collect();
    let lines: Vec<Vec<V3>> = model
        .edges
        .par_iter()
        .map(|line| line.iter().map(|p| place(*p)).collect())
        .collect();

    let mut color = vec![[0u8; 4]; wide * tall];
    const BAND: usize = 64;
    color
        .par_chunks_mut(wide * BAND)
        .enumerate()
        .for_each(|(band, pixels)| {
            let top = band * BAND;
            let rows = pixels.len() / wide;
            let mut depth = vec![f32::MIN; pixels.len()];
            for triangle in &model.triangles {
                let [a, b, c] = triangle.map(|i| &corners[i as usize]);
                let (low, high) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
                if high < top as f32 || low > (top + rows) as f32 {
                    continue;
                }
                let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
                if area >= -1e-6 {
                    continue; // facing away, or edge on
                }
                let y0 = (low - 0.5).ceil().max(top as f32) as usize;
                let y1 = ((high - 0.5).floor()).min((top + rows) as f32 - 1.0);
                let x0 = (a.x.min(b.x).min(c.x) - 0.5).ceil().max(0.0) as usize;
                let x1 = (a.x.max(b.x).max(c.x) - 0.5).floor().min(wide as f32 - 1.0);
                if y1 < 0.0 || x1 < 0.0 {
                    continue;
                }
                for y in y0..=y1 as usize {
                    let py = y as f32 + 0.5;
                    for x in x0..=x1 as usize {
                        let px = x as f32 + 0.5;
                        let u = ((b.x - px) * (c.y - py) - (c.x - px) * (b.y - py)) / area;
                        let v = ((c.x - px) * (a.y - py) - (a.x - px) * (c.y - py)) / area;
                        let w = 1.0 - u - v;
                        if u < 0.0 || v < 0.0 || w < 0.0 {
                            continue;
                        }
                        let z = a.z * u + b.z * v + c.z * w;
                        let spot = (y - top) * wide + x;
                        if z <= depth[spot] {
                            continue;
                        }
                        depth[spot] = z;
                        let mix = |i: usize| a.normal[i] * u + b.normal[i] * v + c.normal[i] * w;
                        let [red, green, blue] = steel(normalize([mix(0), mix(1), mix(2)]));
                        pixels[spot] = [blue as u8, green as u8, red as u8, 255];
                    }
                }
            }
            // The part's real edges, as thin dark lines.
            for line in &lines {
                for pair in line.windows(2) {
                    let (a, b) = (pair[0], pair[1]);
                    if a[1].max(b[1]) < top as f32 - 2.0
                        || a[1].min(b[1]) > (top + rows) as f32 + 2.0
                    {
                        continue;
                    }
                    let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0);
                    for step in 0..=steps as usize {
                        let t = step as f32 / steps;
                        let [x, y, z] = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
                        if x < 0.0 || y < top as f32 || x >= wide as f32 || y >= (top + rows) as f32
                        {
                            continue;
                        }
                        let spot = (y as usize - top) * wide + x as usize;
                        if z + 2.5 < depth[spot] {
                            continue;
                        }
                        let pixel = &mut pixels[spot];
                        if pixel[3] == 255 {
                            for channel in &mut pixel[..3] {
                                *channel = (*channel as f32 * 0.42) as u8;
                            }
                            pixel[3] = 254; // so crossing lines don't pile up
                        }
                    }
                }
            }
        });

    let mut out = vec![0u8; width * height * 4];
    out.par_chunks_mut(width * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut sum = [0u32; 3];
                let mut covered = 0u32;
                for dy in 0..FINE {
                    for dx in 0..FINE {
                        let sample = color[(y * FINE + dy) * wide + x * FINE + dx];
                        if sample[3] > 0 {
                            covered += 1;
                            for i in 0..3 {
                                sum[i] += sample[i] as u32;
                            }
                        }
                    }
                }
                if covered > 0 {
                    for i in 0..3 {
                        pixel[i] = (sum[i] / covered) as u8;
                    }
                    pixel[3] = (covered * 255 / (FINE * FINE) as u32) as u8;
                }
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triangle_shows_up_from_its_front_and_not_its_back() {
        let mut model = Model::default();
        model.add(
            &[0., -1., -1., 0., 1., -1., 0., 0., 1.],
            &[1., 0., 0., 1., 0., 0., 1., 0., 0.],
            &[0, 1, 2],
            &[],
            &[],
        );
        model.finish();
        let seen = |turn: f32| {
            draw(
                &model,
                Camera {
                    turn,
                    tilt: 0.0,
                    ..Camera::default()
                },
                40,
                40,
            )
            .chunks(4)
            .filter(|p| p[3] > 0)
            .count()
        };
        assert!(seen(0.0) > 200);
        assert_eq!(seen(std::f32::consts::PI), 0);
    }
}
