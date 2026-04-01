use egui::{Color32, Painter, Stroke};
use glam::Vec3;

use crate::{
    cs2::features::grenade_pred::GrenadeTrajectory,
    data::Data,
    math::world_to_screen,
    ui::app::App,
};

impl App {
    /// Draw a predicted grenade trajectory
    pub fn draw_grenade_prediction(
        &self,
        painter: &Painter,
        trajectory: &GrenadeTrajectory,
        data: &Data,
        color: Color32,
        thickness: f32,
    ) {
        // Draw the path line
        let stroke = Stroke::new(thickness, color);
        
        for window in trajectory.path.windows(2) {
            if let [pos1, pos2] = window {
                let Some(screen_pos1) = world_to_screen(pos1, data) else {
                    continue;
                };
                let Some(screen_pos2) = world_to_screen(pos2, data) else {
                    continue;
                };
                painter.line_segment([screen_pos1, screen_pos2], stroke);
            }
        }

        // Draw a circle at the landing position
        if let Some(landing_pos_screen) = world_to_screen(&trajectory.landing_position, data) {
            let radius = 6.0;
            painter.circle_filled(landing_pos_screen, radius, color);
            painter.circle_stroke(landing_pos_screen, radius, Stroke::new(1.0, Color32::WHITE));
        }

        // Draw crosshair at landing position
        if let Some(landing_pos_screen) = world_to_screen(&trajectory.landing_position, data) {
            let cross_size = 8.0;
            painter.line_segment(
                [
                    egui::pos2(landing_pos_screen.x - cross_size, landing_pos_screen.y),
                    egui::pos2(landing_pos_screen.x + cross_size, landing_pos_screen.y),
                ],
                Stroke::new(1.0, color),
            );
            painter.line_segment(
                [
                    egui::pos2(landing_pos_screen.x, landing_pos_screen.y - cross_size),
                    egui::pos2(landing_pos_screen.x, landing_pos_screen.y + cross_size),
                ],
                Stroke::new(1.0, color),
            );
        }
    }

    /// Draw multiple grenade trajectories (for batch prediction visualization)
    pub fn draw_grenade_predictions(
        &self,
        painter: &Painter,
        trajectories: &[(GrenadeTrajectory, Color32)],
        data: &Data,
        thickness: f32,
    ) {
        for (trajectory, color) in trajectories {
            self.draw_grenade_prediction(painter, trajectory, data, *color, thickness);
        }
    }

    /// Simplified trajectory drawing - just the landing position
    pub fn draw_grenade_landing_point(
        &self,
        painter: &Painter,
        landing_pos: Vec3,
        data: &Data,
        color: Color32,
    ) {
        if let Some(screen_pos) = world_to_screen(&landing_pos, data) {
            let radius = 4.0;
            painter.circle_filled(screen_pos, radius, color);
            painter.circle_stroke(screen_pos, radius, Stroke::new(1.0, Color32::WHITE));
        }
    }
}
