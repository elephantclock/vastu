use crate::Error;
use vastu_mesh::Look;

/// Artist-tuned golden_hour, midday, overcast and dusk lighting in linear RGB.
/// Fog density is inverse metres. Previews transmit `exp(-density * distance)`
/// with additional distant haze beyond 450 m in terrain scenes.
pub fn look_preset(name: &str) -> Result<Look, Error> {
    #[rustfmt::skip]
    let ([az, el], sun_color, sun_intensity, sky_color, fog_density, exposure) = match name {
        "golden_hour" => ([225., 15.], [1., 0.62, 0.32], 3.9, [0.91, 0.56, 0.31], 0.00016, 1.22),
        "midday" => ([165., 71.], [1., 1., 1.], 4.9, [0.22, 0.48, 0.98], 0.00007, 1.15),
        "overcast" => ([140., 44.], [0.96, 0.98, 1.], 0.58, [0.67, 0.69, 0.72], 0.00065, 2.65),
        "dusk" => ([275., 0.], [1., 0.42, 0.24], 0.7, [0.53, 0.19, 0.16], 0.00032, 2.75),
        _ => return Err(Error::Look(name.into())),
    };
    Ok(Look {
        sun_direction: sun_from_azimuth_elevation(az, el)?,
        sun_color,
        sun_intensity,
        sky_color,
        fog_density,
        exposure,
    })
}

/// Unit vector towards the sun. Azimuth runs clockwise from north (+Y), elevation from the horizon.
pub fn sun_from_azimuth_elevation(az_deg: f64, el_deg: f64) -> Result<[f64; 3], Error> {
    if !az_deg.is_finite() || !(-90.0..=90.).contains(&el_deg) {
        return Err(Error::Sun(
            "direction invalid. Use finite azimuth and elevation within ±90°.",
        ));
    }
    let (east, north) = vastu_math::sin_cos(az_deg.rem_euclid(360.).to_radians());
    let (up, horizontal) = vastu_math::sin_cos(el_deg.to_radians());
    Ok([east * horizontal, north * horizontal, up])
}

/// Clockwise azimuth and apparent elevation in degrees, following the
/// [NOAA Solar Calculator](https://gml.noaa.gov/grad/solcalc/calcdetails.html)
/// (Meeus, Astronomical Algorithms). Longitude and UTC offset are east-positive.
/// Use local Gregorian (year, month, day) and decimal hours including any DST offset.
pub fn sun_position(
    lat: f64,
    lon: f64,
    (year, month, day): (i32, u32, u32),
    local_time_hours: f64,
    utc_offset_hours: f64,
) -> Result<(f64, f64), Error> {
    if !(-90.0..=90.).contains(&lat) || !(-180.0..=180.).contains(&lon) {
        return Err(Error::Sun(
            "location invalid. Use latitude within ±90° and longitude within ±180°.",
        ));
    }
    if !(0.0..24.).contains(&local_time_hours) || !(-12.0..=14.).contains(&utc_offset_hours) {
        return Err(Error::Sun(
            "time invalid. Use [0,24) hours and UTC offset −12 to +14.",
        ));
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let feb = 28 + u32::from(leap);
    let days = [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=3000).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=days[month as usize - 1]).contains(&day)
    {
        return Err(Error::Sun(
            "date invalid. Use a Gregorian date in years 1–3000.",
        ));
    }
    let y = year - 1;
    let ordinal = days[..month as usize - 1].iter().sum::<u32>() + day;
    let utc = local_time_hours - utc_offset_hours;
    let since_j2000 = 365 * y + y / 4 - y / 100 + y / 400 + ordinal as i32 - 730120;
    let t = (f64::from(since_j2000) + utc / 24. - 0.5) / 36525.;
    let (decl, minutes) = solar_terms(t);
    let h = (15. * (utc - 12.) + lon + minutes / 4.).to_radians();
    let (s, c) = vastu_math::sin_cos(lat.to_radians());
    let (sin_h, cos_h) = vastu_math::sin_cos(h);
    let (sin_d, cos_d) = vastu_math::sin_cos(decl);
    let east = -sin_h * cos_d;
    let north = c * sin_d - s * cos_d * cos_h;
    let up = s * sin_d + c * cos_d * cos_h;
    let elevation = vastu_math::atan2(up, vastu_math::hypot(east, north)).to_degrees();
    Ok((
        vastu_math::atan2(east, north).to_degrees().rem_euclid(360.),
        elevation + refraction(elevation),
    ))
}

// Julian centuries from J2000 → declination in radians and equation of time in minutes.
fn solar_terms(t: f64) -> (f64, f64) {
    let l = (280.46646 + t * (36000.76983 + 0.0003032 * t))
        .rem_euclid(360.)
        .to_radians();
    let m = (357.52911 + t * (35999.05029 - 0.0001537 * t)).to_radians();
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let center = (1.914602 - t * (0.004817 + 0.000014 * t)) * vastu_math::sin(m)
        + (0.019993 - 0.000101 * t) * vastu_math::sin(2. * m)
        + 0.000289 * vastu_math::sin(3. * m);
    let omega = (125.04 - 1934.136 * t).to_radians();
    let lambda = l + (center - 0.00569 - 0.00478 * vastu_math::sin(omega)).to_radians();
    let seconds = 21.448 - t * (46.815 + t * (0.00059 - 0.001813 * t));
    let tilt = (23. + (26. + seconds / 60.) / 60. + 0.00256 * vastu_math::cos(omega)).to_radians();
    let y = vastu_math::tan(tilt / 2.).powi(2);
    let (sin_m, sin_2l) = (vastu_math::sin(m), vastu_math::sin(2. * l));
    let eq = y * sin_2l - 2. * e * sin_m + 4. * e * y * sin_m * vastu_math::cos(2. * l)
        - 0.5 * y * y * vastu_math::sin(4. * l)
        - 1.25 * e * e * vastu_math::sin(2. * m);
    (
        vastu_math::asin(vastu_math::sin(tilt) * vastu_math::sin(lambda)),
        4. * eq.to_degrees(),
    )
}

fn refraction(el: f64) -> f64 {
    let t = vastu_math::tan(el.to_radians());
    let arcsec = if el > 85. {
        0.
    } else if el > 5. {
        58.1 / t - 0.07 / t.powi(3) + 0.000086 / t.powi(5)
    } else if el > -0.575 {
        1735. + el * (-518.2 + el * (103.4 + el * (-12.79 + 0.711 * el)))
    } else {
        -20.772 / t
    };
    arcsec / 3600.
}
