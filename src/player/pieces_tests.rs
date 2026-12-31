//! A made-up scene, seen as the engine would show it: in its own light, with dark corners and with every texel the average of what lies in it.
use super::*;
use crate::engine::photo_view::View;

/// As fine as this the scene is, in directions: a window of [`WINDOW`] cannot show it all, one of twice the size nearly.
const FINE: f64 = 330.0;
pub(crate) const WINDOW: [usize; 2] = [480, 270];
pub(crate) const SHAPE: f64 = 480.0 / 270.0;

fn chance(at: [i64; 3], of: u64) -> f64 {
    let mut n = of;
    for x in at {
        n = (n ^ x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        n ^= n >> 29;
    }
    (n >> 40) as f64 / (1u64 << 24) as f64
}

/// Hills and valleys between 0 and 1, `often` in one.
fn hills(ray: V, often: f64, of: u64) -> f64 {
    let at = ray.map(|x| x * often);
    let low = at.map(f64::floor);
    let part: V = std::array::from_fn(|i| at[i] - low[i]);
    let mut all = 0.0;
    for corner in 0..8 {
        let on = [corner & 1, corner >> 1 & 1, corner >> 2];
        let by: f64 = (0..3).map(|i| if on[i] == 1 { part[i] } else { 1.0 - part[i] }).product();
        all += by * chance(std::array::from_fn(|i| low[i] as i64 + on[i]), of);
    }
    all
}

/// How bright it is there, red, green and blue.
fn scene(ray: V) -> [f64; 3] {
    let ray = unit(ray);
    // A bright sky, a dark ground, and a lamp.
    let sky = ((ray[2] + 0.02) * 40.0).clamp(0.0, 1.0);
    let lamp = if dot(ray, unit([0.35, 1.0, -0.12])) > 0.9996 { 6.0 } else { 0.0 };
    let (coarse, fine) = (hills(ray, 14.0, 1), hills(ray, FINE, 2));
    let squares = if (ray[0] * 60.0).floor() as i64 + (ray[2] * 60.0).floor() as i64 & 1 == 0 { 0.7 } else { 1.0 };
    let ground = (0.05 + 0.3 * coarse) * squares * (0.35 + 1.3 * fine);
    let above = 1.4 + 0.5 * coarse;
    std::array::from_fn(|c| ground * [1.0, 0.8, 0.6][c] * (1.0 - sky) + above * [0.6, 0.8, 1.0][c] * sky + lamp)
}

/// As the window would show it: the light follows what is seen, and with `corners` they are dark.
pub(crate) fn shown(view: &View, size: [usize; 2], corners: bool) -> Picture {
    let light = {
        let eye = Eye::of(view, SHAPE);
        let rays = (0..24 * 24).map(|i| eye.ray([(i % 24) as f64 / 12.0 - 0.96, (i / 24) as f64 / 12.0 - 0.96]));
        let mean = rays.map(|r| scene(r)[1].min(3.0)).sum::<f64>() / 576.0;
        // (It does not follow all the way.)
        0.6 / mean.powf(0.6)
    };
    lit(view, size, light, corners)
}

fn lit(view: &View, size: [usize; 2], light: f64, corners: bool) -> Picture {
    const WITHIN: usize = 4;
    let eye = Eye::of(view, SHAPE);
    let row = |j: usize| {
        let mut row = Vec::with_capacity(3 * size[0]);
        for i in 0..size[0] {
            let mut all = [0.0; 3];
            for k in 0..WITHIN * WITHIN {
                let at = |n: usize, k: usize, long: usize| 2.0 * (n as f64 + (k as f64 + 0.5) / WITHIN as f64) / long as f64 - 1.0;
                let place = [at(i, k % WITHIN, size[0]), -at(j, k / WITHIN, size[1])];
                let dark = if corners { 1.0 - 0.25 * (place[0] * place[0] + place[1] * place[1]) } else { 1.0 };
                let here = scene(eye.ray(place));
                (0..3).for_each(|c| all[c] += dark * (1.0 - (-here[c] * light).exp()).powf(1.0 / 2.2));
            }
            row.extend(all.map(|x| (x * 255.0 / (WITHIN * WITHIN) as f64 + 0.5) as u8));
        }
        row
    };
    Picture { size, texels: each(size[1], row).concat() }
}

/// A camera that looks a little to the side and down, and leans.
pub(crate) fn camera(angle: f32) -> View {
    let ahead = unit([0.12, 1.0, -0.06]);
    let right = unit(cross(ahead, unit([0.05, 0.0, 1.0])));
    let above = cross(right, ahead);
    let v = |v: V| v.map(|x| x as f32);
    View { right: v(right), ahead: v(ahead), above: v(above), angle }
}

fn taken(view: &View, parts: usize, corners: bool, turned: impl Fn(View) -> View) -> Taken {
    let piece = |at| {
        let view = view_of(view, SHAPE, at, parts).unwrap();
        Piece { at, view, picture: shown(&turned(view), WINDOW, false) }
    };
    let pieces = order(parts).into_iter().map(piece).collect();
    Taken { view: *view, shape: SHAPE, parts, whole: shown(view, WINDOW, corners), bare: None, drawn: None, pieces }
}

/// How far two pictures are apart on the average, of 255.
pub(crate) fn apart(a: &Picture, b: &Picture) -> f64 {
    assert_eq!(a.size, b.size);
    let all: f64 = a.texels.iter().zip(&b.texels).map(|(&a, &b)| (f64::from(a) - f64::from(b)).powi(2)).sum();
    (all / a.texels.len() as f64).sqrt()
}

pub(crate) fn enlarged(of: &Picture) -> Picture {
    let (kernel, size) = (Kernel::new(1.0, true), of.size.map(|n| LARGER * n));
    let texel = |i: usize| {
        let at = |n: usize| (n as f64 + 0.5) / LARGER as f64 - 0.5;
        kernel.sample(of, &plain(), at(i % size[0]), at(i / size[0])).map(|x| (x + 0.5).clamp(0.0, 255.0) as u8)
    };
    Picture { size, texels: (0..size[0] * size[1]).flat_map(texel).collect() }
}

/// What the photo should be: the scene drawn at that size in the light of the whole picture.
pub(crate) fn truth(view: &View, corners: bool) -> Picture {
    let size = WINDOW.map(|n| LARGER * n);
    shown(view, size, corners)
}

/// For a look at them (`TEQUILA_TEST_PICTURES=<folder>`).
pub(crate) fn look(name: &str, of: &Picture) {
    if let Some(folder) = std::env::var_os("TEQUILA_TEST_PICTURES") {
        let file = crate::render::pictures::png(of.size.map(|n| n as u32), &of.texels);
        std::fs::write(std::path::Path::new(&folder).join(name), file).unwrap();
    }
}

#[test]
fn each_part_is_in_the_middle_of_its_piece_and_all_of_it() {
    for (angle, parts) in [(20.0, 2), (45.0, 3), (75.0, 3), (100.0, 4)] {
        let whole = camera(angle);
        let eye = Eye::of(&whole, SHAPE);
        for at in order(parts) {
            let view = view_of(&whole, SHAPE, at, parts).unwrap();
            assert!(is_a_view(&view));
            let piece = Eye::of(&view, SHAPE);
            let [x, y] = part(at, parts, MORE);
            // Round the edge: nothing of it is outside, and it reaches the edge on both sides of one axis at least.
            let round = (0..=40).flat_map(|i| {
                let t = f64::from(i) / 40.0;
                let along = |[a, b]: [f64; 2]| a + (b - a) * t;
                [[along(x), y[0]], [along(x), y[1]], [x[0], along(y)], [x[1], along(y)]]
            });
            let ends = round.map(|p| piece.sees(eye.ray(p)).unwrap()).fold([[1.0f64, -1.0]; 2], |e, p| [0, 1].map(|i| [e[i][0].min(p[i]), e[i][1].max(p[i])]));
            assert!(ends.iter().flatten().all(|x| x.abs() < 1.0 + 1e-4), "{at:?} {ends:?}");
            assert!(ends.iter().any(|e| e[0] < -1.0 + 1e-4 && e[1] > 1.0 - 1e-4), "{at:?} {ends:?}");
            // The middle one looks where the whole looks, as upright.
            if parts == 3 && at == [1, 1] {
                assert!((0..3).all(|i| (view.ahead[i] - whole.ahead[i]).abs() < 1e-5 && (view.above[i] - whole.above[i]).abs() < 1e-5));
            }
        }
    }
    assert!(view_of(&camera(2.0), SHAPE, [0, 0], 3).is_err(), "narrower than the engine takes");
    let whole = camera(45.0);
    let mirrored = View { right: whole.right.map(|x| -x), ..whole };
    assert!(view_of(&mirrored, SHAPE, [0, 0], 3).is_err() && view_of(&View { angle: f32::NAN, ..whole }, SHAPE, [0, 0], 3).is_err());
    assert_eq!(order(2), [[0, 0], [1, 0], [1, 1], [0, 1]]);
}

#[test]
fn the_shares_of_all_pieces_are_one() {
    for parts in 2..5 {
        for i in 0..=1000 {
            let place = f64::from(i) / 1000.0 * parts as f64;
            let all: f32 = (0..parts).map(|n| share(place, n, parts)).sum();
            assert!((all - 1.0).abs() < 1e-5, "{place}");
            // And none has one beyond what it shows.
            (0..parts).filter(|&n| share(place, n, parts) > 0.0).for_each(|n| assert!(place > n as f64 - MORE && place < (n + 1) as f64 + MORE));
        }
    }
}

#[test]
fn a_smoothed_plane_keeps_its_level_up_to_the_edge() {
    let flat = Plane::from([31, 17], |_| 7.0);
    assert!(flat.soft(12.0).of.iter().all(|x| (x - 7.0).abs() < 1e-3));
    let mut dot = Plane::new([101, 101]);
    dot.of[50 * 101 + 50] = 1000.0;
    let soft = dot.soft(4.0);
    assert!((soft.of.iter().sum::<f32>() - 1000.0).abs() < 0.5);
    // As wide as it should be, in both directions.
    let wide = |f: &dyn Fn(usize) -> f32| (0..101).map(|i| (i as f32 - 50.0).powi(2) * f(i)).sum::<f32>() / (0..101).map(f).sum::<f32>();
    for of in [wide(&|i| soft.at(i, 50)), wide(&|i| soft.at(50, i))] {
        assert!((of.sqrt() - 4.0).abs() < 0.5, "{}", of.sqrt());
    }
}

#[test]
fn a_curve_undoes_another_light() {
    let to = Plane::from([200, 100], |i| 20.0 + 200.0 * ((i * 7919 % 20000) as f32 / 20000.0));
    let from = Plane::from([200, 100], |i| 255.0 * (to.of[i] / 255.0).powf(1.4));
    let (found, corners) = curve(&from, &to);
    assert!(corners.iter().all(|c| c.abs() < 0.01), "{corners:?}");
    assert!(found.windows(2).all(|w| w[0] <= w[1]), "it only rises");
    for x in [30.0f32, 60.0, 128.0, 200.0] {
        let there = 255.0 * (x / 255.0).powf(1.4);
        assert!((found[there.round() as usize] - x).abs() < 3.0, "{x}: {}", found[there.round() as usize]);
    }
    // Lights that are as bright as can be in the one and nearly so in the other.
    let lamp = |of: &Plane, bright: f32| Plane::from(of.size, |i| if i < 200 { bright } else { of.of[i] });
    let (found, _) = curve(&lamp(&from, 255.0), &lamp(&to, 249.0));
    assert!((found[255] - 249.0).abs() < 1.0, "{}", found[255]);
    // All of one value.
    let one = curve(&Plane::from([50, 50], |_| 100.0), &Plane::from([50, 50], |_| 120.0)).0;
    assert!((one[100] - 120.0).abs() < 1.5, "{}", one[100]);
}

#[test]
fn pieces_become_a_photo_that_shows_more_than_the_window() {
    let view = camera(45.0);
    let of = taken(&view, 3, true, |v| v);
    let (fits, joined) = join(&of, 0.0);
    let joined = joined.unwrap();
    let (want, large) = (truth(&view, true), enlarged(&of.whole));
    ["whole.png", "large.png", "joined.png", "want.png"].iter().zip([&of.whole, &large, &joined.picture, &want]).for_each(|(name, p)| look(name, p));
    let (now, before) = (apart(&joined.picture, &want), apart(&large, &want));
    println!("{now:.2} from the truth, enlarged {before:.2}; dense {:.2}, enlarged {:.4}", joined.dense, joined.enlarged);
    fits.iter().for_each(|f| println!("{f:?}"));
    assert_eq!(joined.picture.size, [960, 540]);
    assert!(now < 0.5 * before, "{now} {before}");
    assert!(joined.dense > 0.8 && joined.enlarged < 0.02 && joined.laid_over == 0.0);
    assert!(fits.iter().all(|f| f.alike.is_none_or(|a| a > 0.8) && f.off.iter().all(|x| x.abs() < 0.5)));
    assert!(fits.iter().filter(|f| f.alike.is_some()).count() >= 6);
}

#[test]
fn a_piece_a_little_beside_its_place_is_put_there() {
    // All of them turned by a texel and a half of the window.
    let by = (45f32.to_radians() / 270.0) * 1.5;
    let turned = |v: View| View { ahead: std::array::from_fn(|i| v.ahead[i] + by * v.right[i]), right: std::array::from_fn(|i| v.right[i] - by * v.ahead[i]), ..v };
    let view = camera(45.0);
    let of = taken(&view, 3, false, turned);
    let (fits, joined) = join(&of, 0.0);
    let (now, before) = (apart(&joined.unwrap().picture, &truth(&view, false)), apart(&enlarged(&of.whole), &truth(&view, false)));
    println!("{now:.2} from the truth, enlarged {before:.2}");
    // (At one edge of the photo there is nothing of it in any piece.)
    assert!(now < 0.8 * before, "{now} {before}");
    assert!(fits.iter().filter(|f| f.alike.is_some()).all(|f| (f.off[0].abs() - 1.5).abs() < 0.4 && f.off[1].abs() < 0.3), "{fits:?}");
}

#[test]
fn pieces_of_another_picture_are_no_photo() {
    let view = camera(45.0);
    // Mirrored, upside down, with another angle, or looking elsewhere: what a wrong idea of the engine's numbers would give.
    let wrong: [fn(View) -> View; 4] = [
        |v| View { right: v.right.map(|x| -x), ..v },
        |v| View { above: v.above.map(|x| -x), ..v },
        |v| View { angle: v.angle * 1.3, ..v },
        |v| View { ahead: std::array::from_fn(|i| v.ahead[i] + 0.1 * v.right[i]), ..v },
    ];
    for turned in wrong {
        let (fits, joined) = join(&taken(&view, 2, false, turned), 0.0);
        let why = joined.err().expect("it is no photo");
        println!("{why}");
        assert_eq!(fits.len(), 4);
    }
    let mut of = taken(&view, 2, false, |v| v);
    of.pieces.pop();
    assert!(join(&of, 0.0).1.is_err());
}

#[test]
fn what_the_engine_lays_over_its_picture_stays_as_it_was() {
    let view = camera(45.0);
    let mut of = taken(&view, 2, false, |v| v);
    let bare = of.whole.clone();
    // A frame round it.
    for (i, t) in of.whole.texels.chunks_exact_mut(3).enumerate() {
        let (x, y) = (i % WINDOW[0], i / WINDOW[0]);
        if x < 20 || y < 20 || x >= WINDOW[0] - 20 || y >= WINDOW[1] - 20 {
            t.copy_from_slice(&[250, 240, 230]);
        }
    }
    of.bare = Some(bare);
    let joined = join(&of, 0.0).1.unwrap();
    look("framed.png", &joined.picture);
    let at = |x: usize, y: usize| <[u8; 3]>::try_from(&joined.picture.texels[3 * (y * 960 + x)..][..3]).unwrap();
    assert_eq!([at(10, 270), at(500, 5), at(950, 530), at(30, 30)], [[250, 240, 230]; 4]);
    assert!(joined.laid_over > 0.2 && joined.laid_over < 0.35, "{}", joined.laid_over);
    // A thin line is one too, and some texels here and there are none.
    let mut few = of.bare.clone().unwrap();
    let put = |p: &mut Picture, x: usize, y: usize| p.texels[3 * (y * WINDOW[0] + x)..][..3].copy_from_slice(&[255, 255, 255]);
    (0..20).for_each(|i| [0, 1].into_iter().for_each(|k| put(&mut few, 40 + 20 * i + k, 30 + 37 * i % 200)));
    assert!(laid_over(&few, of.bare.as_ref()).is_none());
    (100..200).for_each(|x| [0, 1].into_iter().for_each(|k| put(&mut few, x, 240 + k)));
    let line = laid_over(&few, of.bare.as_ref()).unwrap();
    assert!((100..200).all(|x| line.at(x, 240) == 1.0) && line.at(150, 200) == 0.0);
    // Inside it is the photo.
    let want = truth(&view, false);
    look("framed-want.png", &want);
    join(&of, 0.0).0.iter().for_each(|f| println!("{f:?}"));
    let inside = |p: &Picture| Picture { size: [800, 400], texels: (70..470).flat_map(|y| p.texels[3 * (y * 960 + 80)..][..2400].to_vec()).collect() };
    println!("inside {:.2}, enlarged {:.2}", apart(&inside(&joined.picture), &inside(&want)), apart(&inside(&enlarged(of.bare.as_ref().unwrap())), &inside(&want)));
    assert!(apart(&inside(&joined.picture), &inside(&want)) < 0.5 * apart(&inside(&enlarged(of.bare.as_ref().unwrap())), &inside(&want)));
}

#[test]
fn there_are_pieces_until_every_texel_is_drawn() {
    let window = [1920, 1080];
    // (What Photo Mode had in the first two photos taken in the game.)
    let dense = |angle, parts| density(&camera(angle), SHAPE, parts, window).unwrap();
    let all: Vec<_> = [20.0, 35.0, 49.55, 60.0, 75.0].into_iter().map(|angle| (angle, enough(&camera(angle), SHAPE, window).unwrap(), [3, 4, 5].map(|n| dense(angle, n)))).collect();
    println!("{all:.2?}");
    assert!((dense(49.55, 3) - 0.8124).abs() < 0.002, "as the join reckoned it in the game");
    assert_eq!(enough(&camera(49.55), SHAPE, window).unwrap(), 4);
    for (_, parts, dense) in all {
        assert!(parts == 5 || dense[parts - 3] >= 1.0, "{parts} {dense:?}");
    }
}

#[test]
fn only_what_was_drawn_is_in_the_photo_in_the_light_of_the_ordinary_one() {
    let view = camera(45.0);
    let mut of = taken(&view, 3, true, |v| v);
    // The ordinary one: with marks nobody drew, and in another light than the engine has while it draws the pieces.
    let drawn = Picture { size: WINDOW, texels: of.whole.texels.iter().map(|&t| (255.0 * (f32::from(t) / 255.0).powf(1.25)) as u8).collect() };
    let want = truth(&view, true);
    let mark = |p: &mut Picture| (0..WINDOW[0] * WINDOW[1]).filter(|i| i % WINDOW[0] % 60 < 6 && i / WINDOW[0] % 60 < 6).for_each(|i| p.texels[3 * i..][..3].copy_from_slice(&[255, 0, 255]));
    mark(&mut of.whole);
    of.drawn = Some(drawn);
    // In one piece something moved: there the whole one stays, the one that was drawn.
    let gone = &mut of.pieces[4].picture;
    (0..WINDOW[0] * WINDOW[1]).filter(|i| (200..280).contains(&(i % WINDOW[0])) && (100..180).contains(&(i / WINDOW[0]))).for_each(|i| gone.texels[3 * i..][..3].copy_from_slice(&[0, 255, 0]));
    let joined = join(&of, 0.0).1.unwrap();
    look("only-drawn.png", &joined.picture);
    let marks = joined.picture.texels.chunks_exact(3).filter(|t| t[0] > 170 && t[1] < 110 && t[2] > 170).count();
    let (now, dark) = (apart(&joined.picture, &want), apart(&enlarged(of.drawn.as_ref().unwrap()), &want));
    println!("{now:.2} from the truth (in the other light {dark:.2}), {:.4} of it enlarged, {marks} marks", joined.enlarged);
    // Nothing of what moved is seen, there or in the light around it.
    let of_that = |p: &Picture| Picture { size: [240, 200], texels: (180..380).flat_map(|y| p.texels[3 * (y * 960 + 360)..][..720].to_vec()).collect() };
    let there = apart(&of_that(&joined.picture), &of_that(&want));
    println!("{there:.2} from the truth around what moved");
    assert!(marks == 0 && joined.enlarged > 0.003 && now < 0.1 * dark && there < 4.0);
}

#[test]
fn a_sharpened_picture_has_no_halo() {
    // An edge, a line and a flat part.
    let of = Picture { size: [48, 16], texels: (0..48 * 16).flat_map(|i| [match i % 48 { 0..12 => 60, 12..14 => 100, 14..30 => 180, 30 => 120, _ => 180 }; 3]).collect() };
    assert!(sharpened(of.clone(), 0.0) == of);
    let sharp = sharpened(of.clone(), 1.0);
    let row = |p: &Picture| (0..48).map(|x| i32::from(p.texels[3 * (8 * 48 + x)])).collect::<Vec<_>>();
    let (before, after) = (row(&of), row(&sharp));
    println!("{after:?}");
    assert!(before.iter().zip(&after).enumerate().all(|(x, (b, a))| (10..16).contains(&x) || (29..32).contains(&x) || a == b), "the flat parts stay");
    assert!(after[30] < before[30], "the line stands out more");
    assert!(after.iter().all(|&a| (0..=255).contains(&a)));
}

#[test]
fn a_photo_keeps_the_finest_a_piece_has() {
    // Stripes of so many texels a wave, laid at a scale as of a piece in a photo, against the stripes as they should be.
    let (kernel, scale) = (Kernel::new(1.08, true), 1.08);
    let wave = |x: f64, long: f64| 128.0 + 90.0 * (std::f64::consts::TAU * x / long).sin();
    let kept = |long: f64| {
        let of = Picture { size: [256, 8], texels: (0..256 * 8).flat_map(|i| [(wave((i % 256) as f64, long) + 0.5) as u8; 3]).collect() };
        let (mut want, mut has) = (0.0, 0.0);
        for i in 20..200 {
            let x = i as f64 * scale + 0.3;
            let w = wave(x, long) - 128.0;
            want += w * w;
            has += w * (f64::from(kernel.sample(&of, &plain(), x, 4.0)[0]) - 128.0);
        }
        has / want
    };
    let all = [8.0, 4.0, 3.0].map(kept);
    println!("{all:.3?}");
    assert!(all[0] > 0.98 && all[0] < 1.03 && all[1] > 0.95 && all[2] > 0.75, "{all:?}");
}

/// As if a wind went through it: each little part (`often` texels) is a little elsewhere, `far` of them at the most.
pub(crate) fn blown(of: &Picture, far: f64, often: f64) -> Picture {
    let ([w, h], kernel, plain) = (of.size, Kernel::new(1.0, false), plain());
    let row = |y: usize| {
        let texel = |x: usize| {
            let by = |seed: u64| 2.0 * far * (hills([x as f64 / often, y as f64 / often, 0.5], 1.0, seed) - 0.5);
            kernel.sample(of, &plain, x as f64 + by(3), y as f64 + by(4)).map(|v| (v + 0.5) as u8)
        };
        (0..w).flat_map(texel).collect::<Vec<u8>>()
    };
    Picture { size: of.size, texels: each(h, row).concat() }
}

#[test]
fn a_piece_the_wind_went_through_is_laid_where_it_belongs_but_no_more_than_a_few() {
    let view = camera(45.0);
    let of = |blown_ones: &[usize]| {
        let mut of = taken(&view, 3, false, |v| v);
        for &i in blown_ones {
            of.pieces[i].picture = blown(&of.pieces[i].picture, 45.0, 12.0);
        }
        of
    };
    let want = truth(&view, false);
    let (fits, joined) = join(&of(&[7]), 0.0);
    println!("{:?}", fits[7]);
    let joined = joined.unwrap();
    look("blown.png", &joined.picture);
    assert!(fits[7].alike.is_some_and(|how| how < ALIKE) && fits.iter().filter(|f| f.roughly.is_some()).count() == 1);
    // The others are what they were, and this one is where it was drawn, not the whole picture enlarged.
    let still = join(&of(&[]), 0.0).1.unwrap();
    let ([w, _], third) = (still.picture.size, still.picture.size.map(|n| n / 3));
    let far = |a: &Picture, b: &Picture, [x0, y0]: [usize; 2]| {
        let texels = (y0 + 30..y0 + third[1] - 30).flat_map(|y| (3 * (y * w + x0 + 30)..3 * (y * w + x0 + third[0] - 30)).step_by(1));
        let all: Vec<f64> = texels.map(|i| (f64::from(a.texels[i]) - f64::from(b.texels[i])).abs()).collect();
        all.iter().sum::<f64>() / all.len() as f64
    };
    assert_eq!(far(&joined.picture, &still.picture, [0, 0]), 0.0);
    println!("{:.1} from the truth in the middle, {:.4} enlarged", far(&joined.picture, &want, [third[0], 2 * third[1]]), joined.enlarged);
    assert!(joined.enlarged < 0.03, "{}", joined.enlarged);
    // Several of them: the scene did not stand still.
    let why = join(&of(&[6, 7, 8]), 0.0).1.err().unwrap();
    assert!(why.contains("3 of its 9"), "{why}");
    // One of another place, or with nothing in it, is none of that.
    let mut refused = Vec::new();
    for (at, from) in [(4, Some(3)), (4, Some(5)), (7, Some(6)), (7, Some(8)), (4, Some(7)), (4, None), (7, None)] {
        let mut of = of(&[]);
        match from {
            Some(from) => of.pieces[at].picture = of.pieces[from].picture.clone(),
            None => of.pieces[at].picture.texels.fill(0),
        }
        let (fits, joined) = join(&of, 0.0);
        println!("{at} from {from:?}: {:?} {:?} {:?} {:.3} {:?}", fits[at].alike, fits[at].roughly, fits[at].off, fits[at].other, joined.as_ref().err());
        refused.push((at, from, joined.err()));
    }
    assert!(refused.iter().all(|r| r.2.as_ref().is_some_and(|why| why.contains("something else") || why.contains("from its place"))), "{refused:?}");
}
