//! Versioned, hardware-free contract for a future kernel DMA helper.
//!
//! The fixed-width request and response types model a Linux UAPI with stable
//! ioctl command assignments but without issuing kernel calls.  The fake
//! helper validates atomic resource ownership, read-only ring mapping metadata,
//! producer and consumer positions, overrun shutdown, explicit stop, and
//! file-close cleanup.

use std::mem::size_of;

use thiserror::Error;

use crate::dma_sampling::{
    CompiledDmaSamplingPlan, DmaChannelPolicy, DmaPacer, DmaSampleRingModel, DmaSamplingConfig,
    DmaSamplingError, DmaSamplingResource, DMA_SAMPLING_RESOURCES, MAX_RING_SAMPLES,
    MIN_RING_SAMPLES, SUPPORTED_SAMPLE_PERIODS_US,
};

pub const KERNEL_DMA_ABI_VERSION_V1: u16 = 1;
pub const KERNEL_DMA_SAMPLE_FORMAT_GPIO_BANK0_U32: u32 = 1;
pub const KERNEL_DMA_BUFFER_FLAG_READ_ONLY_MMAP: u32 = 1;

pub const KERNEL_DMA_STATE_RUNNING: u32 = 1;
pub const KERNEL_DMA_STATE_FAULTED: u32 = 2;
pub const KERNEL_DMA_STATE_STOPPED: u32 = 3;

pub const KERNEL_DMA_FAULT_NONE: u32 = 0;
pub const KERNEL_DMA_FAULT_RING_OVERRUN: u32 = 1;

pub const KERNEL_DMA_STOP_REASON_REQUESTED: u32 = 1;
pub const KERNEL_DMA_STOP_REASON_RING_OVERRUN: u32 = 2;
pub const KERNEL_DMA_STOP_REASON_FILE_CLOSED: u32 = 3;

pub const KERNEL_DMA_IOC_MAGIC: u8 = b'4';
pub const KERNEL_DMA_IOC_MAX_NR: u8 = 0x1f;
pub const KERNEL_DMA_IOC_CAPABILITIES_V1_NR: u8 = 0x00;
pub const KERNEL_DMA_IOC_START_V1_NR: u8 = 0x01;
pub const KERNEL_DMA_IOC_STATUS_V1_NR: u8 = 0x02;
pub const KERNEL_DMA_IOC_ACKNOWLEDGE_V1_NR: u8 = 0x03;
pub const KERNEL_DMA_IOC_STOP_V1_NR: u8 = 0x04;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelDmaIoctlCommandV1 {
    Capabilities = KERNEL_DMA_IOC_CAPABILITIES_V1_NR,
    Start = KERNEL_DMA_IOC_START_V1_NR,
    Status = KERNEL_DMA_IOC_STATUS_V1_NR,
    Acknowledge = KERNEL_DMA_IOC_ACKNOWLEDGE_V1_NR,
    Stop = KERNEL_DMA_IOC_STOP_V1_NR,
}

impl KernelDmaIoctlCommandV1 {
    pub fn from_number(number: u8) -> Result<Self, KernelDmaErrno> {
        match number {
            KERNEL_DMA_IOC_CAPABILITIES_V1_NR => Ok(Self::Capabilities),
            KERNEL_DMA_IOC_START_V1_NR => Ok(Self::Start),
            KERNEL_DMA_IOC_STATUS_V1_NR => Ok(Self::Status),
            KERNEL_DMA_IOC_ACKNOWLEDGE_V1_NR => Ok(Self::Acknowledge),
            KERNEL_DMA_IOC_STOP_V1_NR => Ok(Self::Stop),
            _ => Err(KernelDmaErrno::NotTy),
        }
    }
}

/// Hardware-independent ordering contract for releasing a future DMA session.
///
/// These steps deliberately describe safety boundaries rather than BCM2711
/// register operations.  A privileged implementation must complete each step
/// before advancing, and must retain memory and leases when a step fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelDmaStopStep {
    HaltSampleProduction,
    SynchronizeCallbacks,
    RevokeRingMapping,
    FreeCoherentRing,
    ReleaseResources,
}

pub const KERNEL_DMA_STOP_STEPS: [KernelDmaStopStep; 5] = [
    KernelDmaStopStep::HaltSampleProduction,
    KernelDmaStopStep::SynchronizeCallbacks,
    KernelDmaStopStep::RevokeRingMapping,
    KernelDmaStopStep::FreeCoherentRing,
    KernelDmaStopStep::ReleaseResources,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStopState {
    sample_production_running: bool,
    callbacks_synchronized: bool,
    ring_mapping_exposed: bool,
    coherent_ring_allocated: bool,
    resources_leased: bool,
}

impl KernelDmaStopState {
    pub fn active() -> Self {
        Self {
            sample_production_running: true,
            callbacks_synchronized: false,
            ring_mapping_exposed: true,
            coherent_ring_allocated: true,
            resources_leased: true,
        }
    }

    pub fn sample_production_running(self) -> bool {
        self.sample_production_running
    }

    pub fn callbacks_synchronized(self) -> bool {
        self.callbacks_synchronized
    }

    pub fn ring_mapping_exposed(self) -> bool {
        self.ring_mapping_exposed
    }

    pub fn coherent_ring_allocated(self) -> bool {
        self.coherent_ring_allocated
    }

    pub fn resources_leased(self) -> bool {
        self.resources_leased
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelDmaStopSequence {
    next_step: usize,
    state: KernelDmaStopState,
}

impl Default for KernelDmaStopSequence {
    fn default() -> Self {
        Self {
            next_step: 0,
            state: KernelDmaStopState::active(),
        }
    }
}

impl KernelDmaStopSequence {
    pub fn state(&self) -> KernelDmaStopState {
        self.state
    }

    pub fn next_step(&self) -> Option<KernelDmaStopStep> {
        KERNEL_DMA_STOP_STEPS.get(self.next_step).copied()
    }

    pub fn is_complete(&self) -> bool {
        self.next_step == KERNEL_DMA_STOP_STEPS.len()
    }

    pub fn try_advance(
        &mut self,
        step: KernelDmaStopStep,
        operation_succeeded: bool,
    ) -> Result<(), KernelDmaHelperError> {
        let Some(expected) = self.next_step() else {
            return Ok(());
        };
        if step != expected {
            return Err(KernelDmaHelperError::UnexpectedStopStep {
                expected,
                actual: step,
            });
        }
        if !operation_succeeded {
            return Err(KernelDmaHelperError::StopOperationFailed { step });
        }

        match step {
            KernelDmaStopStep::HaltSampleProduction => {
                self.state.sample_production_running = false;
            }
            KernelDmaStopStep::SynchronizeCallbacks => {
                self.state.callbacks_synchronized = true;
            }
            KernelDmaStopStep::RevokeRingMapping => {
                self.state.ring_mapping_exposed = false;
            }
            KernelDmaStopStep::FreeCoherentRing => {
                self.state.coherent_ring_allocated = false;
            }
            KernelDmaStopStep::ReleaseResources => {
                self.state.resources_leased = false;
            }
        }
        self.next_step += 1;
        Ok(())
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaAbiHeader {
    pub abi_version: u16,
    pub struct_size: u16,
    pub flags: u32,
    pub reserved: [u64; 2],
}

impl KernelDmaAbiHeader {
    pub fn v1<T>() -> Self {
        Self {
            abi_version: KERNEL_DMA_ABI_VERSION_V1,
            struct_size: size_of::<T>() as u16,
            flags: 0,
            reserved: [0; 2],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaCapabilitiesRequestV1 {
    pub header: KernelDmaAbiHeader,
    pub reserved: [u64; 4],
}

impl Default for KernelDmaCapabilitiesRequestV1 {
    fn default() -> Self {
        Self {
            header: KernelDmaAbiHeader::v1::<Self>(),
            reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaCapabilitiesV1 {
    pub header: KernelDmaAbiHeader,
    pub sample_format: u32,
    pub minimum_ring_samples: u32,
    pub maximum_ring_samples: u32,
    pub buffer_flags: u32,
    pub supported_periods_mask: u64,
    pub reserved: [u64; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStartRequestV1 {
    pub header: KernelDmaAbiHeader,
    pub sample_period_us: u32,
    pub ring_samples: u32,
    pub sample_format: u32,
    pub reserved0: u32,
    pub client_cookie: u64,
    pub reserved: [u64; 4],
}

impl KernelDmaStartRequestV1 {
    pub fn new(sample_period_us: u32, ring_samples: u32, client_cookie: u64) -> Self {
        Self {
            header: KernelDmaAbiHeader::v1::<Self>(),
            sample_period_us,
            ring_samples,
            sample_format: KERNEL_DMA_SAMPLE_FORMAT_GPIO_BANK0_U32,
            reserved0: 0,
            client_cookie,
            reserved: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStartResponseV1 {
    pub header: KernelDmaAbiHeader,
    pub lease_id: u64,
    pub mmap_token: u64,
    pub ring_bytes: u64,
    pub initial_producer_sequence: u64,
    pub buffer_flags: u32,
    pub reserved0: u32,
    pub reserved: [u64; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaLeaseRequestV1 {
    pub header: KernelDmaAbiHeader,
    pub lease_id: u64,
    pub reserved: [u64; 3],
}

impl KernelDmaLeaseRequestV1 {
    pub fn new(lease_id: u64) -> Self {
        Self {
            header: KernelDmaAbiHeader::v1::<Self>(),
            lease_id,
            reserved: [0; 3],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaAcknowledgeRequestV1 {
    pub header: KernelDmaAbiHeader,
    pub lease_id: u64,
    pub next_consumer_sequence: u64,
    pub reserved: [u64; 3],
}

impl KernelDmaAcknowledgeRequestV1 {
    pub fn new(lease_id: u64, next_consumer_sequence: u64) -> Self {
        Self {
            header: KernelDmaAbiHeader::v1::<Self>(),
            lease_id,
            next_consumer_sequence,
            reserved: [0; 3],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStatusV1 {
    pub header: KernelDmaAbiHeader,
    pub lease_id: u64,
    pub producer_sequence: u64,
    pub consumer_sequence: u64,
    pub client_cookie: u64,
    pub state: u32,
    pub fault: u32,
    pub reserved: [u64; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStopResponseV1 {
    pub header: KernelDmaAbiHeader,
    pub lease_id: u64,
    pub final_producer_sequence: u64,
    pub reason: u32,
    pub already_stopped: u32,
    pub reserved: [u64; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaCapabilitiesIoctlV1 {
    pub request: KernelDmaCapabilitiesRequestV1,
    pub response: KernelDmaCapabilitiesV1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStartIoctlV1 {
    pub request: KernelDmaStartRequestV1,
    pub response: KernelDmaStartResponseV1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStatusIoctlV1 {
    pub request: KernelDmaLeaseRequestV1,
    pub response: KernelDmaStatusV1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaAcknowledgeIoctlV1 {
    pub request: KernelDmaAcknowledgeRequestV1,
    pub response: KernelDmaStatusV1,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDmaStopIoctlV1 {
    pub request: KernelDmaLeaseRequestV1,
    pub response: KernelDmaStopResponseV1,
}

pub trait KernelDmaHelper {
    fn capabilities(
        &self,
        request: KernelDmaCapabilitiesRequestV1,
    ) -> Result<KernelDmaCapabilitiesV1, KernelDmaHelperError>;

    fn start(
        &mut self,
        request: KernelDmaStartRequestV1,
    ) -> Result<KernelDmaStartResponseV1, KernelDmaHelperError>;

    fn status(
        &self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaHelperError>;

    fn acknowledge(
        &mut self,
        request: KernelDmaAcknowledgeRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaHelperError>;

    fn stop(
        &mut self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStopResponseV1, KernelDmaHelperError>;

    fn close(&mut self);
}

/// Stable Linux errno classes for the future userspace boundary.
///
/// The adapter performs no kernel calls. It keeps rich internal errors inside
/// the helper while defining the negative return codes a future ioctl callback
/// must expose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum KernelDmaErrno {
    #[error("kernel DMA ioctl command is unknown")]
    NotTy,
    #[error("kernel DMA ioctl user buffer is inaccessible")]
    BadAddress,
    #[error("kernel DMA ioctl backend is not connected")]
    OperationNotSupported,
    #[error("kernel DMA protocol version is unsupported")]
    ProtocolNotSupported,
    #[error("kernel DMA request contains an invalid argument")]
    InvalidArgument,
    #[error("kernel DMA resources are busy")]
    ResourceBusy,
    #[error("kernel DMA lease does not exist")]
    NoEntry,
    #[error("kernel DMA lease is stale")]
    Stale,
    #[error("kernel DMA lease is shut down")]
    Shutdown,
    #[error("kernel DMA sequence is outside the valid range")]
    Range,
    #[error("kernel DMA value or ring state overflowed")]
    Overflow,
    #[error("kernel DMA helper encountered an internal I/O failure")]
    InputOutput,
}

impl KernelDmaErrno {
    pub fn raw_os_error(self) -> i32 {
        match self {
            Self::NotTy => libc::ENOTTY,
            Self::BadAddress => libc::EFAULT,
            Self::OperationNotSupported => libc::EOPNOTSUPP,
            Self::ProtocolNotSupported => libc::EPROTONOSUPPORT,
            Self::InvalidArgument => libc::EINVAL,
            Self::ResourceBusy => libc::EBUSY,
            Self::NoEntry => libc::ENOENT,
            Self::Stale => libc::ESTALE,
            Self::Shutdown => libc::ESHUTDOWN,
            Self::Range => libc::ERANGE,
            Self::Overflow => libc::EOVERFLOW,
            Self::InputOutput => libc::EIO,
        }
    }

    pub fn kernel_return_code(self) -> i32 {
        -self.raw_os_error()
    }
}

impl From<&DmaSamplingError> for KernelDmaErrno {
    fn from(error: &DmaSamplingError) -> Self {
        match error {
            DmaSamplingError::UnsupportedSamplePeriod { .. }
            | DmaSamplingError::RingSamplesOutOfRange { .. }
            | DmaSamplingError::RingSamplesNotPowerOfTwo { .. } => Self::InvalidArgument,
            DmaSamplingError::DescriptorCountOverflow | DmaSamplingError::SequenceOverflow => {
                Self::Overflow
            }
            DmaSamplingError::CursorAhead { .. } => Self::Range,
            DmaSamplingError::RingOverrun { .. } => Self::Overflow,
        }
    }
}

impl From<&KernelDmaHelperError> for KernelDmaErrno {
    fn from(error: &KernelDmaHelperError) -> Self {
        match error {
            KernelDmaHelperError::UnsupportedAbiVersion { .. } => Self::ProtocolNotSupported,
            KernelDmaHelperError::StructureTooSmall { .. }
            | KernelDmaHelperError::UnsupportedFlags { .. }
            | KernelDmaHelperError::ReservedFieldNotZero { .. }
            | KernelDmaHelperError::UnsupportedSampleFormat { .. } => Self::InvalidArgument,
            KernelDmaHelperError::ResourcesBusy => Self::ResourceBusy,
            KernelDmaHelperError::NoActiveLease => Self::NoEntry,
            KernelDmaHelperError::StaleLease { .. } => Self::Stale,
            KernelDmaHelperError::LeaseNotRunning { .. } => Self::Shutdown,
            KernelDmaHelperError::InvalidConsumerSequence { .. } => Self::Range,
            KernelDmaHelperError::LeaseIdOverflow | KernelDmaHelperError::RingByteSizeOverflow => {
                Self::Overflow
            }
            KernelDmaHelperError::UnexpectedStopStep { .. }
            | KernelDmaHelperError::StopOperationFailed { .. } => Self::InputOutput,
            KernelDmaHelperError::Sampling(error) => Self::from(error),
        }
    }
}

#[derive(Debug)]
pub struct KernelDmaErrnoAdapter<H> {
    helper: H,
}

impl<H> KernelDmaErrnoAdapter<H> {
    pub fn new(helper: H) -> Self {
        Self { helper }
    }

    pub fn into_inner(self) -> H {
        self.helper
    }
}

impl<H: KernelDmaHelper> KernelDmaErrnoAdapter<H> {
    pub fn capabilities(
        &self,
        request: KernelDmaCapabilitiesRequestV1,
    ) -> Result<KernelDmaCapabilitiesV1, KernelDmaErrno> {
        self.helper
            .capabilities(request)
            .map_err(|error| KernelDmaErrno::from(&error))
    }

    pub fn start(
        &mut self,
        request: KernelDmaStartRequestV1,
    ) -> Result<KernelDmaStartResponseV1, KernelDmaErrno> {
        self.helper
            .start(request)
            .map_err(|error| KernelDmaErrno::from(&error))
    }

    pub fn status(
        &self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaErrno> {
        self.helper
            .status(request)
            .map_err(|error| KernelDmaErrno::from(&error))
    }

    pub fn acknowledge(
        &mut self,
        request: KernelDmaAcknowledgeRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaErrno> {
        self.helper
            .acknowledge(request)
            .map_err(|error| KernelDmaErrno::from(&error))
    }

    pub fn stop(
        &mut self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStopResponseV1, KernelDmaErrno> {
        self.helper
            .stop(request)
            .map_err(|error| KernelDmaErrno::from(&error))
    }

    pub fn close(&mut self) {
        self.helper.close();
    }
}

#[derive(Debug)]
struct ActiveSession {
    lease_id: u64,
    client_cookie: u64,
    plan: CompiledDmaSamplingPlan,
    ring: DmaSampleRingModel,
    consumer_sequence: u64,
    state: u32,
    fault: u32,
}

impl ActiveSession {
    fn status(&self) -> KernelDmaStatusV1 {
        KernelDmaStatusV1 {
            header: KernelDmaAbiHeader::v1::<KernelDmaStatusV1>(),
            lease_id: self.lease_id,
            producer_sequence: self.ring.producer_sequence(),
            consumer_sequence: self.consumer_sequence,
            client_cookie: self.client_cookie,
            state: self.state,
            fault: self.fault,
            reserved: [0; 3],
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct StoppedSession {
    lease_id: u64,
    final_producer_sequence: u64,
    reason: u32,
}

#[derive(Debug)]
pub struct FakeKernelDmaHelper {
    next_lease_id: u64,
    active: Option<ActiveSession>,
    last_stopped: Option<StoppedSession>,
}

impl Default for FakeKernelDmaHelper {
    fn default() -> Self {
        Self {
            next_lease_id: 1,
            active: None,
            last_stopped: None,
        }
    }
}

impl FakeKernelDmaHelper {
    pub fn active_resources(&self) -> &[DmaSamplingResource] {
        if self.active.is_some() {
            &DMA_SAMPLING_RESOURCES
        } else {
            &[]
        }
    }

    pub fn push_level(&mut self, level: u32) -> Result<u64, KernelDmaHelperError> {
        let session = self
            .active
            .as_mut()
            .ok_or(KernelDmaHelperError::NoActiveLease)?;
        if session.state != KERNEL_DMA_STATE_RUNNING {
            return Err(KernelDmaHelperError::LeaseNotRunning {
                lease_id: session.lease_id,
            });
        }

        let sequence = session.ring.push_level(level)?;
        let unread = session
            .ring
            .producer_sequence()
            .saturating_sub(session.consumer_sequence);
        if unread > session.plan.config().ring_samples as u64 {
            session.state = KERNEL_DMA_STATE_FAULTED;
            session.fault = KERNEL_DMA_FAULT_RING_OVERRUN;
        }
        Ok(sequence)
    }

    fn stop_active(&mut self, reason: u32) -> Option<StoppedSession> {
        self.active.take().map(|session| {
            let stopped = StoppedSession {
                lease_id: session.lease_id,
                final_producer_sequence: session.ring.producer_sequence(),
                reason,
            };
            self.last_stopped = Some(stopped);
            stopped
        })
    }
}

impl KernelDmaHelper for FakeKernelDmaHelper {
    fn capabilities(
        &self,
        request: KernelDmaCapabilitiesRequestV1,
    ) -> Result<KernelDmaCapabilitiesV1, KernelDmaHelperError> {
        validate_header::<KernelDmaCapabilitiesRequestV1>(request.header)?;
        validate_reserved("capabilities.reserved", &request.reserved)?;

        let supported_periods_mask = SUPPORTED_SAMPLE_PERIODS_US
            .iter()
            .fold(0_u64, |mask, period| mask | (1_u64 << period));
        Ok(KernelDmaCapabilitiesV1 {
            header: KernelDmaAbiHeader::v1::<KernelDmaCapabilitiesV1>(),
            sample_format: KERNEL_DMA_SAMPLE_FORMAT_GPIO_BANK0_U32,
            minimum_ring_samples: MIN_RING_SAMPLES as u32,
            maximum_ring_samples: MAX_RING_SAMPLES as u32,
            buffer_flags: KERNEL_DMA_BUFFER_FLAG_READ_ONLY_MMAP,
            supported_periods_mask,
            reserved: [0; 3],
        })
    }

    fn start(
        &mut self,
        request: KernelDmaStartRequestV1,
    ) -> Result<KernelDmaStartResponseV1, KernelDmaHelperError> {
        validate_header::<KernelDmaStartRequestV1>(request.header)?;
        if request.reserved0 != 0 {
            return Err(KernelDmaHelperError::ReservedFieldNotZero {
                field: "start.reserved0",
            });
        }
        validate_reserved("start.reserved", &request.reserved)?;
        if request.sample_format != KERNEL_DMA_SAMPLE_FORMAT_GPIO_BANK0_U32 {
            return Err(KernelDmaHelperError::UnsupportedSampleFormat {
                sample_format: request.sample_format,
            });
        }
        if self.active.is_some() {
            return Err(KernelDmaHelperError::ResourcesBusy);
        }

        let plan = CompiledDmaSamplingPlan::compile(DmaSamplingConfig {
            sample_period_us: request.sample_period_us,
            ring_samples: request.ring_samples as usize,
            pacer: DmaPacer::Pcm,
            channel_policy: DmaChannelPolicy::KernelAssigned,
        })?;
        let lease_id = self.next_lease_id;
        self.next_lease_id = lease_id
            .checked_add(1)
            .ok_or(KernelDmaHelperError::LeaseIdOverflow)?;
        let ring_bytes = (request.ring_samples as u64)
            .checked_mul(size_of::<u32>() as u64)
            .ok_or(KernelDmaHelperError::RingByteSizeOverflow)?;
        let ring = DmaSampleRingModel::new(&plan);
        self.active = Some(ActiveSession {
            lease_id,
            client_cookie: request.client_cookie,
            plan,
            ring,
            consumer_sequence: 0,
            state: KERNEL_DMA_STATE_RUNNING,
            fault: KERNEL_DMA_FAULT_NONE,
        });

        Ok(KernelDmaStartResponseV1 {
            header: KernelDmaAbiHeader::v1::<KernelDmaStartResponseV1>(),
            lease_id,
            mmap_token: lease_id,
            ring_bytes,
            initial_producer_sequence: 0,
            buffer_flags: KERNEL_DMA_BUFFER_FLAG_READ_ONLY_MMAP,
            reserved0: 0,
            reserved: [0; 3],
        })
    }

    fn status(
        &self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaHelperError> {
        validate_lease_request(request)?;
        let session = self
            .active
            .as_ref()
            .ok_or(KernelDmaHelperError::NoActiveLease)?;
        if session.lease_id != request.lease_id {
            return Err(KernelDmaHelperError::StaleLease {
                requested: request.lease_id,
                active: session.lease_id,
            });
        }
        Ok(session.status())
    }

    fn acknowledge(
        &mut self,
        request: KernelDmaAcknowledgeRequestV1,
    ) -> Result<KernelDmaStatusV1, KernelDmaHelperError> {
        validate_header::<KernelDmaAcknowledgeRequestV1>(request.header)?;
        validate_reserved("acknowledge.reserved", &request.reserved)?;
        let session = self
            .active
            .as_mut()
            .ok_or(KernelDmaHelperError::NoActiveLease)?;
        if session.lease_id != request.lease_id {
            return Err(KernelDmaHelperError::StaleLease {
                requested: request.lease_id,
                active: session.lease_id,
            });
        }
        let producer = session.ring.producer_sequence();
        if request.next_consumer_sequence < session.consumer_sequence
            || request.next_consumer_sequence > producer
        {
            return Err(KernelDmaHelperError::InvalidConsumerSequence {
                requested: request.next_consumer_sequence,
                current: session.consumer_sequence,
                producer,
            });
        }
        session.consumer_sequence = request.next_consumer_sequence;
        Ok(session.status())
    }

    fn stop(
        &mut self,
        request: KernelDmaLeaseRequestV1,
    ) -> Result<KernelDmaStopResponseV1, KernelDmaHelperError> {
        validate_lease_request(request)?;
        if let Some(session) = self.active.as_ref() {
            if session.lease_id != request.lease_id {
                return Err(KernelDmaHelperError::StaleLease {
                    requested: request.lease_id,
                    active: session.lease_id,
                });
            }
            let reason = if session.fault == KERNEL_DMA_FAULT_RING_OVERRUN {
                KERNEL_DMA_STOP_REASON_RING_OVERRUN
            } else {
                KERNEL_DMA_STOP_REASON_REQUESTED
            };
            let stopped = self.stop_active(reason).expect("active session checked");
            return Ok(stop_response(stopped, false));
        }

        match self.last_stopped {
            Some(stopped) if stopped.lease_id == request.lease_id => {
                Ok(stop_response(stopped, true))
            }
            _ => Err(KernelDmaHelperError::NoActiveLease),
        }
    }

    fn close(&mut self) {
        self.stop_active(KERNEL_DMA_STOP_REASON_FILE_CLOSED);
    }
}

fn validate_header<T>(header: KernelDmaAbiHeader) -> Result<(), KernelDmaHelperError> {
    if header.abi_version != KERNEL_DMA_ABI_VERSION_V1 {
        return Err(KernelDmaHelperError::UnsupportedAbiVersion {
            requested: header.abi_version,
            supported: KERNEL_DMA_ABI_VERSION_V1,
        });
    }
    let minimum = size_of::<T>() as u16;
    if header.struct_size < minimum {
        return Err(KernelDmaHelperError::StructureTooSmall {
            actual: header.struct_size,
            minimum,
        });
    }
    if header.flags != 0 {
        return Err(KernelDmaHelperError::UnsupportedFlags {
            flags: header.flags,
        });
    }
    validate_reserved("header.reserved", &header.reserved)
}

fn validate_lease_request(request: KernelDmaLeaseRequestV1) -> Result<(), KernelDmaHelperError> {
    validate_header::<KernelDmaLeaseRequestV1>(request.header)?;
    validate_reserved("lease.reserved", &request.reserved)
}

fn validate_reserved(field: &'static str, values: &[u64]) -> Result<(), KernelDmaHelperError> {
    if values.iter().any(|value| *value != 0) {
        return Err(KernelDmaHelperError::ReservedFieldNotZero { field });
    }
    Ok(())
}

fn stop_response(stopped: StoppedSession, already_stopped: bool) -> KernelDmaStopResponseV1 {
    KernelDmaStopResponseV1 {
        header: KernelDmaAbiHeader::v1::<KernelDmaStopResponseV1>(),
        lease_id: stopped.lease_id,
        final_producer_sequence: stopped.final_producer_sequence,
        reason: stopped.reason,
        already_stopped: u32::from(already_stopped),
        reserved: [0; 3],
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum KernelDmaHelperError {
    #[error("kernel DMA helper ABI version {requested} is unsupported; supported version is {supported}")]
    UnsupportedAbiVersion { requested: u16, supported: u16 },
    #[error(
        "kernel DMA helper structure is {actual} bytes; at least {minimum} bytes are required"
    )]
    StructureTooSmall { actual: u16, minimum: u16 },
    #[error("kernel DMA helper flags 0x{flags:x} are unsupported")]
    UnsupportedFlags { flags: u32 },
    #[error("reserved kernel DMA helper field {field} must be zero")]
    ReservedFieldNotZero { field: &'static str },
    #[error("kernel DMA sample format {sample_format} is unsupported")]
    UnsupportedSampleFormat { sample_format: u32 },
    #[error("PCM pacer, DMA channel, or GPIO read resource is already leased")]
    ResourcesBusy,
    #[error("no kernel DMA lease is active")]
    NoActiveLease,
    #[error("kernel DMA lease {requested} is stale; active lease is {active}")]
    StaleLease { requested: u64, active: u64 },
    #[error("kernel DMA lease {lease_id} is not running")]
    LeaseNotRunning { lease_id: u64 },
    #[error("consumer sequence {requested} is outside {current}..={producer}")]
    InvalidConsumerSequence {
        requested: u64,
        current: u64,
        producer: u64,
    },
    #[error("kernel DMA lease identifier overflowed u64")]
    LeaseIdOverflow,
    #[error("kernel DMA ring byte size overflowed u64")]
    RingByteSizeOverflow,
    #[error("kernel DMA stop step {actual:?} was requested before {expected:?}")]
    UnexpectedStopStep {
        expected: KernelDmaStopStep,
        actual: KernelDmaStopStep,
    },
    #[error("kernel DMA stop operation failed at {step:?}; resources remain leased")]
    StopOperationFailed { step: KernelDmaStopStep },
    #[error(transparent)]
    Sampling(#[from] DmaSamplingError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_request(cookie: u64) -> KernelDmaStartRequestV1 {
        KernelDmaStartRequestV1::new(5, MIN_RING_SAMPLES as u32, cookie)
    }

    #[test]
    fn capabilities_are_versioned_fixed_width_and_read_only() {
        let helper = FakeKernelDmaHelper::default();
        let capabilities = helper
            .capabilities(KernelDmaCapabilitiesRequestV1::default())
            .unwrap();

        assert_eq!(capabilities.header.abi_version, KERNEL_DMA_ABI_VERSION_V1);
        assert_eq!(
            capabilities.header.struct_size as usize,
            size_of::<KernelDmaCapabilitiesV1>()
        );
        assert_eq!(
            capabilities.buffer_flags,
            KERNEL_DMA_BUFFER_FLAG_READ_ONLY_MMAP
        );
        for period in SUPPORTED_SAMPLE_PERIODS_US {
            assert_ne!(capabilities.supported_periods_mask & (1_u64 << period), 0);
        }
    }

    #[test]
    fn rust_layout_matches_the_version_one_c_uapi() {
        assert_eq!(size_of::<KernelDmaAbiHeader>(), 24);
        assert_eq!(size_of::<KernelDmaCapabilitiesRequestV1>(), 56);
        assert_eq!(size_of::<KernelDmaCapabilitiesV1>(), 72);
        assert_eq!(size_of::<KernelDmaStartRequestV1>(), 80);
        assert_eq!(size_of::<KernelDmaStartResponseV1>(), 88);
        assert_eq!(size_of::<KernelDmaLeaseRequestV1>(), 56);
        assert_eq!(size_of::<KernelDmaAcknowledgeRequestV1>(), 64);
        assert_eq!(size_of::<KernelDmaStatusV1>(), 88);
        assert_eq!(size_of::<KernelDmaStopResponseV1>(), 72);
        assert_eq!(size_of::<KernelDmaCapabilitiesIoctlV1>(), 128);
        assert_eq!(size_of::<KernelDmaStartIoctlV1>(), 168);
        assert_eq!(size_of::<KernelDmaStatusIoctlV1>(), 144);
        assert_eq!(size_of::<KernelDmaAcknowledgeIoctlV1>(), 152);
        assert_eq!(size_of::<KernelDmaStopIoctlV1>(), 128);
    }

    #[test]
    fn ioctl_command_numbers_are_stable_and_reserved_numbers_are_rejected() {
        assert_eq!(KERNEL_DMA_IOC_MAGIC, b'4');
        assert_eq!(KERNEL_DMA_IOC_MAX_NR, 0x1f);
        for (number, expected) in [
            (0x00, KernelDmaIoctlCommandV1::Capabilities),
            (0x01, KernelDmaIoctlCommandV1::Start),
            (0x02, KernelDmaIoctlCommandV1::Status),
            (0x03, KernelDmaIoctlCommandV1::Acknowledge),
            (0x04, KernelDmaIoctlCommandV1::Stop),
        ] {
            assert_eq!(KernelDmaIoctlCommandV1::from_number(number), Ok(expected));
        }
        assert_eq!(
            KernelDmaIoctlCommandV1::from_number(0x05),
            Err(KernelDmaErrno::NotTy)
        );
        assert_eq!(
            KernelDmaIoctlCommandV1::from_number(0x20),
            Err(KernelDmaErrno::NotTy)
        );
    }

    #[test]
    fn version_flags_size_and_reserved_fields_are_fail_closed() {
        let helper = FakeKernelDmaHelper::default();
        let mut request = KernelDmaCapabilitiesRequestV1::default();
        request.header.abi_version = 2;
        assert!(matches!(
            helper.capabilities(request),
            Err(KernelDmaHelperError::UnsupportedAbiVersion { .. })
        ));

        let mut request = KernelDmaCapabilitiesRequestV1::default();
        request.header.struct_size = 1;
        assert!(matches!(
            helper.capabilities(request),
            Err(KernelDmaHelperError::StructureTooSmall { .. })
        ));

        let mut request = KernelDmaCapabilitiesRequestV1::default();
        request.header.flags = 1;
        assert!(matches!(
            helper.capabilities(request),
            Err(KernelDmaHelperError::UnsupportedFlags { .. })
        ));

        let mut request = KernelDmaCapabilitiesRequestV1::default();
        request.reserved[0] = 1;
        assert!(matches!(
            helper.capabilities(request),
            Err(KernelDmaHelperError::ReservedFieldNotZero { .. })
        ));
    }

    #[test]
    fn start_acquires_all_resources_and_returns_only_an_opaque_mapping_token() {
        let mut helper = FakeKernelDmaHelper::default();
        let response = helper.start(small_request(99)).unwrap();

        assert_eq!(helper.active_resources(), DMA_SAMPLING_RESOURCES);
        assert_eq!(response.lease_id, 1);
        assert_ne!(response.mmap_token, 0);
        assert_eq!(response.ring_bytes, MIN_RING_SAMPLES as u64 * 4);
        assert_eq!(response.buffer_flags, KERNEL_DMA_BUFFER_FLAG_READ_ONLY_MMAP);
        let status = helper
            .status(KernelDmaLeaseRequestV1::new(response.lease_id))
            .unwrap();
        assert_eq!(status.client_cookie, 99);
        assert_eq!(status.state, KERNEL_DMA_STATE_RUNNING);
    }

    #[test]
    fn second_start_fails_without_disturbing_the_active_lease() {
        let mut helper = FakeKernelDmaHelper::default();
        let active = helper.start(small_request(1)).unwrap();

        assert_eq!(
            helper.start(small_request(2)),
            Err(KernelDmaHelperError::ResourcesBusy)
        );
        assert_eq!(
            helper
                .status(KernelDmaLeaseRequestV1::new(active.lease_id))
                .unwrap()
                .client_cookie,
            1
        );
    }

    #[test]
    fn invalid_start_never_acquires_a_partial_lease() {
        let mut helper = FakeKernelDmaHelper::default();
        let mut request = small_request(0);
        request.sample_period_us = 3;
        assert!(matches!(
            helper.start(request),
            Err(KernelDmaHelperError::Sampling(
                DmaSamplingError::UnsupportedSamplePeriod { requested_us: 3 }
            ))
        ));
        assert!(helper.active_resources().is_empty());

        let mut request = small_request(0);
        request.sample_format = 99;
        assert!(matches!(
            helper.start(request),
            Err(KernelDmaHelperError::UnsupportedSampleFormat { sample_format: 99 })
        ));
        assert!(helper.active_resources().is_empty());

        let lease = helper.start(small_request(0)).unwrap();
        assert_eq!(lease.lease_id, 1);
    }

    #[test]
    fn consumer_ack_is_monotonic_and_cannot_pass_the_producer() {
        let mut helper = FakeKernelDmaHelper::default();
        let lease = helper.start(small_request(0)).unwrap();
        helper.push_level(1).unwrap();
        helper.push_level(2).unwrap();

        let status = helper
            .acknowledge(KernelDmaAcknowledgeRequestV1::new(lease.lease_id, 1))
            .unwrap();
        assert_eq!(status.consumer_sequence, 1);
        assert!(matches!(
            helper.acknowledge(KernelDmaAcknowledgeRequestV1::new(lease.lease_id, 0)),
            Err(KernelDmaHelperError::InvalidConsumerSequence { .. })
        ));
        assert!(matches!(
            helper.acknowledge(KernelDmaAcknowledgeRequestV1::new(lease.lease_id, 3)),
            Err(KernelDmaHelperError::InvalidConsumerSequence { .. })
        ));
    }

    #[test]
    fn overrun_halts_sampling_and_is_preserved_in_stop_reason() {
        let mut helper = FakeKernelDmaHelper::default();
        let lease = helper.start(small_request(0)).unwrap();
        for level in 0..=MIN_RING_SAMPLES as u32 {
            helper.push_level(level).unwrap();
        }

        let status = helper
            .status(KernelDmaLeaseRequestV1::new(lease.lease_id))
            .unwrap();
        assert_eq!(status.state, KERNEL_DMA_STATE_FAULTED);
        assert_eq!(status.fault, KERNEL_DMA_FAULT_RING_OVERRUN);
        assert!(matches!(
            helper.push_level(0),
            Err(KernelDmaHelperError::LeaseNotRunning { .. })
        ));

        let stopped = helper
            .stop(KernelDmaLeaseRequestV1::new(lease.lease_id))
            .unwrap();
        assert_eq!(stopped.reason, KERNEL_DMA_STOP_REASON_RING_OVERRUN);
        assert!(helper.active_resources().is_empty());
    }

    #[test]
    fn explicit_stop_is_idempotent_but_stale_lease_cannot_stop_a_new_session() {
        let mut helper = FakeKernelDmaHelper::default();
        let first = helper.start(small_request(0)).unwrap();
        let request = KernelDmaLeaseRequestV1::new(first.lease_id);
        assert_eq!(helper.stop(request).unwrap().already_stopped, 0);
        assert_eq!(helper.stop(request).unwrap().already_stopped, 1);

        let second = helper.start(small_request(0)).unwrap();
        assert!(matches!(
            helper.stop(request),
            Err(KernelDmaHelperError::StaleLease {
                requested,
                active
            }) if requested == first.lease_id && active == second.lease_id
        ));
    }

    #[test]
    fn file_close_releases_resources_without_touching_a_future_lease() {
        let mut helper = FakeKernelDmaHelper::default();
        let first = helper.start(small_request(0)).unwrap();
        helper.push_level(1).unwrap();
        helper.close();

        assert!(helper.active_resources().is_empty());
        let stopped = helper
            .stop(KernelDmaLeaseRequestV1::new(first.lease_id))
            .unwrap();
        assert_eq!(stopped.reason, KERNEL_DMA_STOP_REASON_FILE_CLOSED);
        assert_eq!(stopped.final_producer_sequence, 1);

        let second = helper.start(small_request(0)).unwrap();
        assert_ne!(first.lease_id, second.lease_id);
    }

    #[test]
    fn stop_sequence_releases_memory_and_resources_only_after_quiescence() {
        let mut sequence = KernelDmaStopSequence::default();

        for step in KERNEL_DMA_STOP_STEPS {
            sequence.try_advance(step, true).unwrap();
        }

        let state = sequence.state();
        assert!(sequence.is_complete());
        assert!(!state.sample_production_running());
        assert!(state.callbacks_synchronized());
        assert!(!state.ring_mapping_exposed());
        assert!(!state.coherent_ring_allocated());
        assert!(!state.resources_leased());
    }

    #[test]
    fn stop_sequence_rejects_out_of_order_release_without_mutation() {
        let mut sequence = KernelDmaStopSequence::default();
        let before = sequence.state();

        assert_eq!(
            sequence.try_advance(KernelDmaStopStep::FreeCoherentRing, true),
            Err(KernelDmaHelperError::UnexpectedStopStep {
                expected: KernelDmaStopStep::HaltSampleProduction,
                actual: KernelDmaStopStep::FreeCoherentRing,
            })
        );
        assert_eq!(sequence.state(), before);
        assert_eq!(
            sequence.next_step(),
            Some(KernelDmaStopStep::HaltSampleProduction)
        );
    }

    #[test]
    fn failed_stop_operation_retains_resources_and_can_be_retried() {
        let mut sequence = KernelDmaStopSequence::default();
        sequence
            .try_advance(KernelDmaStopStep::HaltSampleProduction, true)
            .unwrap();
        let before_failure = sequence.state();

        assert_eq!(
            sequence.try_advance(KernelDmaStopStep::SynchronizeCallbacks, false),
            Err(KernelDmaHelperError::StopOperationFailed {
                step: KernelDmaStopStep::SynchronizeCallbacks,
            })
        );
        assert_eq!(sequence.state(), before_failure);
        assert!(sequence.state().coherent_ring_allocated());
        assert!(sequence.state().resources_leased());

        sequence
            .try_advance(KernelDmaStopStep::SynchronizeCallbacks, true)
            .unwrap();
        assert!(sequence.state().callbacks_synchronized());
    }

    #[test]
    fn completed_stop_sequence_is_idempotent() {
        let mut sequence = KernelDmaStopSequence::default();
        for step in KERNEL_DMA_STOP_STEPS {
            sequence.try_advance(step, true).unwrap();
        }
        let completed = sequence.state();

        sequence
            .try_advance(KernelDmaStopStep::ReleaseResources, false)
            .unwrap();
        assert_eq!(sequence.state(), completed);
    }

    #[test]
    fn errno_classes_have_linux_kernel_return_codes() {
        for (error, expected) in [
            (KernelDmaErrno::NotTy, libc::ENOTTY),
            (KernelDmaErrno::BadAddress, libc::EFAULT),
            (KernelDmaErrno::OperationNotSupported, libc::EOPNOTSUPP),
            (KernelDmaErrno::ProtocolNotSupported, libc::EPROTONOSUPPORT),
            (KernelDmaErrno::InvalidArgument, libc::EINVAL),
            (KernelDmaErrno::ResourceBusy, libc::EBUSY),
            (KernelDmaErrno::NoEntry, libc::ENOENT),
            (KernelDmaErrno::Stale, libc::ESTALE),
            (KernelDmaErrno::Shutdown, libc::ESHUTDOWN),
            (KernelDmaErrno::Range, libc::ERANGE),
            (KernelDmaErrno::Overflow, libc::EOVERFLOW),
            (KernelDmaErrno::InputOutput, libc::EIO),
        ] {
            assert_eq!(error.raw_os_error(), expected);
            assert_eq!(error.kernel_return_code(), -expected);
        }
    }

    #[test]
    fn helper_errors_map_to_stable_errno_classes() {
        let cases = [
            (
                KernelDmaHelperError::UnsupportedAbiVersion {
                    requested: 2,
                    supported: 1,
                },
                KernelDmaErrno::ProtocolNotSupported,
            ),
            (
                KernelDmaHelperError::UnsupportedFlags { flags: 1 },
                KernelDmaErrno::InvalidArgument,
            ),
            (
                KernelDmaHelperError::ResourcesBusy,
                KernelDmaErrno::ResourceBusy,
            ),
            (KernelDmaHelperError::NoActiveLease, KernelDmaErrno::NoEntry),
            (
                KernelDmaHelperError::StaleLease {
                    requested: 1,
                    active: 2,
                },
                KernelDmaErrno::Stale,
            ),
            (
                KernelDmaHelperError::LeaseNotRunning { lease_id: 1 },
                KernelDmaErrno::Shutdown,
            ),
            (
                KernelDmaHelperError::InvalidConsumerSequence {
                    requested: 3,
                    current: 1,
                    producer: 2,
                },
                KernelDmaErrno::Range,
            ),
            (
                KernelDmaHelperError::LeaseIdOverflow,
                KernelDmaErrno::Overflow,
            ),
            (
                KernelDmaHelperError::StopOperationFailed {
                    step: KernelDmaStopStep::SynchronizeCallbacks,
                },
                KernelDmaErrno::InputOutput,
            ),
        ];

        for (error, expected) in cases {
            assert_eq!(KernelDmaErrno::from(&error), expected);
        }
    }

    #[test]
    fn sampling_errors_distinguish_arguments_ranges_and_overflow() {
        assert_eq!(
            KernelDmaErrno::from(&DmaSamplingError::UnsupportedSamplePeriod { requested_us: 3 }),
            KernelDmaErrno::InvalidArgument
        );
        assert_eq!(
            KernelDmaErrno::from(&DmaSamplingError::CursorAhead {
                cursor: 2,
                producer: 1,
            }),
            KernelDmaErrno::Range
        );
        assert_eq!(
            KernelDmaErrno::from(&DmaSamplingError::RingOverrun {
                missed: 1,
                oldest_available: 1,
            }),
            KernelDmaErrno::Overflow
        );
    }

    #[test]
    fn errno_adapter_preserves_success_and_hides_internal_error_details() {
        let mut adapter = KernelDmaErrnoAdapter::new(FakeKernelDmaHelper::default());
        let mut capabilities = KernelDmaCapabilitiesRequestV1::default();
        capabilities.header.abi_version = 2;
        assert_eq!(
            adapter.capabilities(capabilities),
            Err(KernelDmaErrno::ProtocolNotSupported)
        );

        let lease = adapter.start(small_request(7)).unwrap();

        assert_eq!(
            adapter.start(small_request(8)),
            Err(KernelDmaErrno::ResourceBusy)
        );
        let status = adapter
            .status(KernelDmaLeaseRequestV1::new(lease.lease_id))
            .unwrap();
        assert_eq!(status.client_cookie, 7);
        assert_eq!(status.consumer_sequence, 0);
        assert_eq!(
            adapter.acknowledge(KernelDmaAcknowledgeRequestV1::new(lease.lease_id, 1)),
            Err(KernelDmaErrno::Range)
        );
        assert_eq!(
            adapter
                .stop(KernelDmaLeaseRequestV1::new(lease.lease_id))
                .unwrap()
                .already_stopped,
            0
        );
        assert_eq!(
            adapter
                .stop(KernelDmaLeaseRequestV1::new(lease.lease_id))
                .unwrap()
                .already_stopped,
            1
        );

        adapter.start(small_request(9)).unwrap();
        adapter.close();
        let helper = adapter.into_inner();
        assert!(helper.active_resources().is_empty());
        let adapter = KernelDmaErrnoAdapter::new(helper);
        assert_eq!(
            adapter.status(KernelDmaLeaseRequestV1::new(lease.lease_id)),
            Err(KernelDmaErrno::NoEntry)
        );
    }
}
