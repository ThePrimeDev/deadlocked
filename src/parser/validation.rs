use glam::Vec3;

/// Reference validation points for known CS2 maps.
/// Used to verify penetration classification accuracy.
#[derive(Debug, Clone)]
pub struct ValidationPoint {
    /// Start position (typically player eye position)
    pub start: Vec3,
    /// End position (direction to check)
    pub end: Vec3,
    /// Expected result: is the first surface penetrable?
    pub expected_penetrable: bool,
    /// Description for logging
    pub description: &'static str,
}

pub struct MapValidation {
    pub map_name: &'static str,
    pub points: Vec<ValidationPoint>,
}

/// Known validation scenarios for Counter-Strike 2 maps
pub fn get_map_validations() -> Vec<MapValidation> {
    vec![
        MapValidation {
            map_name: "de_mirage",
            points: vec![
                // Window from catwalk to A site
                ValidationPoint {
                    start: Vec3::new(-2400.0, 100.0, 1600.0),
                    end: Vec3::new(-2400.0, 2500.0, 1600.0),
                    expected_penetrable: true,
                    description: "A site window (glass)",
                },
                // Wooden door to B site
                ValidationPoint {
                    start: Vec3::new(500.0, 1000.0, 64.0),
                    end: Vec3::new(500.0, -500.0, 64.0),
                    expected_penetrable: true,
                    description: "B door (wood)",
                },
                // Solid concrete wall
                ValidationPoint {
                    start: Vec3::new(0.0, 0.0, 128.0),
                    end: Vec3::new(5000.0, 0.0, 128.0),
                    expected_penetrable: false,
                    description: "Outer wall (concrete)",
                },
            ],
        },
        MapValidation {
            map_name: "de_inferno",
            points: vec![
                // Construction site wood walls
                ValidationPoint {
                    start: Vec3::new(1800.0, 400.0, 150.0),
                    end: Vec3::new(1800.0, -1500.0, 150.0),
                    expected_penetrable: true,
                    description: "Site barriers (wood/plywood)",
                },
                // Concrete outer wall
                ValidationPoint {
                    start: Vec3::new(-4500.0, 800.0, 128.0),
                    end: Vec3::new(-6000.0, 800.0, 128.0),
                    expected_penetrable: false,
                    description: "Outer wall (concrete)",
                },
            ],
        },
        MapValidation {
            map_name: "de_nuke",
            points: vec![
                // Metal grate floor
                ValidationPoint {
                    start: Vec3::new(200.0, 200.0, 150.0),
                    end: Vec3::new(200.0, 200.0, -500.0),
                    expected_penetrable: true,
                    description: "Grate floor (metal)",
                },
                // Outside ground/solid
                ValidationPoint {
                    start: Vec3::new(-3000.0, -3000.0, 100.0),
                    end: Vec3::new(-5000.0, -3000.0, 100.0),
                    expected_penetrable: false,
                    description: "Outside ground (concrete)",
                },
            ],
        },
    ]
}

pub fn validate_map(
    map_name: &str,
    bvh: &crate::parser::bvh::Bvh,
) -> ValidationResult {
    let validations = get_map_validations();
    let Some(map_validation) = validations.iter().find(|v| v.map_name == map_name) else {
        return ValidationResult {
            total: 0,
            passed: 0,
            failed: vec![],
        };
    };

    let mut failed = Vec::new();
    for point in &map_validation.points {
        if let Some(hit) = bvh.first_hit(point.start, point.end) {
            let is_penetrable =
                hit.penetration == crate::parser::bvh::PenetrationClass::Penetrable;
            if is_penetrable != point.expected_penetrable {
                failed.push(ValidationFailure {
                    description: point.description.to_string(),
                    expected: point.expected_penetrable,
                    got: is_penetrable,
                    distance: hit.distance,
                });
            }
        } else {
            // No hit means no wall, which is different from wall classification
            if point.expected_penetrable {
                failed.push(ValidationFailure {
                    description: point.description.to_string(),
                    expected: true,
                    got: false,
                    distance: 0.0,
                });
            }
        }
    }

    let passed = map_validation.points.len() - failed.len();
    ValidationResult {
        total: map_validation.points.len(),
        passed,
        failed,
    }
}

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub total: usize,
    pub passed: usize,
    pub failed: Vec<ValidationFailure>,
}

#[derive(Debug, Clone)]
pub struct ValidationFailure {
    pub description: String,
    pub expected: bool,
    pub got: bool,
    pub distance: f32,
}

impl ValidationResult {
    pub fn is_passing(&self) -> bool {
        self.failed.is_empty()
    }

    pub fn success_rate(&self) -> f32 {
        if self.total == 0 {
            100.0
        } else {
            (self.passed as f32 / self.total as f32) * 100.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validation_data_exists() {
        let validations = get_map_validations();
        assert!(!validations.is_empty(), "Should have at least one map validation");
        
        for map_val in &validations {
            assert!(!map_val.points.is_empty(), "Map {} has no validation points", map_val.map_name);
        }
    }

    #[test]
    fn test_result_success_rate() {
        let result = ValidationResult {
            total: 4,
            passed: 3,
            failed: vec![],
        };
        assert_eq!(result.success_rate(), 75.0);
    }
}
