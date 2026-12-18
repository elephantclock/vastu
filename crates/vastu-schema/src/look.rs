use crate::{Look, SceneModel, Sun};
use vastu_core::{CHOICE, Code};

pub(crate) const LOOK: Code = Code {
    code: "E-MAT-002",
    title: "Invalid lighting",
    explanation: "A preset, date or solar coordinate cannot be resolved.",
    example: "preset = 'noon'",
    fix_hint: "Use golden_hour, midday, overcast or dusk, valid angles, or a date and time with world.origin.",
};

const PRESETS: [&str; 4] = ["golden_hour", "midday", "overcast", "dusk"];

/// Lighting configuration shared by schema validation and the build backend.
#[derive(Debug, PartialEq)]
pub enum SolarInput {
    /// Use the preset's default direction.
    Preset,
    /// Clockwise azimuth from north and elevation above the horizon, in degrees.
    Angles(f64, f64),
    /// Compute direction from a location and local Gregorian date and time.
    Date {
        /// Latitude in degrees.
        lat: f64,
        /// Longitude in degrees.
        lon: f64,
        /// Year, month and day.
        date: (i32, u32, u32),
        /// Decimal hours since midnight.
        hours: f64,
        /// Hours east of UTC.
        utc_offset: f64,
    },
}

/// Invalid lighting combination or value.
#[derive(Clone, Copy, Debug, thiserror::Error)]
pub enum LookError {
    /// Conflicting or incomplete alternatives.
    #[error("choose a preset, sun, both sun angles, or a date and time")]
    Choice,
    /// Invalid value within the chosen alternative.
    #[error("{0}")]
    Value(&'static str),
}

impl LookError {
    /// Stable diagnostic and fix hint.
    pub fn code(&self) -> Code {
        match self {
            Self::Choice => CHOICE,
            Self::Value(_) => LOOK,
        }
    }
}

/// Resolve the preset and validate the solar input without constructing a scene.
pub fn solar_input(model: &SceneModel) -> Result<(&str, SolarInput), LookError> {
    let look = model.look.as_ref();
    let preset = look
        .and_then(|l| match &l.sun {
            Some(Sun::Preset(p)) => Some(p),
            _ => l.preset.as_ref(),
        })
        .or(model.world.look.as_ref())
        .map_or("golden_hour", String::as_str);
    let Some(l) = look else {
        return checked_preset(preset, SolarInput::Preset);
    };
    let angles = l.sun_azimuth.zip(l.sun_elevation);
    if l.sun_azimuth.is_some() != l.sun_elevation.is_some()
        || l.date.is_some() != l.time.is_some()
        || (angles.is_some() && (l.sun.is_some() || l.preset.is_some() || l.date.is_some()))
        || (l.sun.is_some() && (l.preset.is_some() || l.date.is_some()))
    {
        return Err(LookError::Choice);
    }
    if l.exposure
        .is_some_and(|v| !(v as f32).is_finite() || v as f32 <= 0.)
    {
        return Err(LookError::Value("use a positive finite exposure"));
    }
    if l.utc_offset_hours.is_some_and(|v| !v.is_finite()) {
        return Err(LookError::Value("use a finite UTC offset in hours"));
    }
    let input = match (&l.sun, angles, &l.date) {
        (Some(Sun::Angles(a)), _, _) => checked_angles(a.azimuth, a.elevation)?,
        (_, Some((az, el)), _) => checked_angles(az, el)?,
        (_, _, Some(date)) => date_input(model, l, date)?,
        _ => SolarInput::Preset,
    };
    checked_preset(preset, input)
}

fn checked_preset(preset: &str, input: SolarInput) -> Result<(&str, SolarInput), LookError> {
    if !PRESETS.contains(&preset) {
        return Err(LookError::Value(
            "unknown preset; use golden_hour, midday, overcast or dusk",
        ));
    }
    Ok((preset, input))
}

fn checked_angles(az: f64, el: f64) -> Result<SolarInput, LookError> {
    if !az.is_finite() || !(-90. ..=90.).contains(&el) {
        return Err(LookError::Value(
            "use finite azimuth and elevation within ±90°",
        ));
    }
    Ok(SolarInput::Angles(az, el))
}

fn date_input(model: &SceneModel, l: &Look, date: &str) -> Result<SolarInput, LookError> {
    let origin = model
        .world
        .origin
        .as_ref()
        .ok_or(LookError::Value("date and time require world.origin"))?;
    if !(-90. ..=90.).contains(&origin.lat) || !(-180. ..=180.).contains(&origin.lon) {
        return Err(LookError::Value(
            "use latitude within ±90° and longitude within ±180°",
        ));
    }
    let invalid = LookError::Value("use a Gregorian date (YYYY-MM-DD) in years 1–3000");
    let mut fields = date.split('-');
    let year: i32 = fields.next().and_then(|s| s.parse().ok()).ok_or(invalid)?;
    let month: usize = fields.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let day: u32 = fields.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    // Gregorian leap-year rule, ISO 8601-1.
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        0,
        31,
        28 + u32::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if fields.next().is_some()
        || !(1..=3000).contains(&year)
        || !(1..=days.get(month).copied().unwrap_or(0)).contains(&day)
    {
        return Err(invalid);
    }

    let time_invalid = LookError::Value("use HH:MM in 00:00–23:59 and a UTC offset of −12 to +14");
    let (hour, minute) = l
        .time
        .as_deref()
        .and_then(|s| s.split_once(':'))
        .ok_or(time_invalid)?;
    let hour: u32 = hour.parse().map_err(|_| time_invalid)?;
    let minute: u32 = minute.parse().map_err(|_| time_invalid)?;
    let utc_offset = l.utc_offset_hours.unwrap_or_default();
    if hour >= 24 || minute >= 60 || !(-12. ..=14.).contains(&utc_offset) {
        return Err(time_invalid);
    }
    Ok(SolarInput::Date {
        lat: origin.lat,
        lon: origin.lon,
        date: (year, month as u32, day),
        hours: f64::from(hour) + f64::from(minute) / 60.,
        utc_offset,
    })
}
