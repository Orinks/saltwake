//! Small helpers for the lines the game speaks.

/// "a", "a and b", "a, b and c".
pub fn join_and(parts: &[String]) -> String {
    match parts.len() {
        0 => String::new(),
        1 => parts[0].clone(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    }
}

/// "1 metre", "3 metres".
pub fn count(n: i64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Where a bearing lies from a heading, as a clock face: "dead ahead",
/// "at 2 o'clock", "behind you". Both in degrees clockwise from north.
pub fn clock(heading: f32, bearing: f32) -> String {
    let rel = (bearing - heading).rem_euclid(360.0);
    let hour = ((rel / 30.0).round() as i32).rem_euclid(12);
    match hour {
        0 => "dead ahead".into(),
        6 => "behind you".into(),
        h => format!("at {h} o'clock"),
    }
}

/// A compass point for a bearing: "north", "south-east".
pub fn compass(bearing: f32) -> &'static str {
    const POINTS: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    POINTS[((bearing.rem_euclid(360.0) / 45.0).round() as usize) % 8]
}

static FEET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Says distances in feet from now on, or metres.
pub fn set_feet(on: bool) {
    FEET.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A distance in metres, said in the player's units and rounded to
/// something sayable: 4, 15, 40, 150 metres, or 10, 45, 130, 500 feet.
pub fn metres(d: f32) -> String {
    let d = d.max(0.0);
    if FEET.load(std::sync::atomic::Ordering::Relaxed) {
        let f = d * 3.28084;
        let r = if f < 30.0 {
            f.round()
        } else if f < 150.0 {
            (f / 5.0).round() * 5.0
        } else {
            (f / 10.0).round() * 10.0
        };
        return count(r as i64, "foot", "feet");
    }
    let r = if d < 10.0 {
        d.round()
    } else if d < 50.0 {
        (d / 5.0).round() * 5.0
    } else {
        (d / 10.0).round() * 10.0
    };
    count(r as i64, "metre", "metres")
}

/// "1st", "2nd", "3rd", "4th".
pub fn ordinal(n: i64) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, x) if x != 11 => "st",
        (2, x) if x != 12 => "nd",
        (3, x) if x != 13 => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// The phrase with its first letter raised: "mark 2" to "Mark 2".
pub fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Phrases read as separate sentences: each capitalised, each ending in a
/// full stop.
pub fn sentences(parts: &[String]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| hearken::text::end_sentence(&sentence(p)))
        .collect::<Vec<_>>()
        .join(" ")
}
