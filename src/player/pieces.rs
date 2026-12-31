//! A photo of more texels than the window has, joined of narrower views of the same scene ([`super::photo_4k`] takes them): where each piece looks, and
//! how they become one picture. Nothing here knows of the game.
//!
//! The whole picture, drawn as the pieces are, has the say about everything but detail: each piece gets its light from it (the engine's exposure follows what is
//! seen), is laid where it fits it, and where the two show different things the whole one stays, enlarged.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use crate::engine::photo_view::View;

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sum(parts: [(f64, V); 3]) -> V {
    std::array::from_fn(|i| parts.iter().map(|(by, v)| by * v[i]).sum())
}

fn unit(v: V) -> V {
    let long = dot(v, v).sqrt();
    v.map(|x| x / long)
}

/// A picture: red, green and blue, eight bits each.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Picture {
    pub(crate) size: [usize; 2],
    pub(crate) texels: Vec<u8>,
}

/// What sees: three directions, and how far it sees to the side and up at one ahead.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    right: V,
    ahead: V,
    above: V,
    wide: [f64; 2],
}

impl Eye {
    pub(crate) fn of(view: &View, shape: f64) -> Eye {
        let v = |v: [f32; 3]| v.map(f64::from);
        let high = (f64::from(view.angle).to_radians() / 2.0).tan();
        Eye { right: v(view.right), ahead: v(view.ahead), above: v(view.above), wide: [high * shape, high] }
    }

    /// Through a place of its picture: -1 to 1 from left to right, and from bottom to top.
    pub(crate) fn ray(&self, [x, y]: [f64; 2]) -> V {
        sum([(1.0, self.ahead), (x * self.wide[0], self.right), (y * self.wide[1], self.above)])
    }

    /// The place of its picture where that is seen. None: not ahead of it.
    pub(crate) fn sees(&self, ray: V) -> Option<[f64; 2]> {
        let deep = dot(ray, self.ahead);
        (deep > 1e-6).then(|| [dot(ray, self.right) / deep / self.wide[0], dot(ray, self.above) / deep / self.wide[1]])
    }
}

/// So much more than its part each piece shows on every side, of the part's own size: there they go over into each other.
const MORE: f64 = 0.06;
/// Of that so much is used: a picture is the least sure at its rim.
const USED: f64 = 0.6;
/// The narrowest view the engine takes, in degrees.
const NARROWEST: f64 = 1.0;

/// Whether the directions are a camera's: each of length one, at right angles, not mirrored.
fn is_a_view(view: &View) -> bool {
    let [r, a, u] = [view.right, view.ahead, view.above].map(|v| v.map(f64::from));
    let near = |x: f64, y: f64| (x - y).abs() < 2e-3;
    near(dot(r, r), 1.0) && near(dot(a, a), 1.0) && near(dot(u, u), 1.0) && near(dot(cross(r, a), u), 1.0) && (1.0..=130.0).contains(&view.angle)
}

/// The part of the picture (from the left, from the top) of `parts` by `parts`, from edge to edge as -1 to 1, with `more` on each side.
fn part([i, j]: [usize; 2], parts: usize, more: f64) -> [[f64; 2]; 2] {
    let edge = |n: f64| 2.0 * n / parts as f64 - 1.0;
    let from = |n: usize| [edge(n as f64 - more), edge(n as f64 + 1.0 + more)];
    let ([left, right], [top, bottom]) = (from(i), from(j));
    [[left, right], [-bottom, -top]]
}

/// The view for a part of the picture that `whole` is of.
pub(crate) fn view_of(whole: &View, shape: f64, at: [usize; 2], parts: usize) -> Result<View, String> {
    if !is_a_view(whole) {
        return Err(format!("the camera's view is none: {whole:?}"));
    }
    let eye = Eye::of(whole, shape);
    let [x, y] = part(at, parts, MORE);
    let corners = [[x[0], y[0]], [x[0], y[1]], [x[1], y[0]], [x[1], y[1]]].map(|c| eye.ray(c));
    let turned = |ahead: V| {
        let right = unit(cross(ahead, eye.above));
        Eye { right, ahead, above: cross(right, ahead), wide: [1.0; 2] }
    };
    // It looks where the corners are as far to the left as to the right, and as far up as down.
    let mut ahead = unit(eye.ray([(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0]));
    let mut reach = [0.0; 2];
    for _ in 0..24 {
        let now = turned(ahead);
        let seen = corners.map(|c| now.sees(c).unwrap_or([f64::INFINITY; 2]));
        let ends = |axis: usize| seen.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], s| [low.min(s[axis]), high.max(s[axis])]);
        let ends = [ends(0), ends(1)];
        reach = ends.map(|[low, high]| (high - low) / 2.0);
        let off = ends.map(|[low, high]| (high + low) / 2.0);
        ahead = unit(sum([(1.0, now.ahead), (off[0], now.right), (off[1], now.above)]));
    }
    let angle = 2.0 * reach[1].max(reach[0] / shape).atan().to_degrees();
    if !(NARROWEST..=130.0).contains(&angle) {
        return Err(format!("the view is too narrow for pieces ({angle:.2} degrees each)"));
    }
    let eye = turned(ahead);
    let v = |v: V| v.map(|x| x as f32);
    Ok(View { right: v(eye.right), ahead: v(eye.ahead), above: v(eye.above), angle: angle as f32 })
}

/// All parts in the order they are taken: each beside the one before.
pub(crate) fn order(parts: usize) -> Vec<[usize; 2]> {
    let row = |j: usize| (0..parts).map(move |i| [if j.is_multiple_of(2) { i } else { parts - 1 - i }, j]);
    (0..parts).flat_map(row).collect()
}

pub(crate) struct Piece {
    pub(crate) at: [usize; 2],
    /// What it was drawn from.
    pub(crate) view: View,
    pub(crate) picture: Picture,
}

/// All that a photo is made of.
pub(crate) struct Taken {
    pub(crate) view: View,
    pub(crate) shape: f64,
    pub(crate) parts: usize,
    /// The whole picture as the window showed it, and without what the engine lays over it (if it does).
    pub(crate) whole: Picture,
    pub(crate) bare: Option<Picture>,
    /// The whole picture drawn the way the pieces are, if that is another one, and without what the engine lays over it: the pieces go by this one, and
    /// of the others there is only that in the photo.
    pub(crate) drawn: Option<Picture>,
    pub(crate) pieces: Vec<Piece>,
}

/// The photo has so many times the texels of the window on each side.
pub(crate) const LARGER: usize = 2;

/// So many pieces each way at the most, where the player does not say how many.
const MOST: usize = 5;

/// The fewest texels a piece has for one of the photo, where that is least.
pub(crate) fn density(whole: &View, shape: f64, parts: usize, window: [usize; 2]) -> Result<f64, String> {
    let mut fewest = f64::INFINITY;
    for at in order(parts) {
        let eye = Eye::of(&view_of(whole, shape, at, parts)?, shape);
        let lies = Lies { whole: Eye::of(whole, shape), eye, window: window.map(|n| n as f64), size: window.map(|n| n as f64), off: [0.0; 2] };
        fewest = lies.in_corners(area(at, parts, window)).into_iter().fold(fewest, f64::min);
    }
    Ok(fewest)
}

/// How many pieces each way it takes until every texel of the photo has one that was drawn (or more).
pub(crate) fn enough(whole: &View, shape: f64, window: [usize; 2]) -> Result<usize, String> {
    for parts in 3..MOST {
        if density(whole, shape, parts, window)? >= 1.0 {
            return Ok(parts);
        }
    }
    Ok(MOST)
}

/// How well a piece fitted.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fit {
    pub(crate) at: [usize; 2],
    /// How alike it and the whole picture are where it lies best (1: the same but for the light); none: there is nothing in it to tell.
    pub(crate) alike: Option<f32>,
    /// Where that is too little: how alike they are for all that is not small, and `off` goes by that. Leaves that moved are the same tree.
    pub(crate) roughly: Option<f32>,
    /// How far from its place it lay, in texels of the window; and so for its quarters (left top, right top, left bottom, right bottom).
    pub(crate) off: [f32; 2],
    pub(crate) quarters: [[f32; 2]; 4],
    /// What its light was multiplied with on the average.
    pub(crate) light: f32,
    /// How much of it shows something else than the whole picture.
    pub(crate) other: f32,
    /// What is left between the two, of 255.
    pub(crate) left: f32,
}

pub(crate) struct Joined {
    pub(crate) picture: Picture,
    /// The fewest texels of a piece for one of the photo.
    pub(crate) dense: f64,
    /// How much of the photo is the whole picture enlarged, and of that what the engine laid over it.
    pub(crate) enlarged: f32,
    pub(crate) laid_over: f32,
}

// ---- Texels ------------------------------------------------------------------------------------------------------------------------------

/// A plane of numbers, one for each texel of a part of the window.
#[derive(Clone)]
struct Plane {
    size: [usize; 2],
    of: Vec<f32>,
}

impl Plane {
    fn new(size: [usize; 2]) -> Plane {
        Plane { size, of: vec![0.0; size[0] * size[1]] }
    }

    fn from(size: [usize; 2], f: impl Fn(usize) -> f32) -> Plane {
        Plane { size, of: (0..size[0] * size[1]).map(f).collect() }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        self.of[y * self.size[0] + x]
    }

    /// Between the texels (whose middles are at whole numbers); past the edge it goes on as at the edge.
    fn between(&self, x: f64, y: f64) -> f32 {
        let [w, h] = self.size;
        let (x, y) = (x.clamp(0.0, (w - 1) as f64), y.clamp(0.0, (h - 1) as f64));
        let (i, j) = (x as usize, y as usize);
        let (a, b) = ((x - i as f64) as f32, (y - j as f64) as f32);
        let (k, l) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
        let row = |j: usize| self.at(i, j) * (1.0 - a) + self.at(k, j) * a;
        row(j) * (1.0 - b) + row(l) * b
    }

    /// Smoothed, nearly as with a bell curve of that width. At the edge it is the average of what is there.
    fn soft(&self, width: f64) -> Plane {
        let reach = (((width * width * 4.0 + 1.0).sqrt() - 1.0) / 2.0).round().max(1.0) as usize;
        let mut now = self.clone();
        for _ in 0..3 {
            now = now.average(reach);
        }
        now
    }

    /// Each the average of those `reach` around it in its row, then in its column.
    fn average(&self, reach: usize) -> Plane {
        let [w, h] = self.size;
        let mut rows = Plane::new(self.size);
        for (from, to) in self.of.chunks_exact(w).zip(rows.of.chunks_exact_mut(w)) {
            let mut sum: f64 = from[..reach.min(w)].iter().map(|&x| f64::from(x)).sum();
            for (x, to) in to.iter_mut().enumerate() {
                if x + reach < w {
                    sum += f64::from(from[x + reach]);
                }
                if x > reach {
                    sum -= f64::from(from[x - reach - 1]);
                }
                let n = (x + reach).min(w - 1) + 1 - x.saturating_sub(reach);
                *to = (sum / n as f64) as f32;
            }
        }
        let mut out = Plane::new(self.size);
        let mut sums: Vec<f64> = vec![0.0; w];
        let add = |sums: &mut [f64], y: usize, by: f64| sums.iter_mut().zip(&rows.of[y * w..][..w]).for_each(|(s, &x)| *s += by * f64::from(x));
        (0..reach.min(h)).for_each(|y| add(&mut sums, y, 1.0));
        for y in 0..h {
            if y + reach < h {
                add(&mut sums, y + reach, 1.0);
            }
            if y > reach {
                add(&mut sums, y - reach - 1, -1.0);
            }
            let n = ((y + reach).min(h - 1) + 1 - y.saturating_sub(reach)) as f64;
            out.of[y * w..][..w].iter_mut().zip(&sums).for_each(|(to, s)| *to = (s / n) as f32);
        }
        out
    }
}

type Colours = [Plane; 3];

fn soft(of: &Colours, width: f64) -> Colours {
    std::array::from_fn(|c| of[c].soft(width))
}

fn light_of(of: &Colours) -> Plane {
    Plane::from(of[0].size, |i| 0.3 * of[0].of[i] + 0.6 * of[1].of[i] + 0.1 * of[2].of[i])
}

/// How much each texel around a place counts, for so many places between two texels.
struct Kernel {
    taps: usize,
    weights: Vec<f32>,
}
const PLACES: usize = 256;

impl Kernel {
    /// `scale` texels go into one. Sharp (Lanczos, three lobes: two lose a tenth of the finest there is), or the plain average with less weight outwards.
    fn new(scale: f64, sharp: bool) -> Kernel {
        let scale = scale.max(1.0);
        let lobes = if sharp { 3.0 } else { 1.0 };
        let how = |x: f64| {
            let sinc = |x: f64| if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            match x.abs() < lobes {
                false => 0.0,
                true if sharp => sinc(x) * sinc(x / lobes),
                true => 1.0 - x.abs(),
            }
        };
        let taps = 2 * (lobes * scale).ceil() as usize;
        let mut weights = Vec::with_capacity(taps * (PLACES + 1));
        for place in 0..=PLACES {
            let within = place as f64 / PLACES as f64;
            let row: Vec<f64> = (0..taps).map(|t| how((t as f64 + 1.0 - (taps / 2) as f64 - within) / scale)).collect();
            let all: f64 = row.iter().sum();
            weights.extend(row.iter().map(|w| (w / all) as f32));
        }
        Kernel { taps, weights }
    }

    /// The first texel, and the weights from there on.
    fn at(&self, x: f64) -> (isize, &[f32]) {
        let whole = x.floor();
        let place = ((x - whole) * PLACES as f64).round() as usize;
        (whole as isize + 1 - (self.taps / 2) as isize, &self.weights[place * self.taps..][..self.taps])
    }

    /// The picture at a place between its texels, each colour through its curve.
    fn sample(&self, of: &Picture, curves: &[Curve; 3], x: f64, y: f64) -> [f32; 3] {
        let [w, h] = of.size;
        let ((left, across), (top, down)) = (self.at(x), self.at(y));
        let mut all = [0.0f32; 3];
        let inside = left >= 0 && left as usize + self.taps <= w;
        for (j, by) in down.iter().enumerate() {
            let row = &of.texels[3 * w * (top + j as isize).clamp(0, h as isize - 1) as usize..][..3 * w];
            let mut line = [0.0f32; 3];
            let mut add = |t: &[u8], by: f32| {
                line[0] += by * curves[0][usize::from(t[0])];
                line[1] += by * curves[1][usize::from(t[1])];
                line[2] += by * curves[2][usize::from(t[2])];
            };
            if inside {
                row[3 * left as usize..][..3 * self.taps].chunks_exact(3).zip(across).for_each(|(t, &by)| add(t, by));
            } else {
                for (i, &by) in across.iter().enumerate() {
                    add(&row[3 * (left + i as isize).clamp(0, w as isize - 1) as usize..][..3], by);
                }
            }
            (0..3).for_each(|c| all[c] += by * line[c]);
        }
        all
    }
}

/// What becomes of each of the 256 values of a colour.
type Curve = [f32; 256];

fn plain() -> [Curve; 3] {
    [std::array::from_fn(|i| i as f32); 3]
}

/// A picture in the light of another one of the same: that is all it takes from it.
fn lit_as(of: &Picture, like: &Picture) -> Picture {
    let size = of.size;
    let (here, there) = (cut(of, [0; 2], size), cut(like, [0; 2], size));
    let found: [(Curve, Corners); 3] = std::array::from_fn(|c| curve(&here[c].soft(1.0), &there[c].soft(1.0)));
    let texel = |(i, &v): (usize, &u8)| {
        let (curve, bowl) = &found[i % 3];
        (lit_by(curve[usize::from(v)], corners(bowl, i / 3, size)) + 0.5).clamp(0.0, 255.0) as u8
    };
    Picture { size, texels: of.texels.iter().enumerate().map(texel).collect() }
}

/// AMD's RCAS (FidelityFX, MIT licence: `shaders/sharpen.hlsl`, which does the same to the game's picture): each texel is set off against the four beside
/// it, as far as that makes none brighter or darker than what is there. `strength`: 0 (not at all) to 1.
fn sharpened(of: Picture, strength: f32) -> Picture {
    if !(strength > 0.0) {
        return of;
    }
    let ([w, h], strength) = (of.size, strength.min(1.0));
    let at = |x: usize, y: usize| -> [f32; 3] { std::array::from_fn(|c| f32::from(of.texels[3 * (y * w + x) + c]) / 255.0) };
    let luma = |c: [f32; 3]| 0.25 * c[0] + 0.5 * c[1] + 0.25 * c[2];
    let texel = |x: usize, y: usize| -> [u8; 3] {
        let e = at(x, y);
        let around = [at(x, y.saturating_sub(1)), at(x.saturating_sub(1), y), at((x + 1).min(w - 1), y), at(x, (y + 1).min(h - 1))];
        let (lit, middle) = (around.map(luma), luma(e));
        let (least, most) = lit.iter().fold((middle, middle), |(low, high), &l| (low.min(l), high.max(l)));
        // (A single texel unlike all around it is grain.)
        let grain = 1.0 - 0.5 * ((lit.iter().sum::<f32>() / 4.0 - middle).abs() / (most - least).max(1e-5)).min(1.0);
        let lobe = (0..3).map(|c| {
            let (low, high) = around.iter().fold((f32::MAX, f32::MIN), |(low, high), t| (low.min(t[c]), high.max(t[c])));
            (-(low.min(e[c]) / (4.0 * high).max(1e-5))).max((1.0 - high.max(e[c])) / (4.0 * low - 4.0).min(-1e-5))
        });
        let lobe = lobe.fold(f32::MIN, f32::max).min(0.0).max(-0.1875) * strength * grain;
        std::array::from_fn(|c| ((lobe * around.iter().map(|t| t[c]).sum::<f32>() + e[c]) / (4.0 * lobe + 1.0) * 255.0 + 0.5).clamp(0.0, 255.0) as u8)
    };
    let rows = each(h, |y| (0..w).flat_map(|x| texel(x, y)).collect::<Vec<u8>>());
    Picture { size: of.size, texels: rows.concat() }
}

/// How alike two pictures of one size are where they lie, but for their light (1: the same); none: there is too little in the first to tell, as in fog or
/// in the dark, where the grain is most of it.
pub(crate) fn alike_at(a: &Picture, b: &Picture) -> Option<f32> {
    let [a, b] = [a, b].map(|p| drawn(&cut(p, [0; 2], p.size)));
    (even(&a) >= PLAIN_TO_SEE).then(|| alike(&a, &b, [0, 0, a.size[0], a.size[1]], [0; 2], 2) as f32)
}

// ---- One piece ---------------------------------------------------------------------------------------------------------------------------

/// Where in a piece's picture the texels of the window are.
struct Lies {
    whole: Eye,
    eye: Eye,
    window: [f64; 2],
    size: [f64; 2],
    /// In texels of the window: so far from its place it lies.
    off: [f64; 2],
}

impl Lies {
    /// The middles of texels are at whole numbers, in both.
    fn at(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        let place = [2.0 * (x + self.off[0] + 0.5) / self.window[0] - 1.0, 1.0 - 2.0 * (y + self.off[1] + 0.5) / self.window[1]];
        let [u, v] = self.eye.sees(self.whole.ray(place))?;
        Some([(u + 1.0) / 2.0 * self.size[0] - 0.5, (1.0 - v) / 2.0 * self.size[1] - 0.5])
    }

    /// So many texels of the piece go into one of the window.
    fn dense(&self, x: f64, y: f64) -> f64 {
        let ends = [self.at(x, y), self.at(x + 1.0, y), self.at(x, y + 1.0)];
        let [Some(o), Some(a), Some(b)] = ends else { return 0.0 };
        let long = |to: [f64; 2]| (to[0] - o[0]).hypot(to[1] - o[1]);
        long(a).min(long(b))
    }

    /// So many go into one of the photo, in the corners of an area of the window.
    fn in_corners(&self, (from, size): ([usize; 2], [usize; 2])) -> [f64; 4] {
        let end = |n: usize, i: usize| (from[i] + if n == 0 { 0 } else { size[i] - 1 }) as f64;
        [[0, 0], [0, 1], [1, 0], [1, 1]].map(|[x, y]| self.dense(end(x, 0), end(y, 1)) / LARGER as f64)
    }
}

/// The part of the window a piece shows, in whole texels: from where, and how large.
fn area(at: [usize; 2], parts: usize, window: [usize; 2]) -> ([usize; 2], [usize; 2]) {
    let ends = |n: usize, long: usize| {
        let one = long as f64 / parts as f64;
        let from = ((n as f64 - MORE) * one).ceil().max(0.0) as usize;
        (from, (((n as f64 + 1.0 + MORE) * one).floor() as usize).min(long) - from)
    };
    let ((x, w), (y, h)) = (ends(at[0], window[0]), ends(at[1], window[1]));
    ([x, y], [w, h])
}

/// A piece ready to be laid into the photo.
struct Ready<'a> {
    picture: &'a Picture,
    lies: Lies,
    curves: [Curve; 3],
    from: [usize; 2],
    /// What its light is multiplied with, and how much of the whole picture shows in its place, for each texel of the window in its area.
    gain: Colours,
    other: Plane,
    fit: Fit,
}

fn cut(of: &Picture, from: [usize; 2], size: [usize; 2]) -> Colours {
    std::array::from_fn(|c| Plane::from(size, |i| f32::from(of.texels[3 * ((from[1] + i / size[0]) * of.size[0] + from[0] + i % size[0]) + c])))
}

/// The piece as the window would show it.
fn shrunk(piece: &Picture, lies: &Lies, curves: &[Curve; 3], from: [usize; 2], size: [usize; 2]) -> Colours {
    let middle = [0, 1].map(|i| (from[i] + size[i] / 2) as f64);
    let kernel = Kernel::new(lies.dense(middle[0], middle[1]), false);
    let mut out: Colours = std::array::from_fn(|_| Plane::new(size));
    for y in 0..size[1] {
        for x in 0..size[0] {
            let Some([u, v]) = lies.at((from[0] + x) as f64, (from[1] + y) as f64) else { continue };
            let texel = kernel.sample(piece, curves, u, v);
            (0..3).for_each(|c| out[c].of[y * size[0] + x] = texel[c]);
        }
    }
    out
}

/// So much is added to every value where they are compared as light: in the dark a step is nothing.
const DARK: f64 = 4.0;

/// How the light differs from place to place: a slope and a bowl, in both directions.
type Corners = [f64; 5];

/// What that multiplies the light with at a texel of such an area.
fn corners(of: &Corners, i: usize, [w, h]: [usize; 2]) -> f32 {
    let [x, y] = place(i, [w, h]);
    let sum = of[0] * x + of[1] * y + of[2] * x * x + of[3] * x * y + of[4] * y * y;
    sum.exp().clamp(0.25, 4.0) as f32
}

/// Where a texel is in its area: -1 to 1.
fn place(i: usize, [w, h]: [usize; 2]) -> [f64; 2] {
    [(i % w) as f64 / w as f64 * 2.0 - 1.0, (i / w) as f64 / h as f64 * 2.0 - 1.0]
}

/// A value in another light.
fn lit_by(x: f32, gain: f32) -> f32 {
    (x + DARK as f32) * gain - DARK as f32
}

/// What a sum of squares is least for: the numbers that solve these equations (as many as unknowns, the last of each row the other side).
fn solved<const N: usize, const M: usize>(mut of: [[f64; M]; N]) -> [f64; N] {
    for i in 0..N {
        let most = (i..N).max_by(|&a, &b| of[a][i].abs().total_cmp(&of[b][i].abs())).unwrap_or(i);
        of.swap(i, most);
        if of[i][i].abs() < 1e-12 {
            return [0.0; N];
        }
        for j in (0..N).filter(|&j| j != i) {
            let by = of[j][i] / of[i][i];
            let row = of[i];
            (i..M).for_each(|k| of[j][k] -= by * row[k]);
        }
    }
    std::array::from_fn(|i| of[i][M - 1] / of[i][i])
}

/// The curve that makes of the values of `from` those of `to`: both show the same, in another light. A smooth one. What differs from place to place (the
/// dark corners of the one) is told apart from it, or it would become contrast in an even sky, and comes back as [`Corners`].
fn curve(from: &Plane, to: &Plane) -> (Curve, Corners) {
    /// So much a curve that is not needed is held against it: where all is of one brightness, contrast stays as it is.
    const NEEDED: f64 = 1e-4;
    let (low, high) = (DARK.ln(), (255.0 + DARK).ln());
    let deep = |x: f64| (x.max(0.0) + DARK).ln();
    let along = |x: f64| 2.0 * (deep(x) - low) / (high - low) - 1.0;
    let [w, h] = from.size;
    // (What is as bright as can be says nothing.)
    let told = |i: usize| from.of[i] < 252.0 && to.of[i] < 252.0;
    let of = |i: usize| {
        let t = along(f64::from(from.of[i]));
        let [x, y] = place(i, [w, h]);
        ([1.0, t, t * t, t * t * t, x, y, x * x, x * y, y * y], deep(f64::from(to.of[i])) - deep(f64::from(from.of[i])))
    };
    let places: Vec<usize> = (0..h).step_by(2).flat_map(|y| (0..w).step_by(2).map(move |x| y * w + x)).filter(|&i| told(i)).collect();
    let mut found = [0.0; 9];
    // Again with less weight on what does not fit: something moved there.
    for again in 0..3 {
        let mut sums = [[0.0; 10]; 9];
        for &i in &places {
            let (row, want) = of(i);
            let off = want - row.iter().zip(&found).map(|(a, b)| a * b).sum::<f64>();
            let by = if again == 0 { 1.0 } else { 1.0 / (1.0 + (off / 0.1).powi(2)) };
            for (a, sums) in row.iter().zip(&mut sums) {
                row.iter().chain([&want]).zip(sums).for_each(|(b, sum)| *sum += by * a * b);
            }
        }
        (1..9).for_each(|k| sums[k][k] += NEEDED * places.len() as f64);
        found = solved(sums);
    }
    // Only as far as it was seen; beyond that it goes on as there.
    let mut seen: Vec<f32> = places.iter().map(|&i| from.of[i]).collect();
    if seen.len() < 16 {
        return (std::array::from_fn(|i| i as f32), [0.0; 5]);
    }
    seen.sort_unstable_by(f32::total_cmp);
    let ends = [seen[seen.len() / 200], seen[seen.len() - 1 - seen.len() / 200]].map(f64::from);
    // What is as bright as can be in the one: what it is in the other. The lights between go over into that.
    let (n, sum) = (0..w * h).filter(|&i| from.of[i] >= 252.0).fold((0, 0.0), |(n, sum), i| (n + 1, sum + f64::from(to.of[i])));
    let brightest = (n >= 8).then(|| sum / f64::from(n));
    let at_end = {
        let t = along(ends[1]);
        (deep(ends[1]) + found[0] + t * (found[1] + t * (found[2] + t * found[3]))).exp() - DARK
    };
    let mut last = 0.0f64;
    let curve = std::array::from_fn(|v| {
        let t = along((v as f64).clamp(ends[0], ends[1]));
        let more = found[0] + t * (found[1] + t * (found[2] + t * found[3]));
        let value = match brightest {
            Some(top) if v as f64 > ends[1] => at_end + (top - at_end) * (v as f64 - ends[1]) / (255.0 - ends[1]),
            _ => (deep(v as f64) + more).exp() - DARK,
        };
        last = last.max(value).clamp(0.0, 255.0);
        last as f32
    });
    (curve, std::array::from_fn(|k| found[4 + k]))
}

/// What is told apart by, for where a piece lies: what remains without the slow changes of light, and without single texels.
fn drawn(of: &Colours) -> Plane {
    let light = light_of(of).soft(0.8);
    let slow = light.soft(8.0);
    Plane::from(light.size, |i| light.of[i] - slow.of[i])
}

/// How alike the two are if `b` lies `off` from its place, within that rectangle.
fn alike(a: &Plane, b: &Plane, [x0, y0, x1, y1]: [usize; 4], off: [isize; 2], step: usize) -> f64 {
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for y in (y0..y1).step_by(step) {
        let (row, other) = (&a.of[y * a.size[0]..], &b.of[(y as isize + off[1]) as usize * b.size[0]..]);
        for x in (x0..x1).step_by(step) {
            let (p, q) = (f64::from(row[x]), f64::from(other[(x as isize + off[0]) as usize]));
            ab += p * q;
            aa += p * p;
            bb += q * q;
        }
    }
    if aa <= 0.0 || bb <= 0.0 { 0.0 } else { ab / (aa * bb).sqrt() }
}

/// So far from its place a piece is looked for, in texels of the window.
const SEARCHED: isize = 8;

/// Where `b` lies best against `a` within the rectangle, and how alike they are there.
fn lies_best(a: &Plane, b: &Plane, within: [usize; 4], around: [isize; 2], reach: isize, step: usize) -> ([f32; 2], f32) {
    let limit = |v: isize| v.clamp(-SEARCHED, SEARCHED);
    let mut best = (f64::MIN, around);
    for dy in limit(around[1] - reach)..=limit(around[1] + reach) {
        for dx in limit(around[0] - reach)..=limit(around[0] + reach) {
            let how = alike(a, b, within, [dx, dy], step);
            if how > best.0 {
                best = (how, [dx, dy]);
            }
        }
    }
    // Between the texels: the top of the curve through three.
    let (how, at) = best;
    let fine = |axis: usize| {
        let beside = |by: isize| {
            let mut to = at;
            to[axis] += by;
            (to[axis].abs() <= SEARCHED).then(|| alike(a, b, within, to, step))
        };
        let (Some(l), Some(r)) = (beside(-1), beside(1)) else { return at[axis] as f32 };
        let bend = l - 2.0 * how + r;
        at[axis] as f32 + if bend < -1e-9 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) as f32 } else { 0.0 }
    };
    ([fine(0), fine(1)], how as f32)
}

/// Below so much between light and dark (of 255, on the average) there is nothing to tell a place by.
const BLANK: f32 = 1.2;
/// From so much on it has to be found.
const PLAIN_TO_SEE: f32 = 4.0;
/// As alike as this the two are the same thing.
const ALIKE: f32 = 0.5;
/// A piece that is less may still show the same place, only that the wind went through its leaves since the whole picture was drawn. Then it is as alike
/// as this once what is small is smoothed away, no more of it than this is another colour, and it is one of a few (so many parts of all, one at least).
/// (With a wind through the pieces of two real photos, 72 that were less than [`ALIKE`]: 0.61 to 0.95. With another piece's picture, 60: 0.20 at most.)
const ROUGHLY: f32 = 0.5;
const OTHER_THERE: f32 = 0.25;
const FEW: usize = 8;

/// How alike two parts of the window are where they lie, without what is small in them; and where they would be the most.
fn roughly(a: &Colours, b: &Colours, within: [usize; 4]) -> (f32, [f32; 2]) {
    let [a, b] = [a, b].map(|of| {
        let light = light_of(of).soft(6.0);
        let slow = light.soft(24.0);
        Plane::from(light.size, |i| light.of[i] - slow.of[i])
    });
    (alike(&a, &b, within, [0; 2], 3) as f32, lies_best(&a, &b, within, [0; 2], SEARCHED, 3).0)
}

fn even(of: &Plane) -> f32 {
    (of.of.iter().map(|&x| f64::from(x * x)).sum::<f64>() / of.of.len() as f64).sqrt() as f32
}

fn ready<'a>(of: &'a Taken, bare: &Picture, piece: &'a Piece) -> Result<Ready<'a>, String> {
    let window = of.whole.size;
    let (from, size) = area(piece.at, of.parts, window);
    let [w, h] = size;
    if w.min(h) < 6 * SEARCHED as usize {
        return Err("the window is too small for pieces".into());
    }
    let mut lies = Lies {
        whole: Eye::of(&of.view, of.shape),
        eye: Eye::of(&piece.view, of.shape),
        window: window.map(|n| n as f64),
        size: piece.picture.size.map(|n| n as f64),
        off: [0.0; 2],
    };
    let whole = cut(bare, from, size);
    let mut here = shrunk(&piece.picture, &lies, &plain(), from, size);
    let mut fit = Fit { at: piece.at, ..Fit::default() };
    // (Whether something moved in it: then only what is not small can be compared.)
    let mut moved = false;
    let (a, b) = (drawn(&whole), drawn(&here));
    if even(&a) >= BLANK {
        let edge = SEARCHED as usize;
        let all = [edge, edge, w - edge, h - edge];
        // Every second texel first; then all of them around the best.
        let (rough, _) = lies_best(&a, &b, all, [0; 2], SEARCHED, 2);
        let around = rough.map(|x| x.round() as isize);
        let (off, how) = lies_best(&a, &b, all, around, 1, 1);
        // (Faint and unlike: the grain of the film, in a sky for example. That says nothing about the place.)
        if how >= ALIKE || even(&a) >= PLAIN_TO_SEE {
            (fit.off, fit.alike) = (off, Some(how));
            let (mx, my) = (w / 2, h / 2);
            let quarters = [[edge, edge, mx, my], [mx, edge, w - edge, my], [edge, my, mx, h - edge], [mx, my, w - edge, h - edge]];
            fit.quarters = quarters.map(|q| lies_best(&a, &b, q, around, 2, 2).0);
            moved = how < ALIKE;
            // (Less than that is how well it can be told, not where it lies: the views themselves are exact.)
            let sure = if even(&a) >= PLAIN_TO_SEE { 0.25 } else { 0.75 };
            if moved {
                // (Along a skyline the next piece is as alike, but not the most where this one lies.)
                let (how, off) = roughly(&whole, &here, all);
                (fit.roughly, fit.off) = (Some(how), off);
            } else if off.iter().any(|x| x.abs() > sure) {
                lies.off = off.map(f64::from);
                here = shrunk(&piece.picture, &lies, &plain(), from, size);
            }
        }
    }
    // Its light: first the curve, then what differs from place to place.
    let (fine, near) = if moved { (6.0, 8.0) } else { (1.0, 2.0) };
    let found: [_; 3] = std::array::from_fn(|c| curve(&here[c].soft(fine), &whole[c].soft(fine)));
    let curves = found.map(|f| f.0);
    let lit = shrunk(&piece.picture, &lies, &curves, from, size);
    // (The corners first: a smoothed slope is wrong at the edge.)
    let bowl: Colours = std::array::from_fn(|c| Plane::from(size, |i| corners(&found[c].1, i, size)));
    let placed: Colours = std::array::from_fn(|c| Plane::from(size, |i| lit_by(lit[c].of[i], bowl[c].of[i])));
    let without: Colours = std::array::from_fn(|c| Plane::from(size, |i| lit_by(whole[c].of[i], 1.0 / bowl[c].of[i])));
    let (dark, slow_whole, near_whole) = (DARK as f32, soft(&without, 12.0), soft(&whole, near));
    let compared = |lit: &Colours| {
        let slow = soft(lit, 12.0);
        let rest: Colours = std::array::from_fn(|c| Plane::from(size, |i| ((slow_whole[c].of[i] + dark) / (slow[c].of[i] + dark)).clamp(0.5, 2.0)));
        let right: Colours = std::array::from_fn(|c| Plane::from(size, |i| lit_by(placed[c].of[i], rest[c].of[i]).clamp(0.0, 255.0)));
        // Where it shows something else (it moved, or it was too bright or too dark to tell) the whole picture stays.
        let seen = soft(&right, near);
        let apart = Plane::from(size, |i| (0..3).map(|c| (seen[c].of[i] - near_whole[c].of[i]).abs()).fold(0.0, f32::max));
        let other = Plane::from(size, |i| ((apart.of[i] - 28.0) / 28.0).clamp(0.0, 1.0));
        (rest, right, apart, other)
    };
    let (mut rest, mut right, mut apart, mut other) = compared(&lit);
    if other.of.iter().any(|&x| x > 0.0) {
        // (Its colour says nothing about the light around it: once more without it.)
        let wide = other.average(4);
        let same: Colours = std::array::from_fn(|c| Plane::from(size, |i| if wide.of[i] > 0.0 { without[c].of[i] } else { lit[c].of[i] }));
        (rest, right, apart, other) = compared(&same);
    }
    let gain: Colours = std::array::from_fn(|c| Plane::from(size, |i| bowl[c].of[i] * rest[c].of[i]));
    fit.other = other.of.iter().sum::<f32>() / other.of.len() as f32;
    fit.left = apart.of.iter().sum::<f32>() / apart.of.len() as f32;
    let mean = |of: &Colours| light_of(of).of.iter().map(|&x| f64::from(x)).sum::<f64>();
    fit.light = (mean(&right) / mean(&here).max(1.0)) as f32;
    Ok(Ready { picture: &piece.picture, lies, curves, from, gain, other: other.soft(1.0), fit })
}

// ---- All of them -------------------------------------------------------------------------------------------------------------------------

/// Whether a piece belongs where it lies; else why not.
fn fits(fit: &Fit) -> Result<(), String> {
    let [x, y] = fit.at;
    let far = fit.off[0].abs().max(fit.off[1].abs());
    match fit.alike {
        Some(how) if how < ALIKE && !(fit.roughly.is_some_and(|all| all >= ROUGHLY) && fit.other <= OTHER_THERE) => {
            Err(format!("piece {x},{y} shows something else ({how:.2} alike, {:.2} roughly)", fit.roughly.unwrap_or(0.0)))
        }
        Some(_) if far > 4.0 => Err(format!("piece {x},{y} lies {far:.1} texels from its place")),
        _ if fit.other > 0.5 => Err(format!("piece {x},{y} is another picture for {:.0} %", 100.0 * fit.other)),
        _ => Ok(()),
    }
}

/// How much a piece counts at a place (in parts from its own first edge), so that all of them together are one.
fn share(place: f64, n: usize, parts: usize) -> f32 {
    let ramp = |over: f64| (over / (2.0 * MORE * USED) + 0.5).clamp(0.0, 1.0);
    let from = if n == 0 { 1.0 } else { ramp(place - n as f64) };
    let to = if n + 1 == parts { 1.0 } else { ramp((n + 1) as f64 - place) };
    (from * to) as f32
}

/// What the engine laid over its picture: one where it is seen.
fn laid_over(whole: &Picture, bare: Option<&Picture>) -> Option<Plane> {
    let bare = bare?;
    let size = whole.size;
    // (On the average of nine: one texel alone is the engine's own unrest.)
    let apart: Colours = std::array::from_fn(|c| Plane::from(size, |i| f32::from(whole.texels[3 * i + c]) - f32::from(bare.texels[3 * i + c])).average(1));
    let there = Plane::from(size, |i| if apart.iter().any(|a| a.of[i].abs() > 10.0) { 1.0 } else { 0.0 });
    // (Nor are a few here and there, leaves in the sun say: whatever it lays over is a line at least.)
    let many = there.average(12);
    let there = Plane::from(size, |i| if many.of[i] > 0.05 { there.of[i] } else { 0.0 });
    there.of.iter().any(|&x| x > 0.0).then(|| {
        let wide = there.average(2);
        Plane::from(size, |i| if wide.of[i] > 0.0 { 1.0 } else { 0.0 }).average(1)
    })
}

/// So many threads work on it: the game goes on beside them.
const THREADS: usize = 3;

/// Lets `THREADS` threads do each of `0..n`, with little claim on the processor.
fn each<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    let next = AtomicUsize::new(0);
    let work = || {
        // SAFETY: this thread's own, which ends here.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= n {
                return done;
            }
            done.push((i, f(i)));
        }
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..THREADS.min(n)).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    all.sort_unstable_by_key(|d| d.0);
    all.into_iter().map(|d| d.1).collect()
}

/// The photo, sharpened as the player has the game's picture (0 to 1). What was found out about each piece comes back either way.
pub(crate) fn join(of: &Taken, sharp: f32) -> (Vec<Fit>, Result<Joined, String>) {
    let window = of.whole.size;
    let good = |p: &Picture| p.texels.len() == 3 * p.size[0] * p.size[1] && p.size == window;
    if !good(&of.whole) || !of.bare.iter().chain(&of.drawn).chain(of.pieces.iter().map(|p| &p.picture)).all(good) || of.pieces.len() != of.parts * of.parts {
        return (Vec::new(), Err("the pictures are not of one size, or not all there".into()));
    }
    // (The photo is as bright as the ordinary one, whatever the engine's eye was used to meanwhile.)
    let plain = match &of.drawn {
        Some(drawn) => &lit_as(drawn, of.bare.as_ref().unwrap_or(&of.whole)),
        None => of.bare.as_ref().unwrap_or(&of.whole),
    };
    let mut all = Vec::new();
    for ready in each(of.pieces.len(), |i| ready(of, plain, &of.pieces[i])) {
        match ready {
            Ok(ready) => all.push(ready),
            Err(why) => return (Vec::new(), Err(why)),
        }
    }
    let found: Vec<Fit> = all.iter().map(|r| r.fit).collect();
    if let Some(why) = found.iter().find_map(|f| fits(f).err()) {
        return (found, Err(why));
    }
    let moved = found.iter().filter(|f| f.roughly.is_some()).count();
    if moved > (found.len() / FEW).max(1) {
        return (found, Err(format!("{moved} of its {} pieces do not show what the whole picture does", of.pieces.len())));
    }
    let mut joined = laid(of, plain, &all);
    if joined.enlarged > MOSTLY {
        let why = format!("{:.0} % of it would be the ordinary photo enlarged", 100.0 * joined.enlarged);
        return (found, Err(why));
    }
    joined.picture = sharpened(joined.picture, sharp);
    (found, Ok(joined))
}

/// With so much of the whole picture in it, it is no photo of pieces.
const MOSTLY: f32 = 0.6;

fn laid(of: &Taken, stays: &Picture, all: &[Ready]) -> Joined {
    let window = of.whole.size;
    let size = window.map(|n| LARGER * n);
    let over = laid_over(&of.whole, of.bare.as_ref());
    let dense: Vec<f64> = all.iter().flat_map(|r| r.lies.in_corners((r.from, r.other.size))).collect();
    let fewest = dense.iter().copied().fold(f64::INFINITY, f64::min);
    let sharp: Vec<Kernel> = dense.chunks(4).map(|d| Kernel::new(d.iter().sum::<f64>() / d.len() as f64, true)).collect();
    let (enlarging, plain) = (Kernel::new(1.0, true), plain());
    let row = |j: usize| {
        let mut texels = Vec::with_capacity(3 * size[0]);
        let mut enlarged = [0.0f32; 2];
        let y = (j as f64 + 0.5) / LARGER as f64 - 0.5;
        let down = (j as f64 + 0.5) / size[1] as f64 * of.parts as f64;
        let in_row: Vec<(&Ready, &Kernel, f32)> =
            all.iter().zip(&sharp).map(|(r, k)| (r, k, share(down, r.fit.at[1], of.parts))).filter(|r| r.2 > 0.0).collect();
        for i in 0..size[0] {
            let x = (i as f64 + 0.5) / LARGER as f64 - 0.5;
            let along = (i as f64 + 0.5) / size[0] as f64 * of.parts as f64;
            let laid = over.as_ref().map_or(0.0, |o| o.between(x, y));
            let (mut texel, mut other) = ([0.0f32; 3], 0.0f32);
            if laid < 1.0 {
                for &(r, kernel, by) in &in_row {
                    let by = by * share(along, r.fit.at[0], of.parts);
                    if by <= 0.0 {
                        continue;
                    }
                    let here = [x - r.from[0] as f64, y - r.from[1] as f64];
                    other += by * r.other.between(here[0], here[1]);
                    // (Every place of a part lies in its own piece.)
                    let Some([u, v]) = r.lies.at(x, y) else { continue };
                    let found = kernel.sample(r.picture, &r.curves, u, v);
                    (0..3).for_each(|c| texel[c] += by * lit_by(found[c], r.gain[c].between(here[0], here[1])));
                }
            }
            enlarged = [enlarged[0] + laid.max(other).clamp(0.0, 1.0), enlarged[1] + laid];
            for (by, from) in [(other, stays), (laid, &of.whole)] {
                if by > 0.0 {
                    let found = enlarging.sample(from, &plain, x, y);
                    (0..3).for_each(|c| texel[c] += by.min(1.0) * (found[c] - texel[c]));
                }
            }
            texels.extend(texel.map(|x| (x + 0.5).clamp(0.0, 255.0) as u8));
        }
        (texels, enlarged)
    };
    // (A few rows at a time.)
    const ROWS: usize = 16;
    let bands = each(size[1].div_ceil(ROWS), |b| (b * ROWS..((b + 1) * ROWS).min(size[1])).map(row).collect::<Vec<_>>());
    let mut texels = Vec::with_capacity(3 * size[0] * size[1]);
    let mut enlarged = [0.0f64; 2];
    for (row, part) in bands.into_iter().flatten() {
        texels.extend_from_slice(&row);
        enlarged = [enlarged[0] + f64::from(part[0]), enlarged[1] + f64::from(part[1])];
    }
    let [enlarged, laid_over] = enlarged.map(|n| (n / (size[0] * size[1]) as f64) as f32);
    Joined { picture: Picture { size, texels }, dense: fewest, enlarged, laid_over }
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
pub(crate) mod tests;
