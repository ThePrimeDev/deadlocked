# Grenade Throw Prediction System

A physics-based grenade trajectory prediction system for CS2 that uses the map BVH for collision detection.

## Overview

The grenade prediction system simulates grenade physics with:
- **Gravity simulation** (800 units/s² gravity constant)
- **Air resistance/friction** (varies by grenade type)
- **Collision detection** using the map BVH structure
- **Bounce physics** with velocity damping
- **Multi-step trajectory** tracking with configurable time steps

## Components

### Core Prediction Module (`src/cs2/features/grenade_pred.rs`)

#### `predict_grenade_path()`
Full trajectory simulation that returns a `GrenadeTrajectory` containing:
- `path: Vec<Vec3>` - All positions along the flight path
- `landing_position: Vec3` - Final resting position
- `landing_time: f32` - Time when grenade stops
- `final_velocity: Vec3` - Velocity at landing
- `bounced: bool` - Whether grenade bounced

```rust
use crate::cs2::features::grenade_pred::{GrenadeType, predict_grenade_path};

let trajectory = predict_grenade_path(
    start_position,
    initial_velocity,
    GrenadeType::Smoke,
    &bvh
);

println!("Landing at: {}", trajectory.landing_position);
println!("Path has {} points", trajectory.path.len());
```

#### `predict_grenade_path_fast()`
Quick prediction returning only the landing position (fewer simulation steps).

```rust
let landing_pos = predict_grenade_path_fast(
    start_pos,
    velocity,
    GrenadeType::HeGrenade,
    &bvh
);
```

### Grenade Types

```rust
pub enum GrenadeType {
    Flashbang,
    HeGrenade,
    Smoke,
    Molotov,
    Incendiary,
    Decoy,
}
```

Each type has different friction coefficients affecting trajectory accuracy.

### CS2 Integration Methods

The `CS2` struct provides convenient methods:

```rust
// Predict current entity's landing position
let landing = cs2.predict_grenade_landing(entity_handle, GrenadeType::Smoke)?;

// Get full trajectory with path
let trajectory = cs2.predict_grenade_trajectory(entity_handle, GrenadeType::Smoke)?;

// Manual prediction from custom position/velocity
let landing = cs2.predict_manual_grenade_throw(
    my_position,
    my_velocity,
    GrenadeType::FlashBang
)?;
```

### UI Visualization (`src/ui/overlay/grenade_trajectory.rs`)

Draw predicted trajectories on screen:

```rust
// Single trajectory
app.draw_grenade_prediction(
    painter,
    &trajectory,
    data,
    Color32::YELLOW,
    2.0  // line thickness
);

// Just the landing position
app.draw_grenade_landing_point(
    painter,
    landing_position,
    data,
    Color32::RED
);

// Multiple trajectories at once
let predictions = vec![
    (trajectory1, Color32::YELLOW),
    (trajectory2, Color32::RED),
];
app.draw_grenade_predictions(painter, &predictions, data, 2.0);
```

## Example: Grenade Landing Indicator

Add to your entity rendering loop to show where grenades will land:

```rust
for entity in &self.cs2.entities {
    match entity {
        Entity::Smoke(smoke) => {
            if let Some(trajectory) = self.cs2.predict_grenade_trajectory(
                smoke.controller,
                GrenadeType::Smoke
            ) {
                // Draw predicted landing position
                self.draw_grenade_landing_point(
                    painter,
                    trajectory.landing_position,
                    data,
                    Color32::LIGHT_BLUE
                );
            }
        }
        Entity::HeGrenade(entity) => {
            if let Some(landing) = self.cs2.predict_grenade_landing(
                *entity,
                GrenadeType::HeGrenade
            ) {
                self.draw_grenade_landing_point(
                    painter,
                    landing,
                    data,
                    Color32::YELLOW
                );
            }
        }
        _ => {}
    }
}
```

## Example: Grenade Throw Prediction Tool

Predict where a grenade would land based on player aim direction:

```rust
// Get local player and their throw position
let Some(local) = Player::local_player(&cs2) else { return; };
let throw_pos = local.eye_position(&cs2);

// Estimate throw velocity from view angles (simplified)
let angles = local.view_angles(&cs2);
let pitch = angles.x.to_radians();
let yaw = angles.y.to_radians();

// Typical grenade throw speed in CS2
const THROW_SPEED: f32 = 1500.0;

let forward = Vec3::new(
    pitch.cos() * yaw.cos(),
    pitch.cos() * yaw.sin(),
    -pitch.sin(),
).normalize_or_zero();

let throw_velocity = forward * THROW_SPEED;

// Predict landing
if let Some(landing) = cs2.predict_manual_grenade_throw(
    throw_pos,
    throw_velocity,
    GrenadeType::Smoke
) {
    // Visualize or use landing position
    println!("Smoke will land at: {}", landing);
}
```

## Physics Constants

- **Gravity**: 800 units/s²  (CS2 value)
- **Simulation Step**: 5ms
- **Max Simulation Time**: 10 seconds
- **Min Velocity Threshold**: 0.5 units/s (when to stop)
- **Bounce Damping**: 0.4x velocity after collision

### Friction by Grenade Type
- Flashbang: 0.97
- HeGrenade: 0.98
- Smoke: 0.95
- Molotov/Incendiary: 0.95
- Decoy: 0.97

## Integration with Features

The system can be used to enhance other features:

### Smoke Blocker Detection
```rust
// Check if smoke will block a target
let smoke_pos = /* ... */;
let target_pos = /* ... */;

if let Some(trajectory) = predict_grenade_trajectory(...) {
    let smoke_blocks = trajectory.landing_position.distance(target_pos) < 500.0;
}
```

### Grenade Evasion
```rust
// Predict ongoing grenades to warn about incoming damage
for grenade in &grenades {
    if let Some(landing) = cs2.predict_grenade_landing(...) {
        let distance = local_pos.distance(landing);
        if distance < GRENADE_RADIUS {
            // Show warning to player
        }
    }
}
```

## Performance Notes

- **Fast prediction**: O(n) where n = simulation steps (~2000 default)
- **BVH lookups**: O(log m) where m = map triangles
- **Caching**: Predictions are not cached; recompute as needed or implement caching

For real-time use cases with many grenades:
- Use `predict_grenade_path_fast()` for quick estimates
- Cache predictions if grenades don't move frequently
- Only predict visible grenades

## Debugging

Set up visualization to debug trajectories:

```rust
// In your overlay draw code
if let Some(traj) = cs2.predict_grenade_trajectory(...) {
    // Draw full path
    for pt in &traj.path {
        draw_point(painter, pt, data, Color32::WHITE);
    }
    // Draw landing
    draw_point(painter, traj.landing_position, data, Color32::RED);
}
```

## Extension Ideas

1. **Prediction with bounces**: Already implemented - paths include bounce positions
2. **Velocity prediction**: Could predict player throw velocity from animation
3. **Damage prediction**: Calculate damage based on distance from landing
4. **Trajectory adjustment**: Find best throw angle to hit target location
5. **Multi-bounce analysis**: Track energy loss through bounces
6. **Ground detection**: Special handling for water, metal, regular surfaces

## Files Modified

- `src/cs2/features/grenade_pred.rs` - Core physics system
- `src/cs2/features/mod.rs` - Module registration
- `src/cs2/mod.rs` - CS2 integration methods
- `src/ui/overlay/grenade_trajectory.rs` - Visualization
- `src/ui/overlay/mod.rs` - Overlay registration
