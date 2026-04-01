use glam::Vec3;
use crate::parser::bvh::Bvh;

const GRAVITY: f32 = 800.0; 
const TIME_STEP: f32 = 1.0 / 64.0; 
const MAX_SIMULATION_TIME: f32 = 10.0; 
const MIN_VELOCITY_THRESHOLD: f32 = 20.0; 
const BOUNCE_RESTITUTION: f32 = 0.45;
const SURFACE_FRICTION: f32 = 0.55;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrenadeType {
    Flashbang,
    HeGrenade,
    Smoke,
    Molotov,
    Incendiary,
    Decoy,
}

impl GrenadeType {
    pub fn air_drag_per_second(&self) -> f32 {
        match self {
            GrenadeType::Flashbang => 0.02,
            GrenadeType::HeGrenade => 0.02,
            GrenadeType::Smoke => 0.025,
            GrenadeType::Molotov => 0.025,
            GrenadeType::Incendiary => 0.025,
            GrenadeType::Decoy => 0.02,
        }
    }

    pub fn radius(&self) -> f32 {
        4.0 
    }
}

#[derive(Debug, Clone)]
pub struct GrenadeTrajectory {
    pub path: Vec<Vec3>,
    pub landing_position: Vec3,
    pub landing_time: f32,
    pub final_velocity: Vec3,
    pub bounced: bool,
}

impl GrenadeTrajectory {
    pub fn new() -> Self {
        Self {
            path: Vec::with_capacity(1024),
            landing_position: Vec3::ZERO,
            landing_time: 0.0,
            final_velocity: Vec3::ZERO,
            bounced: false,
        }
    }
}


pub fn predict_grenade_path(
    start_pos: Vec3,
    initial_velocity: Vec3,
    grenade_type: GrenadeType,
    bvh: &Bvh,
) -> GrenadeTrajectory {
    let mut trajectory = GrenadeTrajectory::new();
    trajectory.path.push(start_pos);

    let mut position = start_pos;
    let mut velocity = initial_velocity;
    let mut time = 0.0;
    let air_drag_per_second = grenade_type.air_drag_per_second();
    let radius = grenade_type.radius();
    let mut stable_ground_ticks = 0u32;

    while time < MAX_SIMULATION_TIME {
        let gravity_delta = Vec3::new(0.0, 0.0, -GRAVITY * TIME_STEP);
        velocity += gravity_delta;

        let drag = (1.0 - air_drag_per_second * TIME_STEP).clamp(0.0, 1.0);
        velocity *= drag;

        let next_position = position + velocity * TIME_STEP;

        if let Some(collision) = detect_collision(position, next_position, velocity, radius, bvh) {
            position = collision.position;

            let reflected_velocity = reflect_velocity(velocity, collision.normal);
            let normal_component = collision.normal * reflected_velocity.dot(collision.normal);
            let tangent_component = reflected_velocity - normal_component;
            velocity = tangent_component * SURFACE_FRICTION + normal_component * BOUNCE_RESTITUTION;

            trajectory.bounced = true;

            let horizontal_speed = Vec3::new(velocity.x, velocity.y, 0.0).length();
            if collision.normal.z > 0.7 {
                if horizontal_speed < MIN_VELOCITY_THRESHOLD && velocity.z.abs() < 40.0 {
                    stable_ground_ticks += 1;
                } else {
                    stable_ground_ticks = 0;
                }
            }

            if stable_ground_ticks >= 2 {
                trajectory.landing_position = position;
                trajectory.landing_time = time;
                trajectory.final_velocity = velocity;
                break;
            }
        } else {
            position = next_position;
            stable_ground_ticks = 0;
        }

        trajectory.path.push(position);
        time += TIME_STEP;

        if velocity.length() < MIN_VELOCITY_THRESHOLD {
            trajectory.landing_position = position;
            trajectory.landing_time = time;
            trajectory.final_velocity = velocity;
            break;
        }
    }

    if time >= MAX_SIMULATION_TIME {
        trajectory.landing_position = position;
        trajectory.landing_time = time;
        trajectory.final_velocity = velocity;
    }

    trajectory
}

pub fn predict_grenade_path_fast(
    start_pos: Vec3,
    initial_velocity: Vec3,
    grenade_type: GrenadeType,
    bvh: &Bvh,
) -> Vec3 {
    let trajectory = predict_grenade_path(start_pos, initial_velocity, grenade_type, bvh);
    trajectory.landing_position
}

#[derive(Debug, Clone)]
struct CollisionInfo {
    position: Vec3,
    normal: Vec3,
}

fn detect_collision(from: Vec3, to: Vec3, velocity: Vec3, radius: f32, bvh: &Bvh) -> Option<CollisionInfo> {
    let direction = to - from;
    let distance = direction.length();

    if distance < f32::EPSILON {
        return None;
    }

    let hits = bvh.trace_bullet_path(from, to);

    if hits.is_empty() {
        return None;
    }

    let hit = &hits[0];

    let horizontal_dir = Vec3::new(direction.x, direction.y, 0.0).normalize_or_zero();
    let normal = if direction.z < -0.5 {
        Vec3::new(0.0, 0.0, 1.0)
    } else if direction.z > 0.5 {
        Vec3::new(0.0, 0.0, -1.0)
    } else if horizontal_dir.length_squared() > 0.0 {
        -horizontal_dir
    } else if velocity.z < 0.0 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(0.0, 0.0, -1.0)
    };

    Some(CollisionInfo {
        position: hit.position + normal * radius.max(1.0),
        normal,
    })
}

fn reflect_velocity(velocity: Vec3, normal: Vec3) -> Vec3 {
    velocity - 2.0 * velocity.dot(normal) * normal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_grenade_type_friction() {
        assert!(GrenadeType::Flashbang.air_drag_per_second() > 0.0);
        assert!(GrenadeType::Flashbang.air_drag_per_second() < 1.0);
    }

    #[test]
    fn test_reflect_velocity() {
        let velocity = Vec3::new(1.0, 0.0, -1.0);
        let normal = Vec3::new(0.0, 0.0, 1.0); 
        let reflected = reflect_velocity(velocity, normal);
        
        assert!(reflected.x > 0.0);
        assert!(reflected.z > 0.0);
    }
}
