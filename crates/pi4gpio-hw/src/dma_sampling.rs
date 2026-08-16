//! Hardware-free planning model for BCM2711 DMA-paced GPIO sampling.
//!
//! This module deliberately contains no physical addresses, unsafe register
//! access, DMA allocation, or kernel calls. It validates the sampling contract
//! and produces a logical descriptor ring for a future kernel-mediated
//! backend.

use thiserror::Error;

pub const SUPPORTED_SAMPLE_PERIODS_US: [u32; 6] = [1, 2, 4, 5, 8, 10];
pub const DEFAULT_SAMPLE_PERIOD_US: u32 = 5;
pub const DEFAULT_RING_SAMPLES: usize = 4_096;
pub const MIN_RING_SAMPLES: usize = 64;
pub const MAX_RING_SAMPLES: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaPacer {
    Pcm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaChannelPolicy {
    KernelAssigned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaSamplingResource {
    PcmPacer,
    KernelAssignedDmaChannel,
    GpioBank0Read,
}

pub const DMA_SAMPLING_RESOURCES: [DmaSamplingResource; 3] = [
    DmaSamplingResource::PcmPacer,
    DmaSamplingResource::KernelAssignedDmaChannel,
    DmaSamplingResource::GpioBank0Read,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaSamplingConfig {
    pub sample_period_us: u32,
    pub ring_samples: usize,
    pub pacer: DmaPacer,
    pub channel_policy: DmaChannelPolicy,
}

impl Default for DmaSamplingConfig {
    fn default() -> Self {
        Self {
            sample_period_us: DEFAULT_SAMPLE_PERIOD_US,
            ring_samples: DEFAULT_RING_SAMPLES,
            pacer: DmaPacer::Pcm,
            channel_policy: DmaChannelPolicy::KernelAssigned,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmaSamplingOperation {
    CaptureGpioBank0 { ring_slot: usize },
    PaceWithPcmDreq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogicalDmaDescriptor {
    pub operation: DmaSamplingOperation,
    pub next_descriptor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledDmaSamplingPlan {
    config: DmaSamplingConfig,
    descriptors: Vec<LogicalDmaDescriptor>,
}

impl CompiledDmaSamplingPlan {
    pub fn compile(config: DmaSamplingConfig) -> Result<Self, DmaSamplingError> {
        if !SUPPORTED_SAMPLE_PERIODS_US.contains(&config.sample_period_us) {
            return Err(DmaSamplingError::UnsupportedSamplePeriod {
                requested_us: config.sample_period_us,
            });
        }
        if !(MIN_RING_SAMPLES..=MAX_RING_SAMPLES).contains(&config.ring_samples) {
            return Err(DmaSamplingError::RingSamplesOutOfRange {
                actual: config.ring_samples,
                minimum: MIN_RING_SAMPLES,
                maximum: MAX_RING_SAMPLES,
            });
        }
        if !config.ring_samples.is_power_of_two() {
            return Err(DmaSamplingError::RingSamplesNotPowerOfTwo {
                actual: config.ring_samples,
            });
        }

        let descriptor_count = config
            .ring_samples
            .checked_mul(2)
            .ok_or(DmaSamplingError::DescriptorCountOverflow)?;
        let mut descriptors = Vec::with_capacity(descriptor_count);
        for ring_slot in 0..config.ring_samples {
            let capture_index = ring_slot * 2;
            let pace_index = capture_index + 1;
            let next_capture = if pace_index + 1 == descriptor_count {
                0
            } else {
                pace_index + 1
            };
            descriptors.push(LogicalDmaDescriptor {
                operation: DmaSamplingOperation::CaptureGpioBank0 { ring_slot },
                next_descriptor: pace_index,
            });
            descriptors.push(LogicalDmaDescriptor {
                operation: DmaSamplingOperation::PaceWithPcmDreq,
                next_descriptor: next_capture,
            });
        }

        Ok(Self {
            config,
            descriptors,
        })
    }

    pub fn config(&self) -> DmaSamplingConfig {
        self.config
    }

    pub fn descriptors(&self) -> &[LogicalDmaDescriptor] {
        &self.descriptors
    }

    pub fn coverage_us(&self) -> u64 {
        self.config.ring_samples as u64 * self.config.sample_period_us as u64
    }

    pub fn required_resources(&self) -> &'static [DmaSamplingResource] {
        &DMA_SAMPLING_RESOURCES
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaSampleClock {
    start_tick_us: u32,
    sample_period_us: u32,
}

impl DmaSampleClock {
    pub fn from_plan(plan: &CompiledDmaSamplingPlan, start_tick_us: u32) -> Self {
        Self {
            start_tick_us,
            sample_period_us: plan.config.sample_period_us,
        }
    }

    pub fn tick_for_sequence(self, sequence: u64) -> u32 {
        self.start_tick_us
            .wrapping_add((sequence as u32).wrapping_mul(self.sample_period_us))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedGpioSample {
    pub sequence: u64,
    pub tick: u32,
    pub level: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DmaSampleCursor {
    next_sequence: u64,
}

impl DmaSampleCursor {
    pub fn new(next_sequence: u64) -> Self {
        Self { next_sequence }
    }

    pub fn next_sequence(self) -> u64 {
        self.next_sequence
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmaSampleRingModel {
    levels: Vec<u32>,
    producer_sequence: u64,
}

impl DmaSampleRingModel {
    pub fn new(plan: &CompiledDmaSamplingPlan) -> Self {
        Self {
            levels: vec![0; plan.config.ring_samples],
            producer_sequence: 0,
        }
    }

    pub fn push_level(&mut self, level: u32) -> Result<u64, DmaSamplingError> {
        let sequence = self.producer_sequence;
        let next_sequence = sequence
            .checked_add(1)
            .ok_or(DmaSamplingError::SequenceOverflow)?;
        let slot = sequence as usize & (self.levels.len() - 1);
        self.levels[slot] = level;
        self.producer_sequence = next_sequence;
        Ok(sequence)
    }

    pub fn producer_sequence(&self) -> u64 {
        self.producer_sequence
    }

    pub fn drain(
        &self,
        cursor: &mut DmaSampleCursor,
        clock: DmaSampleClock,
        max_samples: usize,
    ) -> Result<Vec<TimedGpioSample>, DmaSamplingError> {
        if cursor.next_sequence > self.producer_sequence {
            return Err(DmaSamplingError::CursorAhead {
                cursor: cursor.next_sequence,
                producer: self.producer_sequence,
            });
        }
        let available = self.producer_sequence - cursor.next_sequence;
        let capacity = self.levels.len() as u64;
        if available > capacity {
            return Err(DmaSamplingError::RingOverrun {
                missed: available - capacity,
                oldest_available: self.producer_sequence - capacity,
            });
        }

        let count = available.min(max_samples as u64);
        let mut samples = Vec::with_capacity(count as usize);
        for sequence in cursor.next_sequence..cursor.next_sequence + count {
            let slot = sequence as usize & (self.levels.len() - 1);
            samples.push(TimedGpioSample {
                sequence,
                tick: clock.tick_for_sequence(sequence),
                level: self.levels[slot],
            });
        }
        cursor.next_sequence += count;
        Ok(samples)
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DmaSamplingError {
    #[error("sample period {requested_us} us is unsupported")]
    UnsupportedSamplePeriod { requested_us: u32 },
    #[error("ring contains {actual} samples; supported range is {minimum}..={maximum}")]
    RingSamplesOutOfRange {
        actual: usize,
        minimum: usize,
        maximum: usize,
    },
    #[error("ring sample count {actual} is not a power of two")]
    RingSamplesNotPowerOfTwo { actual: usize },
    #[error("logical DMA descriptor count overflowed usize")]
    DescriptorCountOverflow,
    #[error("DMA sample sequence overflowed u64")]
    SequenceOverflow,
    #[error("sample cursor {cursor} is ahead of producer {producer}")]
    CursorAhead { cursor: u64, producer: u64 },
    #[error("DMA sample ring overran; {missed} samples were lost, oldest available is {oldest_available}")]
    RingOverrun { missed: u64, oldest_available: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_plan() -> CompiledDmaSamplingPlan {
        CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
            ring_samples: MIN_RING_SAMPLES,
            ..DmaSamplingConfig::default()
        })
        .unwrap()
    }

    #[test]
    fn default_plan_is_pcm_paced_at_five_microseconds() {
        let plan = CompiledDmaSamplingPlan::compile(DmaSamplingConfig::default()).unwrap();

        assert_eq!(plan.config().sample_period_us, 5);
        assert_eq!(plan.config().pacer, DmaPacer::Pcm);
        assert_eq!(
            plan.config().channel_policy,
            DmaChannelPolicy::KernelAssigned
        );
        assert_eq!(plan.coverage_us(), 20_480);
        assert_eq!(plan.required_resources(), DMA_SAMPLING_RESOURCES);
    }

    #[test]
    fn logical_descriptors_capture_then_pace_and_wrap() {
        let plan = small_plan();
        let descriptors = plan.descriptors();

        assert_eq!(descriptors.len(), MIN_RING_SAMPLES * 2);
        assert_eq!(
            descriptors[0],
            LogicalDmaDescriptor {
                operation: DmaSamplingOperation::CaptureGpioBank0 { ring_slot: 0 },
                next_descriptor: 1,
            }
        );
        assert_eq!(
            descriptors[1],
            LogicalDmaDescriptor {
                operation: DmaSamplingOperation::PaceWithPcmDreq,
                next_descriptor: 2,
            }
        );
        assert_eq!(descriptors.last().unwrap().next_descriptor, 0);
    }

    #[test]
    fn invalid_period_and_ring_sizes_are_rejected_before_allocation() {
        for sample_period_us in SUPPORTED_SAMPLE_PERIODS_US {
            assert!(CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
                sample_period_us,
                ring_samples: MIN_RING_SAMPLES,
                ..DmaSamplingConfig::default()
            })
            .is_ok());
        }
        assert!(matches!(
            CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
                sample_period_us: 3,
                ..DmaSamplingConfig::default()
            }),
            Err(DmaSamplingError::UnsupportedSamplePeriod { requested_us: 3 })
        ));
        assert!(matches!(
            CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
                ring_samples: MIN_RING_SAMPLES - 1,
                ..DmaSamplingConfig::default()
            }),
            Err(DmaSamplingError::RingSamplesOutOfRange { .. })
        ));
        assert!(matches!(
            CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
                ring_samples: MIN_RING_SAMPLES + 1,
                ..DmaSamplingConfig::default()
            }),
            Err(DmaSamplingError::RingSamplesNotPowerOfTwo { .. })
        ));
    }

    #[test]
    fn sample_clock_preserves_u32_tick_wrap() {
        let plan = small_plan();
        let clock = DmaSampleClock::from_plan(&plan, u32::MAX - 4);

        assert_eq!(clock.tick_for_sequence(0), u32::MAX - 4);
        assert_eq!(clock.tick_for_sequence(1), 0);
        assert_eq!(clock.tick_for_sequence(2), 5);
    }

    #[test]
    fn ring_drains_bounded_ordered_batches() {
        let plan = small_plan();
        let clock = DmaSampleClock::from_plan(&plan, 100);
        let mut ring = DmaSampleRingModel::new(&plan);
        for level in [1, 3, 2] {
            ring.push_level(level).unwrap();
        }
        let mut cursor = DmaSampleCursor::default();

        assert_eq!(
            ring.drain(&mut cursor, clock, 2).unwrap(),
            [
                TimedGpioSample {
                    sequence: 0,
                    tick: 100,
                    level: 1,
                },
                TimedGpioSample {
                    sequence: 1,
                    tick: 105,
                    level: 3,
                },
            ]
        );
        assert_eq!(cursor.next_sequence(), 2);
        assert_eq!(ring.drain(&mut cursor, clock, 2).unwrap()[0].level, 2);
    }

    #[test]
    fn overrun_is_explicit_and_does_not_advance_the_cursor() {
        let plan = small_plan();
        let clock = DmaSampleClock::from_plan(&plan, 0);
        let mut ring = DmaSampleRingModel::new(&plan);
        for level in 0..=MIN_RING_SAMPLES as u32 {
            ring.push_level(level).unwrap();
        }
        let mut cursor = DmaSampleCursor::default();

        assert_eq!(
            ring.drain(&mut cursor, clock, MIN_RING_SAMPLES),
            Err(DmaSamplingError::RingOverrun {
                missed: 1,
                oldest_available: 1,
            })
        );
        assert_eq!(cursor.next_sequence(), 0);
    }

    #[test]
    fn cursor_ahead_is_rejected_without_mutation() {
        let plan = small_plan();
        let clock = DmaSampleClock::from_plan(&plan, 0);
        let ring = DmaSampleRingModel::new(&plan);
        let mut cursor = DmaSampleCursor::new(1);

        assert_eq!(
            ring.drain(&mut cursor, clock, 1),
            Err(DmaSamplingError::CursorAhead {
                cursor: 1,
                producer: 0,
            })
        );
        assert_eq!(cursor.next_sequence(), 1);
    }
}
