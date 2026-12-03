use std::time::Instant;

pub(crate) struct LoadTimer {
    scope: &'static str,
    started: Instant,
    enabled: bool,
}

impl LoadTimer {
    pub(crate) fn new(scope: &'static str) -> Self {
        Self {
            scope,
            started: Instant::now(),
            enabled: std::env::var_os("PDVIM_TRACE_LOAD").is_some(),
        }
    }

    pub(crate) fn mark(&self, stage: &str) {
        if self.enabled {
            eprintln!(
                "pdvim load [{}]: {stage} at {:.2} ms",
                self.scope,
                self.started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}
