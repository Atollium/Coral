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
