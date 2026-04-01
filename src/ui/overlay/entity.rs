use std::time::Instant;

use egui::{Align2, Color32, FontId, Painter, Pos2, Stroke};

use crate::{
    cs2::entity::{
        EntityInfo, GrenadeInfo, inferno::InfernoInfo, molotov::MolotovInfo, smoke::SmokeInfo,
    },
    data::Data,
    math::world_to_screen,
    ui::{app::App, overlay::convex_hull, trail::Trail},
};

impl App {
    pub fn draw_entity(&self, painter: &Painter, entity: &EntityInfo, data: &Data) {
        match entity {
            EntityInfo::Weapon { weapon, position } => {
                if !self.config.hud.dropped_weapons {
                    return;
                }
                let Some(position) = world_to_screen(position, data) else {
                    return;
                };
                painter.text(
                    position,
                    Align2::CENTER_CENTER,
                    format!("{weapon}"),
                    FontId::proportional(self.config.hud.font_size),
                    self.config.hud.text_color,
                );
            }
            EntityInfo::Inferno(inferno) => self.inferno(painter, data, inferno),
            EntityInfo::Smoke(smoke) => self.smoke(painter, data, smoke),
            EntityInfo::Molotov(molotov) => self.molotov(painter, data, molotov),
            EntityInfo::Flashbang(info) => {
                self.draw_grenade(painter, data, info, self.config.hud.flash_trail_color)
            }
            EntityInfo::HeGrenade(info) => {
                self.draw_grenade(painter, data, info, self.config.hud.he_trail_color)
            }
            EntityInfo::Decoy(info) => {
                self.draw_grenade(painter, data, info, self.config.hud.decoy_trail_color)
            }
        };
    }

    fn draw_grenade(
        &self,
        painter: &Painter,
        data: &Data,
        info: &GrenadeInfo,
        trail_color: Color32,
    ) {
        if !self.config.hud.grenade_trails {
            return;
        }
        let Some(position) = world_to_screen(&info.position, data) else {
            return;
        };
        self.text(painter, info.name, position, Align2::CENTER_CENTER, None);

        if !self.config.hud.grenade_trails {
            return;
        }

        let stroke = Stroke::new(self.config.hud.line_width, trail_color);
        let Some(trail) = self.trails.get(&info.entity) else {
            return;
        };
        for window in trail.trail.windows(2) {
            if let [v1, v2] = window {
                use crate::math::world_to_screen;

                let Some(v1) = world_to_screen(v1, data) else {
                    continue;
                };
                let Some(v2) = world_to_screen(v2, data) else {
                    continue;
                };
                painter.line_segment([v1, v2], stroke);
            }
        }

        // Draw grenade landing position prediction
        if let Some(landing_pos) = info.landing_position {
            if let Some(screen_pos) = world_to_screen(&landing_pos, data) {
                // Draw a circle at the landing position
                painter.circle_filled(screen_pos, 5.0, trail_color);
                painter.circle_stroke(screen_pos, 5.0, Stroke::new(1.0, Color32::WHITE));

                // Draw a crosshair
                let cross_size = 8.0;
                painter.line_segment(
                    [
                        egui::pos2(screen_pos.x - cross_size, screen_pos.y),
                        egui::pos2(screen_pos.x + cross_size, screen_pos.y),
                    ],
                    Stroke::new(1.0, trail_color),
                );
                painter.line_segment(
                    [
                        egui::pos2(screen_pos.x, screen_pos.y - cross_size),
                        egui::pos2(screen_pos.x, screen_pos.y + cross_size),
                    ],
                    Stroke::new(1.0, trail_color),
                );
            }
        }
    }

    fn inferno(&self, painter: &Painter, data: &Data, inferno: &InfernoInfo) {
        use egui::Shape;

        if !self.config.hud.grenade_trails {
            return;
        }
        let hull: Vec<Pos2> = convex_hull(&inferno.hull)
            .iter()
            .filter_map(|p| {
                use crate::math::world_to_screen;

                let p = p + (p - inferno.position).clamp_length(60.0, 60.0);
                world_to_screen(&p, data)
            })
            .collect();
        if hull.len() < 3 {
            return;
        }

        let shape = Shape::convex_polygon(
            hull,
            Color32::from_rgba_unmultiplied(255, 0, 0, 127),
            Stroke::NONE,
        );
        painter.add(shape);

        self.draw_grenade(painter, data, &inferno.grenade(), Color32::TRANSPARENT);
    }

    fn smoke(&self, painter: &Painter, data: &Data, smoke: &SmokeInfo) {
        if !self.config.hud.grenade_trails {
            return;
        }
        self.draw_grenade(
            painter,
            data,
            &smoke.grenade(),
            self.config.hud.smoke_trail_color,
        );
    }

    fn molotov(&self, painter: &Painter, data: &Data, molotov: &MolotovInfo) {
        if !self.config.hud.grenade_trails {
            return;
        }
        if molotov.is_incendiary {
            self.draw_grenade(
                painter,
                data,
                &molotov.grenade(),
                self.config.hud.incendiary_trail_color,
            );
        } else {
            self.draw_grenade(
                painter,
                data,
                &molotov.grenade(),
                self.config.hud.molotov_trail_color,
            );
        }
    }

    pub fn update_trails(&mut self) {
        let data = self.data.lock();
        for entity in &data.entities {
            let (entity, position) = match entity {
                EntityInfo::Inferno(info) => (info.entity, info.position),
                EntityInfo::Smoke(info) => (info.entity, info.position),
                EntityInfo::Molotov(info) => (info.entity, info.position),
                EntityInfo::Flashbang(info) | EntityInfo::HeGrenade(info) => {
                    (info.entity, info.position)
                }
                _ => continue,
            };
            if let Some(trail) = self.trails.get_mut(&entity) {
                if (position - trail.trail.last().unwrap()).length() < 1.0 {
                    continue;
                }
                trail.trail.push(position);
                trail.last_update = Instant::now();
            } else {
                self.trails.insert(
                    entity,
                    Trail {
                        trail: vec![position],
                        last_update: Instant::now(),
                    },
                );
            }
        }

        let now = Instant::now();
        self.trails
            .retain(|_k, trail| now.duration_since(trail.last_update) < Trail::MAX_AGE);
    }
}
