//! Deterministic, hardware-free timeline compilation and scheduling.
//!
//! The scheduler deliberately produces due GPIO transitions without applying
//! them. A later hardware backend can consume the transitions atomically after
//! protocol, ownership, and safety checks have succeeded.

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineStep {
    pub offset_ns: u64,
    pub set_mask: u64,
    pub clear_mask: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineLimits {
    pub max_steps: usize,
    pub max_duration_ns: u64,
    pub allowed_gpio_mask: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledTimeline {
    steps: Vec<TimelineStep>,
}

impl CompiledTimeline {
    pub fn compile(
        steps: impl IntoIterator<Item = TimelineStep>,
        limits: TimelineLimits,
    ) -> Result<Self, TimelineError> {
        let steps: Vec<_> = steps.into_iter().collect();
        if steps.is_empty() {
            return Err(TimelineError::Empty);
        }
        if steps.len() > limits.max_steps {
            return Err(TimelineError::TooManySteps {
                actual: steps.len(),
                maximum: limits.max_steps,
            });
        }

        let mut previous = None;
        for (index, step) in steps.iter().enumerate() {
            if step.offset_ns > limits.max_duration_ns {
                return Err(TimelineError::DurationExceeded {
                    offset_ns: step.offset_ns,
                    maximum_ns: limits.max_duration_ns,
                });
            }
            if previous.is_some_and(|offset| step.offset_ns < offset) {
                return Err(TimelineError::OutOfOrder { index });
            }
            let overlap = step.set_mask & step.clear_mask;
            if overlap != 0 {
                return Err(TimelineError::ConflictingMasks { index, overlap });
            }
            let outside = (step.set_mask | step.clear_mask) & !limits.allowed_gpio_mask;
            if outside != 0 {
                return Err(TimelineError::GpioOutsideAllowlist { index, outside });
            }
            previous = Some(step.offset_ns);
        }

        Ok(Self { steps })
    }

    pub fn steps(&self) -> &[TimelineStep] {
        &self.steps
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TimelineError {
    #[error("timeline must contain at least one step")]
    Empty,
    #[error("timeline contains {actual} steps; maximum is {maximum}")]
    TooManySteps { actual: usize, maximum: usize },
    #[error("timeline step {index} is earlier than its predecessor")]
    OutOfOrder { index: usize },
    #[error("timeline step {index} sets and clears the same GPIO bits: {overlap:#x}")]
    ConflictingMasks { index: usize, overlap: u64 },
    #[error("timeline step {index} uses GPIO bits outside the allowlist: {outside:#x}")]
    GpioOutsideAllowlist { index: usize, outside: u64 },
    #[error("timeline offset {offset_ns} ns exceeds maximum {maximum_ns} ns")]
    DurationExceeded { offset_ns: u64, maximum_ns: u64 },
    #[error("start time and timeline offset overflow u64 nanoseconds")]
    TimestampOverflow,
    #[error("a timeline is already active")]
    Busy,
}

#[derive(Debug, Clone)]
struct ActiveTimeline {
    start_ns: u64,
    next_step: usize,
    timeline: CompiledTimeline,
}

#[derive(Debug, Default)]
pub struct DeterministicScheduler {
    active: Option<ActiveTimeline>,
}

impl DeterministicScheduler {
    pub fn start(
        &mut self,
        timeline: CompiledTimeline,
        start_ns: u64,
    ) -> Result<(), TimelineError> {
        if self.active.is_some() {
            return Err(TimelineError::Busy);
        }
        if timeline
            .steps
            .last()
            .is_some_and(|step| start_ns.checked_add(step.offset_ns).is_none())
        {
            return Err(TimelineError::TimestampOverflow);
        }
        self.active = Some(ActiveTimeline {
            start_ns,
            next_step: 0,
            timeline,
        });
        Ok(())
    }

    pub fn drain_due(&mut self, now_ns: u64) -> Vec<TimelineStep> {
        let Some(active) = self.active.as_mut() else {
            return Vec::new();
        };
        let elapsed = now_ns.saturating_sub(active.start_ns);
        let first = active.next_step;
        while active
            .timeline
            .steps
            .get(active.next_step)
            .is_some_and(|step| step.offset_ns <= elapsed)
        {
            active.next_step += 1;
        }
        let due = active.timeline.steps[first..active.next_step].to_vec();
        if active.next_step == active.timeline.steps.len() {
            self.active = None;
        }
        due
    }

    pub fn cancel(&mut self) -> bool {
        self.active.take().is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.active.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPIO_4_5: u64 = (1 << 4) | (1 << 5);

    fn limits() -> TimelineLimits {
        TimelineLimits {
            max_steps: 4,
            max_duration_ns: 1_000,
            allowed_gpio_mask: GPIO_4_5,
        }
    }

    fn compile(steps: &[TimelineStep]) -> Result<CompiledTimeline, TimelineError> {
        CompiledTimeline::compile(steps.iter().copied(), limits())
    }

    #[test]
    fn scheduler_releases_steps_only_when_due_and_preserves_equal_offset_order() {
        let timeline = compile(&[
            TimelineStep {
                offset_ns: 10,
                set_mask: 1 << 4,
                clear_mask: 0,
            },
            TimelineStep {
                offset_ns: 20,
                set_mask: 1 << 5,
                clear_mask: 0,
            },
            TimelineStep {
                offset_ns: 20,
                set_mask: 0,
                clear_mask: 1 << 4,
            },
        ])
        .unwrap();
        let expected = timeline.steps().to_vec();
        let mut scheduler = DeterministicScheduler::default();
        scheduler.start(timeline, 100).unwrap();

        assert!(scheduler.drain_due(109).is_empty());
        assert_eq!(scheduler.drain_due(110), expected[0..1]);
        assert_eq!(scheduler.drain_due(120), expected[1..3]);
        assert!(!scheduler.is_busy());
    }

    #[test]
    fn cancel_discards_remaining_steps() {
        let timeline = compile(&[TimelineStep {
            offset_ns: 10,
            set_mask: 1 << 4,
            clear_mask: 0,
        }])
        .unwrap();
        let mut scheduler = DeterministicScheduler::default();
        scheduler.start(timeline, 100).unwrap();
        assert!(scheduler.cancel());
        assert!(!scheduler.cancel());
        assert!(scheduler.drain_due(1_000).is_empty());
    }

    #[test]
    fn compiler_rejects_non_atomic_or_unbounded_timelines() {
        assert_eq!(compile(&[]), Err(TimelineError::Empty));
        assert!(matches!(
            compile(&[TimelineStep {
                offset_ns: 0,
                set_mask: 1 << 4,
                clear_mask: 1 << 4,
            }]),
            Err(TimelineError::ConflictingMasks { .. })
        ));
        assert!(matches!(
            compile(&[TimelineStep {
                offset_ns: 0,
                set_mask: 1 << 6,
                clear_mask: 0,
            }]),
            Err(TimelineError::GpioOutsideAllowlist { .. })
        ));
        assert!(matches!(
            compile(&[
                TimelineStep {
                    offset_ns: 2,
                    set_mask: 0,
                    clear_mask: 0,
                },
                TimelineStep {
                    offset_ns: 1,
                    set_mask: 0,
                    clear_mask: 0,
                },
            ]),
            Err(TimelineError::OutOfOrder { index: 1 })
        ));
    }

    #[test]
    fn failed_start_leaves_scheduler_idle() {
        let timeline = compile(&[TimelineStep {
            offset_ns: 10,
            set_mask: 1 << 4,
            clear_mask: 0,
        }])
        .unwrap();
        let mut scheduler = DeterministicScheduler::default();
        assert_eq!(
            scheduler.start(timeline, u64::MAX - 5),
            Err(TimelineError::TimestampOverflow)
        );
        assert!(!scheduler.is_busy());
    }
}
