//! The boat under you: how each vessel handles, the helm that steers it,
//! its engine's voice, and the sums every water contest shares.
//!
//! The sea is flat metres: x east, y north. Headings and bearings are
//! degrees clockwise from north, as the listener's facing is, so a sound
//! dead ahead is centred and one behind is muffled.

use hearken::synth::fundsp::prelude32::*;
use hearken::synth::Params;
use hearken::visuals::{Color, Scene};
use hearken::{Bus, Ctx, Sound, Vec3};

use crate::{Control, Saltwake};

use super::Env;

/// How a vessel sails.
#[derive(Clone, Copy, Debug)]
pub struct Handling {
    /// Metres a second at full throttle.
    pub top_speed: f32,
    /// Metres a second gained each second.
    pub accel: f32,
    /// Degrees a second at full rudder and speed.
    pub turn_rate: f32,
    /// How far off the wave's line the bow can be and still ride it.
    pub wave_angle: f32,
    /// Swimmers aboard at once.
    pub seats: u32,
    /// Jump points multiply by this.
    pub jump: f32,
    /// Broadside waves do half damage.
    pub broad_beam: bool,
    /// Gains speed close behind a rival.
    pub drafts: bool,
    /// Calls the nearest danger in storms and fog.
    pub lantern: bool,
    /// A dive haul costs no breath or speed; sonar reaches twice as far.
    pub winch: bool,
}

impl Handling {
    pub fn of(vessel: &str) -> Handling {
        let base = Handling {
            top_speed: 11.0,
            accel: 3.5,
            turn_rate: 60.0,
            wave_angle: 35.0,
            seats: 2,
            jump: 1.0,
            broad_beam: false,
            drafts: false,
            lantern: false,
            winch: false,
        };
        match vessel {
            "wavecutter" => Handling {
                top_speed: 14.0,
                accel: 6.0,
                turn_rate: 85.0,
                wave_angle: 25.0,
                seats: 1,
                jump: 2.0,
                ..base
            },
            "pelican" => Handling {
                top_speed: 9.5,
                accel: 2.5,
                turn_rate: 48.0,
                wave_angle: 55.0,
                seats: 4,
                jump: 0.7,
                broad_beam: true,
                ..base
            },
            "dredger" => Handling {
                top_speed: 9.0,
                accel: 2.8,
                turn_rate: 50.0,
                wave_angle: 40.0,
                winch: true,
                ..base
            },
            "swift" => Handling {
                top_speed: 16.0,
                accel: 5.0,
                turn_rate: 65.0,
                wave_angle: 30.0,
                drafts: true,
                ..base
            },
            "lantern_jane" => Handling {
                top_speed: 13.0,
                accel: 4.5,
                turn_rate: 65.0,
                wave_angle: 45.0,
                seats: 3,
                lantern: true,
                ..base
            },
            _ => base,
        }
    }
}

pub type P = (f32, f32);

pub fn dist(a: P, b: P) -> f32 {
    ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
}

/// The bearing from `a` to `b`.
pub fn bearing(a: P, b: P) -> f32 {
    (b.0 - a.0).atan2(b.1 - a.1).to_degrees().rem_euclid(360.0)
}

/// The signed turn from heading `h` to bearing `b`, -180 to 180.
pub fn turn_to(h: f32, b: f32) -> f32 {
    (b - h + 540.0).rem_euclid(360.0) - 180.0
}

pub fn ahead(h: f32) -> P {
    let r = h.to_radians();
    (r.sin(), r.cos())
}

pub fn at(p: P) -> Vec3 {
    Vec3::new(p.0, p.1, 0.0)
}

/// "at 2 o'clock, 40 metres".
pub fn where_is(from: P, heading: f32, to: P) -> String {
    format!(
        "{}, {}",
        crate::words::clock(heading, bearing(from, to)),
        crate::words::metres(dist(from, to))
    )
}

/// An outboard's hum whose pitch and wash follow `rpm`, 0 to 1.
pub fn engine(p: &Params) -> Box<dyn AudioUnit> {
    let rpm = var(&p.get("rpm"));
    let tone = (rpm.clone() * 120.0 + 45.0) >> saw() >> (lowpass_hz(650.0, 0.7) * 0.16);
    let wash = (noise() >> lowpass_hz(900.0, 0.5)) * (rpm * 0.10 + 0.01);
    Box::new(tone + wash)
}

/// A rival's engine: higher and harder than yours, so the two never blur.
pub fn rival_engine(p: &Params) -> Box<dyn AudioUnit> {
    let rpm = var(&p.get("rpm"));
    let tone = (rpm.clone() * 160.0 + 70.0) >> square() >> (lowpass_hz(1100.0, 0.9) * 0.10);
    let wash = (noise() >> lowpass_hz(1400.0, 0.5)) * (rpm * 0.05);
    Box::new(tone + wash)
}

/// The boat under you: where it is, which way it points, how fast it goes,
/// and what the helm is set to.
pub struct Helm {
    pub pos: P,
    pub heading: f32,
    pub speed: f32,
    /// 0 to 1.
    pub throttle: f32,
    /// -1 hard left to 1 hard right.
    pub rudder: f32,
    /// Seconds of boost left.
    pub boost: f32,
    /// A push from the water itself, metres a second.
    pub drift: P,
    /// Extra speed from drafting, 0 to 0.15.
    pub draft: f32,
    /// Speed is held at no more than this share of the top: a swimmer on
    /// a line, a winch hauling.
    pub cap: f32,
    engine: Sound,
    last_throttle_step: i32,
}

impl Helm {
    pub fn new(pos: P, heading: f32) -> Helm {
        Helm {
            pos,
            heading,
            speed: 0.0,
            throttle: 0.0,
            rudder: 0.0,
            boost: 0.0,
            drift: (0.0, 0.0),
            draft: 0.0,
            cap: 1.0,
            engine: Sound::NONE,
            last_throttle_step: 0,
        }
    }

    pub fn start(&mut self, ctx: &mut Ctx<Saltwake>) {
        self.engine = ctx
            .audio
            .start_voice(engine, &[("rpm", 0.0)], None, Bus::EFFECTS);
        self.listen(ctx);
    }

    pub fn stop(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.stop(self.engine, 400);
        self.engine = Sound::NONE;
    }

    pub fn top(&self, env: &Env) -> f32 {
        env.handling.top_speed * (1.0 + env.skill("race_speed") * 0.6)
    }

    /// Reads the held controls into the rudder and throttle. Throttle moves
    /// in quarter steps, each with a tick, so its setting can be heard.
    pub fn controls(&mut self, ctx: &mut Ctx<Saltwake>, env: &Env, dt: f32) {
        let left = ctx.action_held(Control::Left);
        let right = ctx.action_held(Control::Right);
        let rate = 3.5 * dt;
        if left && !right {
            self.rudder = (self.rudder - rate).max(-1.0);
        } else if right && !left {
            self.rudder = (self.rudder + rate).min(1.0);
        } else if env.centre_rudder {
            self.rudder -= self.rudder.signum() * (rate * 1.5).min(self.rudder.abs());
        }
        let up = ctx.action_held(Control::Up);
        let down = ctx.action_held(Control::Down);
        if up && !down {
            self.throttle = (self.throttle + 0.7 * dt).min(1.0);
        } else if down && !up {
            self.throttle = (self.throttle - 0.9 * dt).max(0.0);
        }
        let step = (self.throttle * 4.0 + 0.01).floor() as i32;
        if step != self.last_throttle_step {
            let pitch = 0.8 + step as f32 * 0.15;
            ctx.audio.start_with(
                "sfx/tick",
                Bus::UI,
                hearken::audio::Start {
                    pitch,
                    volume: 0.5,
                    ..hearken::audio::Start::ONCE
                },
            );
            self.last_throttle_step = step;
        }
    }

    /// Moves the boat a frame on.
    pub fn step(&mut self, env: &Env, dt: f32) {
        let top = self.top(env);
        let mut target = self.throttle * top * (1.0 + self.draft);
        if self.boost > 0.0 {
            target = target.max(top) * 1.35;
            self.boost -= dt;
        }
        target = target.min(top * 1.4 * self.cap.max(0.05));
        let accel = env.handling.accel * if target < self.speed { 1.6 } else { 1.0 };
        if self.speed < target {
            self.speed = (self.speed + accel * dt).min(target);
        } else {
            self.speed = (self.speed - accel * dt).max(target);
        }
        let grip = 0.35 + 0.65 * (self.speed / top).min(1.0);
        self.heading =
            (self.heading + self.rudder * env.handling.turn_rate * grip * dt).rem_euclid(360.0);
        let d = ahead(self.heading);
        self.pos.0 += (d.0 * self.speed + self.drift.0) * dt;
        self.pos.1 += (d.1 * self.speed + self.drift.1) * dt;
    }

    /// Puts the listener on the boat and the engine's pitch on its speed.
    pub fn listen(&mut self, ctx: &mut Ctx<Saltwake>) {
        ctx.audio.set_listener(at(self.pos), self.heading);
        let rpm = (self.speed / 14.0).clamp(0.0, 1.3) * 0.8 + self.throttle * 0.2;
        ctx.audio.set_voice_param(self.engine, "rpm", rpm);
    }

    /// Slows the boat hard, as a collision does.
    pub fn knock(&mut self, keep: f32) {
        self.speed *= keep;
    }

    pub fn knots(&self) -> i32 {
        (self.speed * 1.94).round() as i32
    }

    pub fn line(&self) -> String {
        format!(
            "Heading {} degrees, {}. {} knots, throttle {} percent.",
            self.heading.round() as i32 % 360,
            crate::words::compass(self.heading),
            self.knots(),
            (self.throttle * 100.0).round() as i32
        )
    }
}

/// Fits world metres into the 1000 by 600 drawing area, north up.
pub struct View {
    min: P,
    scale: f32,
    off: P,
}

impl View {
    pub fn fit(points: &[P], margin: f32) -> View {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in points {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        if x0 > x1 {
            (x0, y0, x1, y1) = (-50.0, -50.0, 50.0, 50.0);
        }
        x0 -= margin;
        y0 -= margin;
        x1 += margin;
        y1 += margin;
        let scale = (1000.0 / (x1 - x0).max(1.0)).min(600.0 / (y1 - y0).max(1.0));
        let off = (
            (1000.0 - (x1 - x0) * scale) / 2.0,
            (600.0 - (y1 - y0) * scale) / 2.0,
        );
        View {
            min: (x0, y1),
            scale,
            off,
        }
    }

    /// A view of `radius` metres around `centre`.
    pub fn around(centre: P, radius: f32) -> View {
        View::fit(
            &[
                (centre.0 - radius, centre.1 - radius),
                (centre.0 + radius, centre.1 + radius),
            ],
            0.0,
        )
    }

    pub fn pt(&self, p: P) -> (f32, f32) {
        (
            self.off.0 + (p.0 - self.min.0) * self.scale,
            self.off.1 + (self.min.1 - p.1) * self.scale,
        )
    }

    pub fn len(&self, m: f32) -> f32 {
        m * self.scale
    }

    pub fn dot(&self, s: &mut Scene, p: P, r_px: f32, c: Color) {
        let (x, y) = self.pt(p);
        s.circle(x, y, r_px, c);
    }

    pub fn tag(&self, s: &mut Scene, p: P, text: &str, c: Color) {
        let (x, y) = self.pt(p);
        s.label(x + 10.0, y - 10.0, text, c);
    }

    /// A boat: a dot with a stroke along its heading.
    pub fn boat(&self, s: &mut Scene, p: P, heading: f32, c: Color) {
        let (x, y) = self.pt(p);
        let d = ahead(heading);
        s.circle(x, y, 9.0, c);
        s.line((x, y), (x + d.0 * 22.0, y - d.1 * 22.0), 4.0, c);
    }
}

pub const SEA: Color = [18, 52, 78];
pub const YOU: Color = [255, 255, 255];
pub const MARK: Color = hearken::visuals::GOLD;
pub const RIVAL: Color = hearken::visuals::RED;
pub const GOOD: Color = hearken::visuals::TEAL;
pub const ROCK: Color = [150, 130, 110];

/// The sea itself, behind everything.
pub fn backdrop(s: &mut Scene) {
    s.rect(0.0, 0.0, 1000.0, 600.0, SEA);
}

/// The next move at the helm to make for `to`, named `name`: which way to
/// turn, how far it is, and the throttle if it is low. Key names are left
/// as `{Left}`-style tokens for [`crate::keys`].
pub fn steer_to(helm: &Helm, to: P, name: &str) -> String {
    let turn = turn_to(helm.heading, bearing(helm.pos, to));
    let far = crate::words::metres(dist(helm.pos, to));
    let name = crate::words::sentence(name);
    let mut out = if turn.abs() < 15.0 {
        format!("{name} is dead ahead, {far}.")
    } else if turn.abs() > 150.0 {
        format!("{name} is behind you, {far}. Hold {{Left}} or {{Right}} to come round.")
    } else {
        let side = if turn < 0.0 { "{Left}" } else { "{Right}" };
        format!(
            "{name} is {}, {far}. Hold {side} until it is dead ahead.",
            crate::words::clock(helm.heading, bearing(helm.pos, to))
        )
    };
    if helm.throttle < 0.5 && dist(helm.pos, to) > 30.0 {
        out.push_str(" Hold {Up} for more throttle.");
    }
    out
}
