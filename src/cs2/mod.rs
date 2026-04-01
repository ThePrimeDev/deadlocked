use std::time::{Duration, Instant};

use glam::{IVec2, Mat4, Vec2, Vec3};
use utils::log;

use crate::{
    config::{AimbotConfig, Config, KeyMode, RcsConfig, TriggerbotConfig},
    constants::cs2::{self, TEAM_CT, TEAM_T},
    cs2::{
        bones::Bones,
        entity::{
            Entity, EntityInfo, GrenadeInfo, planted_c4::PlantedC4, player::Player, weapon::Weapon,
        },
        features::{
            aimbot::Aimbot,
            esp_toggle::EspToggle,
            grenade_pred::{self, GrenadeType},
            rcs::Recoil,
            triggerbot::Triggerbot,
        },
        input::Input,
        key_codes::KeyCode,
        offsets::Offsets,
        target::Target,
    },
    data::{Data, PlayerData},
    game::Game,
    math::{angles_from_vector, vec2_clamp},
    os::{mouse::Mouse, process::Process},
    parser::{bvh::Bvh, load_map},
};

pub mod bones;
pub mod entity;
pub mod features;
mod find_offsets;
mod input;
pub mod key_codes;
mod offsets;
mod schema;
mod target;

#[derive(Debug)]
pub struct CS2 {
    is_valid: bool,
    process: Process,
    offsets: Offsets,
    input: Input,
    bvh: Option<Bvh>,
    current_bvh: String,
    target: Target,
    players: Vec<Player>,
    entities: Vec<Entity>,
    recoil: Recoil,
    aim: Aimbot,
    trigger: Triggerbot,
    esp: EspToggle,
    weapon: Weapon,
    planted_c4: Option<PlantedC4>,
    last_cache: Instant,
}

impl Game for CS2 {
    fn is_valid(&self) -> bool {
        self.is_valid && self.process.is_valid()
    }

    fn setup(&mut self) {
        let Some(process) = Process::open(cs2::PROCESS_NAME) else {
            self.is_valid = false;
            return;
        };
        log::info!("process found, pid: {}", process.pid);
        self.process = process;

        self.offsets = match self.find_offsets() {
            Some(offsets) => offsets,
            None => {
                self.process = Process::new(-1);
                self.is_valid = false;
                return;
            }
        };
        log::info!("offsets found");

        self.is_valid = true;
    }

    fn run(&mut self, config: &Config, mouse: &mut Mouse) {
        if !self.process.is_valid() {
            self.is_valid = false;
            log::debug!("process is no longer valid");
            return;
        }

        self.input.update(&self.process, &self.offsets);

        // self.cache_players();
        if self.last_cache.elapsed() > Duration::from_millis(200) {
            self.cache_entities();
            self.check_bvh();
            self.last_cache = Instant::now();
        }

        for entity in &self.entities {
            if let Entity::Smoke(smoke) = entity {
                if config.misc.no_smoke {
                    smoke.disable(self);
                }

                if config.misc.change_smoke_color {
                    smoke.color(self, &config.misc.smoke_color);
                }
            }
        }

        self.no_flash(config);
        self.fov_changer(config);

        self.esp_toggle(config);

        self.rcs(config, mouse);
        self.triggerbot(config);

        self.triggerbot_shoot(mouse);

        self.find_target(config);

        self.aimbot(config, mouse);
    }

    fn data(&self, config: &Config, data: &mut Data) {
        data.players.clear();
        data.friendlies.clear();
        data.entities.clear();
        data.local_grenade_prediction_path.clear();
        data.local_grenade_prediction_landing = None;

        let sdl_window = self.process.read::<u64>(self.offsets.direct.sdl_window);
        if sdl_window == 0 {
            data.window_position = Vec2::ZERO;
            data.window_size = Vec2::ONE;
        } else {
            data.window_position = self.process.read::<IVec2>(sdl_window + 0x18).as_vec2();
            data.window_size = self
                .process
                .read::<IVec2>(sdl_window + 0x18 + 0x08)
                .as_vec2();
        }

        let Some(local_player) = Player::local_player(self) else {
            data.weapon = Weapon::default();
            data.in_game = false;
            data.penetrable_wall_ahead = false;
            data.penetrable_wall_distance = 0.0;
            data.penetrable_wall_penetration_depth = 0.0;
            data.penetrable_wall_position = Vec3::ZERO;
            data.local_grenade_prediction_path.clear();
            data.local_grenade_prediction_landing = None;
            return;
        };
        let local_team = local_player.team(self);
        if local_team != TEAM_T && local_team != TEAM_CT {
            data.weapon = Weapon::default();
            data.in_game = false;
            data.penetrable_wall_ahead = false;
            data.penetrable_wall_distance = 0.0;
            data.penetrable_wall_penetration_depth = 0.0;
            data.penetrable_wall_position = Vec3::ZERO;
            data.local_grenade_prediction_path.clear();
            data.local_grenade_prediction_landing = None;
            return;
        }

        for player in &self.players {
            let head = player.bone_position(self, Bones::Head.u64());
            let bones = player.all_bones(self);
            let spine3 = *bones.get(&Bones::Spine3).unwrap_or(&head);
            let hip = *bones.get(&Bones::Hip).unwrap_or(&head);

            let (skeleton_hittable, debug_bvh_los, debug_bvh_penetrate) = if let Some(bvh) = &self.bvh {
                let eye = local_player.eye_position(self);
                let max_thickness = config.hud.wall_penetration_max_thickness;
                
                let los_to_head = bvh.has_line_of_sight(eye, head);
                let los_to_spine = bvh.has_line_of_sight(eye, spine3);
                let los_to_hip = bvh.has_line_of_sight(eye, hip);
                let debug_los = los_to_head || los_to_spine || los_to_hip;
                
                // PEN: check if trace_penetration finds a penetrable path to each bone
                let penet_to_head = bvh.trace_penetration(eye, head, max_thickness).map_or(false, |t| t.penetrable);
                let penet_to_spine = bvh.trace_penetration(eye, spine3, max_thickness).map_or(false, |t| t.penetrable);
                let penet_to_hip = bvh.trace_penetration(eye, hip, max_thickness).map_or(false, |t| t.penetrable);
                let debug_penet = penet_to_head || penet_to_spine || penet_to_hip;
                
                (debug_los || debug_penet, debug_los, debug_penet)
            } else {
                (player.visible(self, &local_player), false, false)
            };

            let player_data = PlayerData {
                steam_id: player.steam_id(self),
                health: player.health(self),
                armor: player.armor(self),
                position: player.position(self),
                head,
                name: player.name(self),
                weapon: player.weapon(self),
                bones,
                has_defuser: player.has_defuser(self),
                has_helmet: player.has_helmet(self),
                has_bomb: player.has_bomb(self),
                visible: player.visible(self, &local_player),
                skeleton_hittable,
                debug_bvh_los,
                debug_bvh_penetrate,
                color: player.color(self),
                rotation: player.rotation(self),
                sound: player.is_making_sound(self),
            };

            if !self.is_ffa() && player.team(self) == local_team {
                data.friendlies.push(player_data);
            } else {
                data.players.push(player_data);
            }
        }

        data.local_player = PlayerData {
            steam_id: local_player.steam_id(self),
            health: local_player.health(self),
            armor: local_player.armor(self),
            position: local_player.position(self),
            head: local_player.bone_position(self, Bones::Head.u64()),
            name: local_player.name(self),
            weapon: local_player.weapon(self),
            bones: local_player.all_bones(self),
            has_defuser: local_player.has_defuser(self),
            has_helmet: local_player.has_helmet(self),
            has_bomb: local_player.has_bomb(self),
            visible: true,
            skeleton_hittable: true,
            debug_bvh_los: true,
            debug_bvh_penetrate: true,
            color: local_player.color(self),
            rotation: local_player.rotation(self),
            sound: None,
        };

        data.entities = self
            .entities
            .iter()
            .map(|e| match e {
                Entity::Weapon { weapon, entity } => EntityInfo::Weapon {
                    weapon: weapon.clone(),
                    position: Player::entity(*entity).position(self),
                },
                Entity::Inferno(inferno) => EntityInfo::Inferno(inferno.info(self)),
                Entity::Smoke(smoke) => EntityInfo::Smoke(smoke.info(self)),
                Entity::Molotov(molotov) => EntityInfo::Molotov(molotov.info(self)),
                Entity::Flashbang(entity) => {
                    EntityInfo::Flashbang(GrenadeInfo::new(*entity, "Flashbang", self))
                }
                Entity::HeGrenade(entity) => {
                    EntityInfo::HeGrenade(GrenadeInfo::new(*entity, "HE Grenade", self))
                }
                Entity::Decoy(entity) => {
                    EntityInfo::Decoy(GrenadeInfo::new(*entity, "Decoy", self))
                }
            })
            .collect();

        data.weapon = local_player.weapon(self);
        data.in_game = true;
        data.is_ffa = self.is_ffa();
        data.is_custom_mode = self.is_custom_game_mode();
        data.map_name = self.current_map();
        data.aimbot_active = if self.aimbot_config(config).mode == KeyMode::Toggle {
            self.aim.active
        } else {
            false
        };
        data.triggerbot_active = if self.triggerbot_config(config).mode == KeyMode::Toggle {
            self.trigger.active
        } else {
            false
        };
        data.esp_active = self.esp_enabled(config);

        data.view_matrix = self.process.read::<Mat4>(self.offsets.direct.view_matrix);
        data.view_angles = local_player.view_angles(self);

        if config.hud.wall_penetration_visualizer {
            if let Some(bvh) = &self.bvh {
                let eye = local_player.eye_position(self);
                let pitch = data.view_angles.x.to_radians();
                let yaw = data.view_angles.y.to_radians();
                let forward = Vec3::new(
                    pitch.cos() * yaw.cos(),
                    pitch.cos() * yaw.sin(),
                    -pitch.sin(),
                )
                .normalize_or_zero();
                let end = eye + forward * config.hud.wall_penetration_max_distance;

                if let Some(trace) = bvh.trace_penetration(
                    eye,
                    end,
                    config.hud.wall_penetration_max_thickness,
                ) {
                    data.penetrable_wall_ahead = trace.penetrable;
                    data.penetrable_wall_distance = trace.first_hit.distance;
                    data.penetrable_wall_penetration_depth = trace.penetration_depth;
                    data.penetrable_wall_position = trace.first_hit.position;
                } else {
                    data.penetrable_wall_ahead = false;
                    data.penetrable_wall_distance = 0.0;
                    data.penetrable_wall_penetration_depth = 0.0;
                    data.penetrable_wall_position = Vec3::ZERO;
                }
            } else {
                data.penetrable_wall_ahead = false;
                data.penetrable_wall_distance = 0.0;
                data.penetrable_wall_penetration_depth = 0.0;
                data.penetrable_wall_position = Vec3::ZERO;
            }
        } else {
            data.penetrable_wall_ahead = false;
            data.penetrable_wall_distance = 0.0;
            data.penetrable_wall_penetration_depth = 0.0;
            data.penetrable_wall_position = Vec3::ZERO;
        }

        if let Some(bomb) = &self.planted_c4 {
            data.bomb.planted = bomb.is_planted(self);
            data.bomb.timer = bomb.time_to_explosion(self);
            data.bomb.position = bomb.position(self);
            data.bomb.being_defused = bomb.is_being_defused(self);
            data.bomb.defuse_remain_time = bomb.time_to_defuse(self);
        } else {
            data.bomb.planted = false;
        }

        if let (Some(bvh), Some(grenade_type)) = (&self.bvh, self.current_grenade_type()) {
            let player_velocity = local_player.velocity(self);

            let mut pitch_deg = data.view_angles.x;
            let yaw_deg = data.view_angles.y;

            // Match common CS grenade throw pitch adjustment.
            pitch_deg -= (90.0 - pitch_deg.abs()) * 10.0 / 90.0;

            let pitch = pitch_deg.to_radians();
            let yaw = yaw_deg.to_radians();
            let forward = Vec3::new(
                pitch.cos() * yaw.cos(),
                pitch.cos() * yaw.sin(),
                -pitch.sin(),
            )
            .normalize_or_zero();

            let throw_strength = self.current_throw_strength();

            // CS-like throw speed baseline and player velocity carry-over.
            const BASE_THROW_SPEED: f32 = 750.0;
            const THROW_SPEED_SCALE: f32 = 0.9;
            const PLAYER_VELOCITY_INHERITANCE: f32 = 1.25;

            let throw_speed = BASE_THROW_SPEED * THROW_SPEED_SCALE * throw_strength;

            // Spawn a bit in front of eye to avoid immediate self-collision.
            let throw_position = local_player.eye_position(self) + forward * 16.0;
            let throw_velocity =
                forward * throw_speed + player_velocity * PLAYER_VELOCITY_INHERITANCE;

            let trajectory =
                grenade_pred::predict_grenade_path(throw_position, throw_velocity, grenade_type, bvh);

            data.local_grenade_prediction_landing = Some(trajectory.landing_position);
            data.local_grenade_prediction_path = trajectory.path;
        }
    }
}

impl CS2 {
    fn current_throw_strength(&self) -> f32 {
        let left = self.input.is_key_pressed(KeyCode::MouseLeft);
        let right = self.input.is_key_pressed(KeyCode::MouseRight);

        if left && right {
            0.5 // drop/medium throw
        } else if right {
            0.3 // lob throw
        } else {
            1.0 // regular throw (default preview)
        }
    }

    fn current_grenade_type(&self) -> Option<GrenadeType> {
        use crate::cs2::entity::weapon::Weapon;

        match self.weapon {
            Weapon::Flashbang => Some(GrenadeType::Flashbang),
            Weapon::HeGrenade => Some(GrenadeType::HeGrenade),
            Weapon::Smoke => Some(GrenadeType::Smoke),
            Weapon::Molotov => Some(GrenadeType::Molotov),
            Weapon::Incendiary => Some(GrenadeType::Incendiary),
            Weapon::Decoy => Some(GrenadeType::Decoy),
            _ => None,
        }
    }

    pub fn new() -> Self {
        Self {
            is_valid: false,
            process: Process::new(-1),
            offsets: Offsets::default(),
            input: Input::new(),
            bvh: None,
            current_bvh: String::new(),
            target: Target::default(),
            players: Vec::with_capacity(64),
            entities: Vec::with_capacity(128),
            recoil: Recoil::default(),
            aim: Aimbot::default(),
            trigger: Triggerbot::default(),
            esp: EspToggle::default(),
            weapon: Weapon::default(),
            planted_c4: None,
            last_cache: Instant::now(),
        }
    }

    fn aimbot_config<'a>(&self, config: &'a Config) -> &'a AimbotConfig {
        if let Some(weapon_config) = config.aim.weapons.get(&self.weapon)
            && weapon_config.aimbot.enable_override
        {
            return &weapon_config.aimbot;
        }
        &config.aim.global.aimbot
    }

    fn rcs_config<'a>(&self, config: &'a Config) -> &'a RcsConfig {
        if let Some(weapon_config) = config.aim.weapons.get(&self.weapon)
            && weapon_config.rcs.enable_override
        {
            return &weapon_config.rcs;
        }
        &config.aim.global.rcs
    }

    fn triggerbot_config<'a>(&self, config: &'a Config) -> &'a TriggerbotConfig {
        if let Some(weapon_config) = config.aim.weapons.get(&self.weapon)
            && weapon_config.triggerbot.enable_override
        {
            return &weapon_config.triggerbot;
        }
        &config.aim.global.triggerbot
    }

    fn angle_to_target(&self, local_player: &Player, position: &Vec3, aim_punch: &Vec2) -> Vec2 {
        let eye_position = local_player.eye_position(self);
        let forward = (position - eye_position).normalize();

        let mut angles = angles_from_vector(&forward) - aim_punch;
        vec2_clamp(&mut angles);

        angles
    }

    fn entity_has_owner(&self, entity: u64) -> bool {
        self.process
            .read::<i32>(entity + self.offsets.controller.owner_entity)
            != -1
    }

    // convars
    fn get_sensitivity(&self) -> f32 {
        self.process.read(self.offsets.convar.sensitivity + 0x58)
    }

    fn is_ffa(&self) -> bool {
        self.process.read::<u8>(self.offsets.convar.ffa + 0x58) == 1
    }

    fn is_custom_game_mode(&self) -> bool {
        let map = self.current_map();
        map.starts_with("workshop/")
            || map.starts_with("custom/")
            || !map.starts_with("de_") && !map.starts_with("cs_")
    }

    fn current_time(&self) -> f32 {
        let global_vars: u64 = self.process.read(self.offsets.direct.global_vars);
        self.process.read(global_vars + 0x30)
    }

    fn current_map(&self) -> String {
        let global_vars: u64 = self.process.read(self.offsets.direct.global_vars);
        self.process
            .read_string(self.process.read(global_vars + 0x198))
    }

    fn distance_scale(&self, distance: f32) -> f32 {
        if distance > 500.0 {
            1.0
        } else {
            5.0 - (distance / 125.0)
        }
    }

    fn check_bvh(&mut self) {
        let current_map = self.current_map();
        if current_map != self.current_bvh {
            self.bvh = load_map(&current_map);
            if self.bvh.is_some() {
                log::info!("loaded bvh for {current_map}");
                self.current_bvh = current_map;
            }
        }
    }

    /// Predict where a grenade entity will land
    pub fn predict_grenade_landing(
        &self,
        entity: u64,
        grenade_type: features::grenade_pred::GrenadeType,
    ) -> Option<Vec3> {
        let Some(bvh) = &self.bvh else {
            return None;
        };

        let position = Player::entity(entity).position(self);
        let velocity = self.process.read::<Vec3>(entity + self.offsets.pawn.velocity);

        Some(features::grenade_pred::predict_grenade_path_fast(
            position,
            velocity,
            grenade_type,
            bvh,
        ))
    }

    /// Predict full grenade trajectory including bounces and path
    pub fn predict_grenade_trajectory(
        &self,
        entity: u64,
        grenade_type: features::grenade_pred::GrenadeType,
    ) -> Option<features::grenade_pred::GrenadeTrajectory> {
        let Some(bvh) = &self.bvh else {
            return None;
        };

        let position = Player::entity(entity).position(self);
        let velocity = self.process.read::<Vec3>(entity + self.offsets.pawn.velocity);

        Some(features::grenade_pred::predict_grenade_path(
            position,
            velocity,
            grenade_type,
            bvh,
        ))
    }

    /// Predict where a manually thrown grenade from a position with velocity will land
    pub fn predict_manual_grenade_throw(
        &self,
        start_position: Vec3,
        initial_velocity: Vec3,
        grenade_type: features::grenade_pred::GrenadeType,
    ) -> Option<Vec3> {
        let Some(bvh) = &self.bvh else {
            return None;
        };

        Some(features::grenade_pred::predict_grenade_path_fast(
            start_position,
            initial_velocity,
            grenade_type,
            bvh,
        ))
    }
}
