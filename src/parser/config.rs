/// Configuration for map parsing batch behavior.
#[derive(Debug, Clone)]
pub struct ParsingConfig {
    /// Number of maps to parse in parallel.
    /// If 0, uses half the available CPU cores.
    pub parallel_batch_size: usize,

    /// Timeout per map in seconds.
    pub parse_timeout_secs: u64,

    /// Maximum number of retries per failed map.
    pub max_retries: u32,

    /// Enable metrics logging.
    pub log_metrics: bool,

    /// Enable per-map validation.
    pub validate_maps: bool,
}

impl Default for ParsingConfig {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);

        Self {
            parallel_batch_size: (cpus / 2).max(1),
            parse_timeout_secs: 60,
            max_retries: 2,
            log_metrics: true,
            validate_maps: false,
        }
    }
}

impl ParsingConfig {
    pub fn aggressive() -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);

        Self {
            parallel_batch_size: cpus,
            parse_timeout_secs: 120,
            max_retries: 1,
            log_metrics: true,
            validate_maps: true,
        }
    }

    pub fn conservative() -> Self {
        Self {
            parallel_batch_size: 1,
            parse_timeout_secs: 30,
            max_retries: 3,
            log_metrics: true,
            validate_maps: false,
        }
    }

    pub fn effective_batch_size(&self) -> usize {
        if self.parallel_batch_size == 0 {
            ParsingConfig::default().parallel_batch_size
        } else {
            self.parallel_batch_size
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = ParsingConfig::default();
        assert!(config.parallel_batch_size > 0);
        assert_eq!(config.parse_timeout_secs, 60);
    }

    #[test]
    fn test_aggressive_config() {
        let config = ParsingConfig::aggressive();
        assert!(config.validate_maps);
        assert!(config.log_metrics);
    }

    #[test]
    fn test_effective_batch_size() {
        let mut config = ParsingConfig::default();
        let default_size = config.effective_batch_size();
        assert!(default_size > 0);

        config.parallel_batch_size = 4;
        assert_eq!(config.effective_batch_size(), 4);
    }
}
