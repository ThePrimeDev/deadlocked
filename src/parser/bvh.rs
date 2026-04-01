use std::{
    fs::File,
    io::{BufWriter, Read as _},
};

use glam::Vec3;
use serde::{Deserialize, Serialize};

const MAX_LEAF_COUNT: usize = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    pub fn new() -> Self {
        Self {
            min: Vec3::splat(f32::MAX),
            max: Vec3::splat(f32::MIN),
        }
    }

    #[allow(unused)]
    pub fn min(&self) -> &Vec3 {
        &self.min
    }

    #[allow(unused)]
    pub fn max(&self) -> &Vec3 {
        &self.max
    }

    pub fn centroid(&self) -> Vec3 {
        (self.min + self.max) / 2.0
    }

    pub fn from_points(points: &[Vec3]) -> Self {
        let mut aabb = Aabb::new();
        for &p in points {
            aabb.expand(p);
        }
        aabb
    }

    pub fn expand(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn merge(&self, other: &Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn ray_intersect(&self, origin: Vec3, inv_dir: Vec3, max_t: f32) -> bool {
        let t1 = (self.min - origin) * inv_dir;
        let t2 = (self.max - origin) * inv_dir;

        let tmin = t1.min(t2);
        let tmax = t1.max(t2);

        let t_min = tmin.x.max(tmin.y).max(tmin.z);
        let t_max = tmax.x.min(tmax.y).min(tmax.z);

        t_min <= t_max && t_min <= max_t && t_max >= 0.0
    }
}

#[repr(C)]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Triangle {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    penetration: PenetrationClass,
}

impl Triangle {
    #[allow(unused)]
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3) -> Self {
        Self::with_penetration(v0, v1, v2, PenetrationClass::Solid)
    }

    pub fn with_penetration(v0: Vec3, v1: Vec3, v2: Vec3, penetration: PenetrationClass) -> Self {
        Self {
            v0,
            v1,
            v2,
            penetration,
        }
    }

    pub fn aabb(&self) -> Aabb {
        Aabb::from_points(&[self.v0, self.v1, self.v2])
    }

    pub fn centroid(&self) -> Vec3 {
        (self.v0 + self.v1 + self.v2) * (1.0 / 3.0)
    }

    pub fn penetration(&self) -> PenetrationClass {
        self.penetration
    }

    pub fn ray_intersect(&self, origin: Vec3, dir: Vec3) -> Option<(f32, f32, f32)> {
        const EPSILON: f32 = 1e-6;
        let edge1 = self.v1 - self.v0;
        let edge2 = self.v2 - self.v0;
        let h = dir.cross(edge2);
        let a = edge1.dot(h);

        if a > -EPSILON && a < EPSILON {
            return None;
        }

        let f = 1.0 / a;
        let s = origin - self.v0;
        let u = f * s.dot(h);

        if !(0.0..=1.0).contains(&u) {
            return None;
        }

        let q = s.cross(edge1);
        let v = f * dir.dot(q);

        if v < 0.0 || u + v > 1.0 {
            return None;
        }

        let t = f * edge2.dot(q);
        if t > EPSILON { Some((t, u, v)) } else { None }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PenetrationClass {
    Solid,
    Penetrable,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct BulletTraceHit {
    pub distance: f32,
    pub position: Vec3,
    pub penetration: PenetrationClass,
}

#[derive(Clone, Copy, Debug)]
pub struct PenetrationTraceResult {
    pub first_hit: BulletTraceHit,
    pub penetrable: bool,
    pub penetration_depth: f32,
}

#[repr(C)]
#[derive(Debug, Serialize, Deserialize)]
enum BvhNode {
    Branch {
        left: usize,
        right: usize,
        aabb: Aabb,
    },
    Leaf {
        primitives: Vec<usize>,
        aabb: Aabb,
    },
}

#[repr(C)]
#[derive(Debug, Serialize, Deserialize)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    triangles: Vec<Triangle>,
    root: Option<usize>,
    root_solid: Option<usize>,
    root_penetrable: Option<usize>,
}

impl Bvh {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            triangles: Vec::new(),
            root: None,
            root_solid: None,
            root_penetrable: None,
        }
    }

    pub fn save(&self, file: &mut File) {
        let mut writer = BufWriter::new(file);
        postcard::to_io(self, &mut writer).unwrap();
    }

    pub fn load(file: &mut File) -> Option<Self> {
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer).ok()?;
        postcard::from_bytes(&buffer).ok()
    }

    pub fn insert(&mut self, triangle: Triangle) -> usize {
        let idx = self.triangles.len();
        self.triangles.push(triangle);
        idx
    }

    #[allow(unused)]
    pub fn triangles(&self, position: &Vec3) -> Vec<&Triangle> {
        self.triangles
            .iter()
            .filter(|tri| (tri.centroid() - position).length() < 1000.0)
            .collect()
    }

    #[allow(unused)]
    pub fn aabbs(&self, position: &Vec3) -> Vec<&Aabb> {
        self.nodes
            .iter()
            .filter_map(|node| {
                let aabb = node.aabb();
                if (aabb.centroid() - position).length() < 1000.0 {
                    Some(aabb)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn build(&mut self) {
        if self.triangles.is_empty() {
            self.root = None;
            self.root_solid = None;
            self.root_penetrable = None;
            return;
        }

        self.nodes.clear();

        // partition triangles by penetration class
        let mut solid_prims: Vec<usize> = self
            .triangles
            .iter()
            .enumerate()
            .filter_map(|(idx, tri)| {
                if tri.penetration() != PenetrationClass::Penetrable {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();

        let mut penet_prims: Vec<usize> = self
            .triangles
            .iter()
            .enumerate()
            .filter_map(|(idx, tri)| {
                if tri.penetration() == PenetrationClass::Penetrable {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();

        // build solid tree (appends nodes)
        if !solid_prims.is_empty() {
            self.root_solid = Some(self.build_recursive(&mut solid_prims));
        } else {
            self.root_solid = None;
        }

        // build penetrable tree (appends more nodes, doesn't clear)
        if !penet_prims.is_empty() {
            self.root_penetrable = Some(self.build_recursive(&mut penet_prims));
        } else {
            self.root_penetrable = None;
        }

        // build complete tree (appends more nodes)
        let mut primitives: Vec<usize> = (0..self.triangles.len()).collect();
        self.root = Some(self.build_recursive(&mut primitives));
    }

    fn build_recursive(&mut self, primitives: &mut [usize]) -> usize {
        if primitives.len() <= MAX_LEAF_COUNT {
            let aabb = primitives.iter().fold(Aabb::new(), |acc, &idx| {
                acc.merge(&self.triangles[idx].aabb())
            });
            return self.create_leaf(primitives, aabb);
        }

        let centroid_bounds = primitives.iter().fold(Aabb::new(), |mut acc, &idx| {
            acc.expand(self.triangles[idx].centroid());
            acc
        });

        let extent = centroid_bounds.max - centroid_bounds.min;
        let axis = if extent.x > extent.y && extent.x > extent.z {
            0
        } else if extent.y > extent.z {
            1
        } else {
            2
        };

        primitives.sort_by(|&a_idx, &b_idx| {
            let a_cent = self.triangles[a_idx].centroid();
            let b_cent = self.triangles[b_idx].centroid();
            a_cent[axis].partial_cmp(&b_cent[axis]).unwrap()
        });

        let mid = primitives.len() / 2;
        let (left_prims, right_prims) = primitives.split_at_mut(mid);

        let left = self.build_recursive(left_prims);
        let right = self.build_recursive(right_prims);

        let left_aabb = self.nodes[left].aabb();
        let right_aabb = self.nodes[right].aabb();
        let aabb = left_aabb.merge(right_aabb);

        self.create_internal(left, right, aabb)
    }

    fn create_leaf(&mut self, primitives: &[usize], aabb: Aabb) -> usize {
        let node = BvhNode::Leaf {
            primitives: primitives.to_vec(),
            aabb,
        };
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn create_internal(&mut self, left: usize, right: usize, aabb: Aabb) -> usize {
        let node = BvhNode::Branch { left, right, aabb };
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    pub fn has_line_of_sight(&self, start: Vec3, end: Vec3) -> bool {
        let dir = end - start;
        let distance = dir.length();
        if distance <= f32::EPSILON {
            return true;
        }

        let dir_norm = dir / distance;
        let inv_dir = 1.0 / dir_norm;

        // Use solid-only tree for faster line-of-sight checks
        if let Some(root) = self.root_solid {
            !self.segment_intersect_node(root, start, dir_norm, inv_dir, distance)
        } else {
            // Fallback to complete tree if solid tree doesn't exist
            if let Some(root) = self.root {
                !self.segment_intersect_node(root, start, dir_norm, inv_dir, distance)
            } else {
                true
            }
        }
    }

    pub fn trace_bullet_path(&self, start: Vec3, end: Vec3) -> Vec<BulletTraceHit> {
        let dir = end - start;
        let max_t = dir.length();
        if max_t <= f32::EPSILON {
            return Vec::new();
        }

        let direction = dir / max_t;
        let inv_dir = 1.0 / direction;
        let mut hits = Vec::new();
        if let Some(root) = self.root {
            self.collect_segment_hits(root, start, direction, inv_dir, max_t, &mut hits);
            hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        }

        hits
    }

    pub fn trace_bullet_path_optimized(&self, start: Vec3, end: Vec3, penetration_only: bool) -> Vec<BulletTraceHit> {
        let dir = end - start;
        let max_t = dir.length();
        if max_t <= f32::EPSILON {
            return Vec::new();
        }

        let direction = dir / max_t;
        let inv_dir = 1.0 / direction;
        let mut hits = Vec::new();

        let root = if penetration_only {
            self.root_penetrable
        } else {
            self.root_solid
        };

        if let Some(root) = root {
            self.collect_segment_hits(root, start, direction, inv_dir, max_t, &mut hits);
            hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        }

        hits
    }

    pub fn first_hit(&self, start: Vec3, end: Vec3) -> Option<BulletTraceHit> {
        self.trace_bullet_path(start, end).into_iter().next()
    }

    pub fn first_surface_likely_penetrable(
        &self,
        start: Vec3,
        end: Vec3,
        max_surface_thickness: f32,
    ) -> bool {
        let hits = self.trace_bullet_path(start, end);
        if hits.is_empty() {
            return false;
        }

        let first = hits[0];
        if first.penetration == PenetrationClass::Penetrable {
            return true;
        }

        let mut second_dist = None;
        for hit in hits.iter().skip(1) {
            if (hit.distance - first.distance).abs() > 0.75 {
                second_dist = Some(hit.distance);
                break;
            }
        }

        let Some(second_dist) = second_dist else {
            return false;
        };

        let surface_thickness = second_dist - first.distance;
        surface_thickness <= max_surface_thickness
    }

    pub fn trace_penetration(
        &self,
        start: Vec3,
        end: Vec3,
        max_surface_thickness: f32,
    ) -> Option<PenetrationTraceResult> {
        let hits = self.trace_bullet_path(start, end);
        let first_hit = *hits.first()?;

        const HIT_GROUP_EPSILON: f32 = 0.75;

        let mut grouped_hits: Vec<BulletTraceHit> = Vec::new();
        for hit in hits {
            if let Some(last) = grouped_hits.last_mut()
                && (hit.distance - last.distance).abs() <= HIT_GROUP_EPSILON
            {
                if last.penetration != PenetrationClass::Penetrable {
                    continue;
                }
                if hit.penetration != PenetrationClass::Penetrable {
                    *last = hit;
                }
                continue;
            }
            grouped_hits.push(hit);
        }

        if grouped_hits.is_empty() {
            return None;
        }

        let mut furthest_penetrated_distance = first_hit.distance;
        let mut penetrable = false;
        let mut index = 0;

        while index + 1 < grouped_hits.len() {
            let entry_hit = grouped_hits[index];
            let exit_hit = grouped_hits[index + 1];

            let surface_thickness = exit_hit.distance - entry_hit.distance;
            if surface_thickness > max_surface_thickness {
                break;
            }

            penetrable = true;
            furthest_penetrated_distance = furthest_penetrated_distance.max(exit_hit.distance);
            index += 2;
        }

        Some(PenetrationTraceResult {
            first_hit,
            penetrable,
            penetration_depth: (furthest_penetrated_distance - first_hit.distance).max(0.0),
        })
    }

    pub fn can_penetrate_to_point(
        &self,
        start: Vec3,
        end: Vec3,
        max_surface_thickness: f32,
    ) -> bool {
        let distance = end.distance(start);
        if distance <= f32::EPSILON {
            return true;
        }

        if self.has_line_of_sight(start, end) {
            return true;
        }

        let Some(trace) = self.trace_penetration(start, end, max_surface_thickness) else {
            return false;
        };

        if !trace.penetrable {
            return false;
        }

        let furthest_penetrated = trace.first_hit.distance + trace.penetration_depth;
        furthest_penetrated + 0.75 >= distance
    }

    pub fn can_penetrate_to_point_penetration_only(
        &self,
        start: Vec3,
        end: Vec3,
        max_surface_thickness: f32,
    ) -> bool {
        let distance = end.distance(start);
        if distance <= f32::EPSILON {
            return true;
        }

        let Some(trace) = self.trace_penetration(start, end, max_surface_thickness) else {
            return false;
        };

        if !trace.penetrable {
            return false;
        }

        let furthest_penetrated = trace.first_hit.distance + trace.penetration_depth;
        furthest_penetrated + 0.75 >= distance
    }

    fn segment_intersect_node(
        &self,
        node_idx: usize,
        origin: Vec3,
        direction: Vec3,
        inv_dir: Vec3,
        max_t: f32,
    ) -> bool {
        let node = &self.nodes[node_idx];

        if !node.aabb().ray_intersect(origin, inv_dir, max_t) {
            return false;
        }

        match node {
            BvhNode::Leaf { primitives, .. } => {
                for &idx in primitives {
                    if let Some((t, _, _)) = self.triangles[idx].ray_intersect(origin, direction)
                        && t >= 0.0
                        && t <= max_t
                    {
                        return true;
                    }
                }
                false
            }
            BvhNode::Branch { left, right, .. } => {
                self.segment_intersect_node(*left, origin, direction, inv_dir, max_t)
                    || self.segment_intersect_node(*right, origin, direction, inv_dir, max_t)
            }
        }
    }

    fn collect_segment_hits(
        &self,
        node_idx: usize,
        origin: Vec3,
        direction: Vec3,
        inv_dir: Vec3,
        max_t: f32,
        hits: &mut Vec<BulletTraceHit>,
    ) {
        let node = &self.nodes[node_idx];
        if !node.aabb().ray_intersect(origin, inv_dir, max_t) {
            return;
        }

        match node {
            BvhNode::Leaf { primitives, .. } => {
                for &idx in primitives {
                    let Some((t, _, _)) = self.triangles[idx].ray_intersect(origin, direction)
                    else {
                        continue;
                    };
                    if !(0.0..=max_t).contains(&t) {
                        continue;
                    }
                    let position = origin + direction * t;
                    hits.push(BulletTraceHit {
                        distance: t,
                        position,
                        penetration: self.triangles[idx].penetration(),
                    });
                }
            }
            BvhNode::Branch { left, right, .. } => {
                self.collect_segment_hits(*left, origin, direction, inv_dir, max_t, hits);
                self.collect_segment_hits(*right, origin, direction, inv_dir, max_t, hits);
            }
        }
    }

    #[allow(unused)]
    pub fn triangles_near(&self, position: Vec3, radius: f32) -> Vec<&Triangle> {
        let mut result = Vec::new();
        if let Some(root) = self.root {
            self.collect_triangles_near(root, position, radius, &mut result);
        }
        result
    }

    #[allow(unused)]
    pub fn aabbs_near(&self, position: Vec3, radius: f32) -> Vec<&Aabb> {
        let mut result = Vec::new();
        if let Some(root) = self.root {
            self.collect_aabbs_near(root, position, radius, &mut result);
        }
        result
    }

    #[allow(unused)]
    fn collect_triangles_near<'a>(
        &'a self,
        node_idx: usize,
        position: Vec3,
        radius: f32,
        result: &mut Vec<&'a Triangle>,
    ) {
        let node = &self.nodes[node_idx];
        let aabb = node.aabb();

        if !self.sphere_aabb_intersect(position, radius, aabb) {
            return;
        }

        match node {
            BvhNode::Leaf { primitives, .. } => {
                for &idx in primitives {
                    let tri = &self.triangles[idx];
                    if (tri.centroid() - position).length() <= radius {
                        result.push(tri);
                    }
                }
            }
            BvhNode::Branch { left, right, .. } => {
                self.collect_triangles_near(*left, position, radius, result);
                self.collect_triangles_near(*right, position, radius, result);
            }
        }
    }

    #[allow(unused)]
    fn collect_aabbs_near<'a>(
        &'a self,
        node_idx: usize,
        position: Vec3,
        radius: f32,
        result: &mut Vec<&'a Aabb>,
    ) {
        let node = &self.nodes[node_idx];
        let aabb = node.aabb();

        if !self.sphere_aabb_intersect(position, radius, aabb) {
            return;
        }

        if (aabb.centroid() - position).length() <= radius {
            result.push(aabb);
        }

        if let BvhNode::Branch { left, right, .. } = node {
            self.collect_aabbs_near(*left, position, radius, result);
            self.collect_aabbs_near(*right, position, radius, result);
        }
    }

    #[allow(unused)]
    fn sphere_aabb_intersect(&self, sphere_center: Vec3, sphere_radius: f32, aabb: &Aabb) -> bool {
        let closest_point = sphere_center.clamp(aabb.min, aabb.max);
        let distance_sq = (sphere_center - closest_point).length_squared();
        distance_sq <= sphere_radius * sphere_radius
    }
}

impl BvhNode {
    fn aabb(&self) -> &Aabb {
        match self {
            BvhNode::Branch { aabb, .. } => aabb,
            BvhNode::Leaf { aabb, .. } => aabb,
        }
    }
}
