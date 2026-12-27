use super::*;

/// Timings for a synchronous sequence of direct Tensix launches.
#[derive(Debug, Default, Clone, Copy)]
pub struct SequenceReport {
    /// First signal to final acknowledgement. Zero for an empty sequence.
    pub elapsed: Duration,
    /// Sum of individual intervals, without intermediate host work.
    pub active: Duration,
    pub launches: usize,
    /// Number of successful prepare_kernel calls within this scope.
    pub preparations: usize,
    /// Sum over successful launches and prepare_kernel calls. code and
    /// arguments are part of setup. Reusing an image only charges staging
    /// once, even when it runs repeatedly.
    pub phases: LaunchStats,
    /// Includes allocation, loading the first image and reading counters.
    pub host: Duration,
    /// Changes to the session's counters over the entire closure.
    pub traffic: Traffic,
}

pub(super) struct Sequence {
    host: Instant,
    first: Option<Instant>,
    initial: Traffic,
    report: SequenceReport,
}
impl Sequence {
    pub(super) fn prepared(&mut self, delta: &LaunchStats) {
        self.report.preparations += 1;
        self.report.phases.setup += delta.setup;
        self.report.phases.windows += delta.windows;
        self.report.phases.routing += delta.routing;
        self.report.phases.completion += delta.completion;
        self.report.phases.code += delta.code;
        self.report.phases.arguments += delta.arguments;
    }
    pub(super) fn record(&mut self, start: Instant, end: Instant, delta: &LaunchStats) {
        self.report.elapsed = end.duration_since(*self.first.get_or_insert(start));
        self.report.active += end.duration_since(start);
        self.report.launches += 1;
        let p = &mut self.report.phases;
        p.setup += delta.setup;
        p.windows += delta.windows;
        p.routing += delta.routing;
        p.completion += delta.completion;
        p.release += delta.release;
        p.signal += delta.signal;
        p.wait += delta.wait;
        p.counters += delta.counters;
        p.reset += delta.reset;
        p.code += delta.code;
        p.arguments += delta.arguments;
    }
    fn finish(mut self, t: Traffic) -> SequenceReport {
        self.report.host = self.host.elapsed();
        let b = self.initial;
        self.report.traffic = Traffic {
            probes: t.probes - b.probes,
            probe_code: t.probe_code - b.probe_code,
            code: t.code - b.code,
            arguments: t.arguments - b.arguments,
            status: t.status - b.status,
            upload: t.upload - b.upload,
            download: t.download - b.download,
            upload_time: t.upload_time - b.upload_time,
            download_time: t.download_time - b.download_time,
        };
        self.report
    }
}
impl Device {
    /// Aggregate synchronous direct launches, including prepared kernels
    /// created inside the closure. Nested scopes are independent.
    pub fn measure_tensix<T>(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<(T, SequenceReport)> {
        struct Scope<'a>(Option<&'a mut Device>);
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                if let Some(d) = self.0.take() {
                    d.sequences.pop();
                }
            }
        }
        self.healthy()?;
        self.begin_sequence();
        let mut scope = Scope(Some(self));
        let output = run(scope.0.as_deref_mut().unwrap())?;
        let device = scope.0.take().unwrap();
        if device.sequences.is_empty() {
            return Err(Error::other("device changed while measuring launches"));
        }
        Ok((output, device.finish_sequence()))
    }
    pub(crate) fn begin_sequence(&mut self) {
        self.sequences.push(Sequence {
            host: Instant::now(),
            first: None,
            initial: self.traffic,
            report: SequenceReport::default(),
        });
    }
    pub(crate) fn finish_sequence(&mut self) -> SequenceReport {
        self.sequences
            .pop()
            .expect("missing sequence")
            .finish(self.traffic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn between_launches() {
        let at = |us| Instant(Duration::from_micros(us));
        let mut s = Sequence {
            host: Instant::now(),
            first: None,
            initial: Traffic::default(),
            report: SequenceReport::default(),
        };
        s.prepared(&LaunchStats {
            setup: Duration::from_micros(3),
            code: Duration::from_micros(2),
            ..LaunchStats::default()
        });
        s.record(
            at(8),
            at(11),
            &LaunchStats {
                wait: Duration::from_micros(3),
                ..LaunchStats::default()
            },
        );
        s.record(
            at(19),
            at(24),
            &LaunchStats {
                wait: Duration::from_micros(5),
                ..LaunchStats::default()
            },
        );
        let r = s.finish(Traffic {
            code: 64,
            ..Traffic::default()
        });
        assert_eq!(r.elapsed, Duration::from_micros(16));
        assert_eq!(r.active, Duration::from_micros(8));
        assert_eq!(r.phases.wait, r.active);
        assert_eq!(r.preparations, 1);
        assert_eq!(r.phases.setup, Duration::from_micros(3));
        assert_eq!(r.launches, 2);
        assert_eq!(r.traffic.code, 64);
    }

    #[test]
    fn replacement_charges_code_without_full_preparation() {
        let start = Instant::now();
        let mut sequence = Sequence {
            host: start,
            first: None,
            initial: Traffic {
                code: 1024,
                ..Traffic::default()
            },
            report: SequenceReport::default(),
        };
        let patch = Duration::from_micros(2);
        sequence.record(
            start,
            start,
            &LaunchStats {
                setup: patch,
                code: patch,
                ..LaunchStats::default()
            },
        );
        sequence.record(start, start, &LaunchStats::default());
        let report = sequence.finish(Traffic {
            code: 1152,
            ..Traffic::default()
        });
        assert_eq!((report.launches, report.preparations), (2, 0));
        assert_eq!(report.phases.code, patch);
        assert_eq!(report.traffic.code, 128);
    }
}
