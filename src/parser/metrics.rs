use std::time::{Duration, Instant};

/// Performance tracking for map parsing and BVH building.
#[derive(Debug, Clone)]
pub struct ParseMetrics {
    pub map_name: String,
    pub total_duration: Duration,
    pub dmx_parse_duration: Duration,
    pub bvh_build_duration: Duration,
    pub total_triangles: usize,
    pub solid_triangles: usize,
    pub penetrable_triangles: usize,
    pub unknown_triangles: usize,
    pub total_nodes: usize,
}

impl ParseMetrics {
    pub fn new(map_name: String) -> Self {
        Self {
            map_name,
            total_duration: Duration::ZERO,
            dmx_parse_duration: Duration::ZERO,
            bvh_build_duration: Duration::ZERO,
            total_triangles: 0,
            solid_triangles: 0,
            penetrable_triangles: 0,
            unknown_triangles: 0,
            total_nodes: 0,
        }
    }

    pub fn log_summary(&self) {
        let penetration_rate = if self.total_triangles > 0 {
            (self.penetrable_triangles as f32 / self.total_triangles as f32) * 100.0
        } else {
            0.0
        };

        utils::log::info!(
            "Parse metrics for {}: {}ms total (dmx:{}ms bvh:{}ms) | triangles: {} (solid:{} penet:{:.1}% unknown:{}) | nodes: {}",
            self.map_name,
            self.total_duration.as_millis(),
            self.dmx_parse_duration.as_millis(),
            self.bvh_build_duration.as_millis(),
            self.total_triangles,
            self.solid_triangles,
            penetration_rate,
            self.unknown_triangles,
            self.total_nodes,
        );
    }
}

pub struct ParseTimer {
    start: Instant,
}

impl ParseTimer {
    pub fn start() -> Self {
        Self {
            start: Instant::now(),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
}

/// Query performance statistics accumulated at runtime.
#[derive(Debug, Clone, Default)]
pub struct QueryStats {
    pub total_queries: u64,
    pub total_query_time: Duration,
    pub avg_query_time_us: f32,
}

impl QueryStats {
    pub fn record_query(&mut self, duration: Duration) {
        self.total_queries += 1;
        self.total_query_time += duration;
        self.avg_query_time_us =
            (self.total_query_time.as_micros() as f32) / (self.total_queries as f32);
    }

    pub fn log_summary(&self) {
        if self.total_queries == 0 {
            return;
        }
        utils::log::debug!(
            "Query stats: {} queries, avg {:.2}µs, {} total",
            self.total_queries,
            self.avg_query_time_us,
            self.total_query_time.as_millis()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_creation() {
        let metrics = ParseMetrics::new("test_map".to_string());
        assert_eq!(metrics.map_name, "test_map");
        assert_eq!(metrics.total_triangles, 0);
    }

    #[test]
    fn test_query_stats() {
        let mut stats = QueryStats::default();
        stats.record_query(Duration::from_micros(100));
        stats.record_query(Duration::from_micros(200));

        assert_eq!(stats.total_queries, 2);
        assert!((stats.avg_query_time_us - 150.0).abs() < 0.1);
    }
}
