use hearken::visuals::Scene;
use hearken::Ctx;

use super::{Env, Play, Report};
use crate::run::Contest;
use crate::Saltwake;

pub struct Fishing;

impl Fishing {
    pub fn new(_contest: Contest, _env: &mut Env) -> Fishing {
        Fishing
    }
}

impl Play for Fishing {
    fn title(&self) -> String { "Fishing".into() }
    fn intro(&self) -> String { String::new() }
    fn controls(&self) -> String { String::new() }
    fn music(&self) -> &'static str { "music/buoy_dance" }
    fn begin(&mut self, _ctx: &mut Ctx<Saltwake>, _env: &mut Env) {}
    fn tick(&mut self, _ctx: &mut Ctx<Saltwake>, _env: &mut Env, _dt: f32) -> Option<Report> { Some(Report::new(true, "Done.")) }
    fn status(&self, _env: &Env) -> String { String::new() }
    fn compass(&self, _env: &Env) -> String { String::new() }
    fn sonar(&mut self, _ctx: &mut Ctx<Saltwake>, _env: &mut Env) {}
    fn end(&mut self, _ctx: &mut Ctx<Saltwake>) {}
    fn draw(&self, _env: &Env, _s: &mut Scene) {}
}
