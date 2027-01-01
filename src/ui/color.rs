fn f(t: f64) -> f64 {
    if t > 216.0 / 24389.0 {
        t.cbrt()
    } else {
        t * (841.0 / 108.0) + 4.0 / 29.0
    }
}

fn g(u: f64) -> f64 {
    if u > 6.0 / 29.0 {
        u * u * u
    } else {
        (u - 4.0 / 29.0) * (108.0 / 841.0)
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn linear_to_lab([r, gr, b]: [f64; 3]) -> [f64; 3] {
    let l = f(0.4250511451 * r + 0.5237604429 * gr + 0.0511884120 * b);
    let y = f(0.2126390059 * r + 0.7151686788 * gr + 0.0721923154 * b);
    let s = f(0.0715536254 * r + 0.2665478040 * gr + 0.6618985705 * b);
    let p = 3.935 * (l - y) - 0.6056 * (y - s);
    let q = 0.2014 * (l - y) + 1.881 * (y - s);
    let k = 1.3 / (1.0 + 1.5 * p.hypot(q));
    [1.16 * y - 0.16, p * k, q * k]
}

fn lab_to_linear([big_l, a, b]: [f64; 3]) -> [f64; 3] {
    let k = 1.0 / (1.3 - 1.5 * a.hypot(b)).max(0.1);
    let (a, b) = (a * k, b * k);
    let h = (big_l + 0.16) / 1.16;
    let y = g(h);
    let l = g(h + 0.2500098741 * a + 0.0804922806 * b);
    let s = g(h + 0.0267687340 * a - 0.5230137452 * b);
    [
        3.7132950976 * l - 2.7231328360 * y + 0.0098377385 * s,
        -1.1086074284 * l + 2.2705141366 * y - 0.1619067083 * s,
        0.0450176967 * l - 0.6199598375 * y + 1.5749421408 * s,
    ]
}

fn encode(v: f64) -> u32 {
    let v = v.clamp(0.0, 1.0);
    let v = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0).round() as u32
}

pub fn oklch(l: f64, c: f64, h: f64) -> u32 {
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let long = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let medium = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let short = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let red = 4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short;
    let green = -1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short;
    let blue = -0.0041960863 * long - 0.7034186147 * medium + 1.7076147010 * short;
    0xff00_0000 | encode(red) << 16 | encode(green) << 8 | encode(blue)
}

pub fn lch(l: f64, c: f64, h: f64) -> u32 {
    let (sin, cos) = h.to_radians().sin_cos();
    let at = |c: f64| lab_to_linear([l, c * cos, c * sin]);
    let fits = |rgb: [f64; 3]| rgb.iter().all(|v| (-0.0001..=1.0001).contains(v));

    let mut rgb = at(c);
    if !fits(rgb) {
        let (mut low, mut high) = (0.0, c);
        for _ in 0..24 {
            let mid = (low + high) / 2.0;
            if fits(at(mid)) {
                low = mid
            } else {
                high = mid
            }
        }
        rgb = at(low);
    }
    0xff00_0000 | encode(rgb[0]) << 16 | encode(rgb[1]) << 8 | encode(rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFERENCE: [([f64; 3], [f64; 3]); 6] = [
        ([1.0, 1.0, 1.0], [1.0, 0.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.53237116, 0.33574494, 0.25053368]),
        ([0.0, 1.0, 0.0], [0.87735519, -0.32239293, 0.29328067]),
        ([0.0, 0.0, 1.0], [0.32300873, 0.05535455, -0.48770980]),
        ([0.2, 0.4, 0.8], [0.68485978, -0.04450924, -0.24639065]),
        (
            [0.001, 0.002, 0.003],
            [0.01679728, -0.00473494, -0.01414369],
        ),
    ];

    #[test]
    fn matches_original_in_both_directions() {
        for (rgb, lab) in REFERENCE {
            for (got, want) in linear_to_lab(rgb).iter().zip(lab) {
                assert!((got - want).abs() < 1e-6, "{got} != {want}");
            }
            for (got, want) in lab_to_linear(lab).iter().zip(rgb) {
                assert!((got - want).abs() < 1e-5, "{got} != {want}");
            }
        }
    }

    #[test]
    fn impossible_chroma_stays_on_screen() {
        assert_eq!(lch(0.0, 1.0, 90.0), 0xff000000);
        assert_eq!(lch(1.0, 1.0, 90.0), 0xffffffff);
    }
}
