//! Windows ETW session, consumer and TDH payload decoding.
//!
//! Struct sizes and offsets are asserted against the Windows SDK headers.

use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::errors::DetectorError;
use super::events::{parse, DetectorEvent, Fields};
use super::process::running_pids;
use super::providers::{Guid, Provider};
use super::state::{Record, StopReason, Tracker};
use super::{DetectorConfig, Summary};

type Handle = *mut c_void;

const SESSION_NAME: &str = "PotatoGraphicsDetector";
const MUTEX_NAME: &str = "Local\\PotatoGraphicsDetector";
const ERROR_ALREADY_EXISTS: u32 = 183;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const WNODE_FLAG_TRACED_GUID: u32 = 0x0002_0000;
const EVENT_TRACE_REAL_TIME_MODE: u32 = 0x100;
const PROCESS_TRACE_MODE_EVENT_RECORD: u32 = 0x1000_0000;
const EVENT_TRACE_CONTROL_STOP: u32 = 1;
const EVENT_FILTER_TYPE_EVENT_ID: u32 = 0x8000_0200;
const EVENT_HEADER_FLAG_32_BIT_HEADER: u16 = 0x20;

#[repr(C)]
struct TraceProperties {
    // WNODE_HEADER
    wnode_size: u32,
    provider_id: u32,
    historical_context: u64,
    timestamp: i64,
    guid: [u8; 16],
    client_context: u32,
    wnode_flags: u32,
    // EVENT_TRACE_PROPERTIES
    buffer_size: u32,
    minimum_buffers: u32,
    maximum_buffers: u32,
    maximum_file_size: u32,
    log_file_mode: u32,
    flush_timer: u32,
    enable_flags: u32,
    age_limit: i32,
    number_of_buffers: u32,
    free_buffers: u32,
    events_lost: u32,
    buffers_written: u32,
    log_buffers_lost: u32,
    real_time_buffers_lost: u32,
    logger_thread_id: *mut c_void,
    log_file_name_offset: u32,
    logger_name_offset: u32,
    // Space ETW uses for the session name.
    name: [u16; 128],
}

#[repr(C)]
struct LogFile {
    log_file_name: *const u16,
    logger_name: *const u16,
    current_time: i64,
    buffers_read: u32,
    process_trace_mode: u32,
    /// CurrentEvent and LogfileHeader, filled by ETW and not read here.
    opaque: [u64; 46],
    buffer_callback: *const c_void,
    buffer_size: u32,
    filled: u32,
    events_lost: u32,
    event_record_callback: unsafe extern "system" fn(*mut EventRecord),
    is_kernel_trace: u32,
    context: *mut c_void,
}

#[repr(C)]
struct EventDescriptor {
    id: u16,
    version: u8,
    channel: u8,
    level: u8,
    opcode: u8,
    task: u16,
    keyword: u64,
}

#[repr(C)]
struct EventRecord {
    size: u16,
    header_type: u16,
    flags: u16,
    event_property: u16,
    thread_id: u32,
    process_id: u32,
    timestamp: i64,
    provider_id: Guid,
    descriptor: EventDescriptor,
    processor_time: u64,
    activity_id: [u8; 16],
    buffer_context: u32,
    extended_data_count: u16,
    user_data_length: u16,
    extended_data: *const c_void,
    user_data: *const c_void,
    user_context: *mut c_void,
}

#[repr(C)]
struct FilterDescriptor {
    ptr: u64,
    size: u32,
    kind: u32,
}

#[repr(C)]
struct EnableParameters {
    version: u32,
    enable_property: u32,
    control_flags: u32,
    source_id: [u8; 16],
    filter: *const FilterDescriptor,
    filter_count: u32,
}

#[repr(C)]
struct EventIdFilter {
    filter_in: u8,
    reserved: u8,
    count: u16,
    ids: [u16; 4],
}

#[repr(C)]
struct PropertyDescriptor {
    name: u64,
    array_index: u32,
    reserved: u32,
}

#[repr(C)]
struct ProviderInfo {
    guid: Guid,
    schema_source: u32,
    name_offset: u32,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<TraceProperties>() == 120 + 256);
    assert!(offset_of!(TraceProperties, buffer_size) == 48);
    assert!(offset_of!(TraceProperties, events_lost) == 88);
    assert!(offset_of!(TraceProperties, real_time_buffers_lost) == 100);
    assert!(offset_of!(TraceProperties, log_file_name_offset) == 112);
    assert!(size_of::<LogFile>() == 448);
    assert!(offset_of!(LogFile, process_trace_mode) == 28);
    assert!(offset_of!(LogFile, buffer_callback) == 400);
    assert!(offset_of!(LogFile, event_record_callback) == 424);
    assert!(offset_of!(LogFile, context) == 440);
    assert!(size_of::<EventRecord>() == 112);
    assert!(offset_of!(EventRecord, provider_id) == 24);
    assert!(offset_of!(EventRecord, descriptor) == 40);
    assert!(offset_of!(EventRecord, user_context) == 104);
    assert!(size_of::<EnableParameters>() == 48);
    assert!(size_of::<FilterDescriptor>() == 16);
    assert!(size_of::<PropertyDescriptor>() == 16);
    assert!(size_of::<ProviderInfo>() == 24);
};

#[link(name = "advapi32")]
extern "system" {
    fn StartTraceW(handle: *mut u64, name: *const u16, props: *mut TraceProperties) -> u32;
    fn ControlTraceW(handle: u64, name: *const u16, props: *mut TraceProperties, code: u32) -> u32;
    fn EnableTraceEx2(
        handle: u64,
        provider: *const Guid,
        control: u32,
        level: u8,
        match_any: u64,
        match_all: u64,
        timeout: u32,
        parameters: *const EnableParameters,
    ) -> u32;
    fn OpenTraceW(logfile: *mut LogFile) -> u64;
    fn ProcessTrace(handles: *const u64, count: u32, start: *const u64, end: *const u64) -> u32;
    fn CloseTrace(handle: u64) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
    fn GetSystemTimeAsFileTime(time: *mut u64);
    fn SetConsoleCtrlHandler(handler: unsafe extern "system" fn(u32) -> i32, add: i32) -> i32;
    fn Sleep(milliseconds: u32);
}

type GetPropertySize = unsafe extern "system" fn(
    *const EventRecord,
    u32,
    *const c_void,
    u32,
    *const PropertyDescriptor,
    *mut u32,
) -> u32;
type GetProperty = unsafe extern "system" fn(
    *const EventRecord,
    u32,
    *const c_void,
    u32,
    *const PropertyDescriptor,
    u32,
    *mut u8,
) -> u32;
type EnumerateProviders = unsafe extern "system" fn(*mut u64, *mut u32) -> u32;

/// `tdh.dll` is loaded from System32 only, so a DLL planted beside the
/// executable is never picked up.
#[derive(Clone, Copy)]
struct Tdh {
    property_size: GetPropertySize,
    property: GetProperty,
    providers: EnumerateProviders,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn tdh() -> Result<Tdh, DetectorError> {
    static TDH: OnceLock<Result<Tdh, DetectorError>> = OnceLock::new();
    TDH.get_or_init(|| unsafe {
        let module = LoadLibraryExW(wide("tdh.dll").as_ptr(), ptr::null_mut(), 0x800);
        if module.is_null() {
            return Err(DetectorError::from_status(
                "LoadLibraryExW(tdh.dll)",
                GetLastError(),
            ));
        }
        let get = |name: &'static [u8]| {
            let address = GetProcAddress(module, name.as_ptr());
            if address.is_null() {
                Err(DetectorError::from_status(
                    "GetProcAddress(tdh.dll)",
                    GetLastError(),
                ))
            } else {
                Ok(address)
            }
        };
        // SAFETY: each pointer is transmuted to its documented signature.
        Ok(Tdh {
            property_size: std::mem::transmute::<*const c_void, GetPropertySize>(get(
                b"TdhGetPropertySize\0",
            )?),
            property: std::mem::transmute::<*const c_void, GetProperty>(get(b"TdhGetProperty\0")?),
            providers: std::mem::transmute::<*const c_void, EnumerateProviders>(get(
                b"TdhEnumerateProviders\0",
            )?),
        })
    })
    .clone()
}

fn registered_providers(tdh: Tdh) -> Result<Vec<Guid>, DetectorError> {
    let mut size = 0u32;
    // u64 storage keeps the returned structure aligned.
    let mut buffer: Vec<u64> = Vec::new();
    for _ in 0..4 {
        let data = if buffer.is_empty() {
            ptr::null_mut()
        } else {
            buffer.as_mut_ptr()
        };
        let status = unsafe { (tdh.providers)(data, &mut size) };
        if status == ERROR_INSUFFICIENT_BUFFER {
            buffer = vec![0; (size as usize).div_ceil(8)];
            continue;
        }
        if status != 0 || buffer.is_empty() {
            return Err(DetectorError::from_status("TdhEnumerateProviders", status));
        }
        // SAFETY: a successful call wrote a count, a reserved u32 and `count` entries.
        let count = unsafe { *(buffer.as_ptr() as *const u32) } as usize;
        let count = count.min((buffer.len() * 8).saturating_sub(8) / size_of::<ProviderInfo>());
        let first = unsafe { (buffer.as_ptr() as *const u8).add(8) as *const ProviderInfo };
        return Ok((0..count)
            .map(|i| unsafe { (*first.add(i)).guid })
            .collect());
    }
    Err(DetectorError::from_status(
        "TdhEnumerateProviders",
        ERROR_INSUFFICIENT_BUFFER,
    ))
}

struct RecordFields<'a> {
    record: &'a EventRecord,
    tdh: Tdh,
}

impl RecordFields<'_> {
    fn raw(&self, name: &str) -> Option<Vec<u8>> {
        let name = wide(name);
        let descriptor = PropertyDescriptor {
            name: name.as_ptr() as u64,
            array_index: u32::MAX,
            reserved: 0,
        };
        let mut size = 0u32;
        // SAFETY: the record is valid for the duration of the callback and the
        // buffer is exactly the size TDH reported.
        unsafe {
            if (self.tdh.property_size)(self.record, 0, ptr::null(), 1, &descriptor, &mut size) != 0
                || size == 0
            {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            let status = (self.tdh.property)(
                self.record,
                0,
                ptr::null(),
                1,
                &descriptor,
                size,
                data.as_mut_ptr(),
            );
            (status == 0).then_some(data)
        }
    }
}

impl Fields for RecordFields<'_> {
    fn uint(&self, name: &str) -> Option<u64> {
        let data = self.raw(name)?;
        // Pointer fields are 4 bytes from 32-bit processes.
        let pointer32 = self.record.flags & EVENT_HEADER_FLAG_32_BIT_HEADER != 0;
        if data.len() > 8 || (data.len() < 4 && !pointer32) {
            return None;
        }
        let mut bytes = [0u8; 8];
        bytes[..data.len()].copy_from_slice(&data);
        Some(u64::from_le_bytes(bytes))
    }

    fn text(&self, name: &str) -> Option<String> {
        let data = self.raw(name)?;
        let units: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

struct Context {
    sender: SyncSender<DetectorEvent>,
    tdh: Tdh,
    dropped: AtomicU32,
    decode_errors: AtomicU32,
}

unsafe extern "system" fn on_event(record: *mut EventRecord) {
    // SAFETY: ETW passes a valid record; UserContext is the boxed Context, which
    // outlives ProcessTrace.
    let record = &*record;
    let context = &*(record.user_context as *const Context);
    let Some(provider) = Provider::from_guid(record.provider_id) else {
        return;
    };
    let fields = RecordFields {
        record,
        tdh: context.tdh,
    };
    match parse(
        provider,
        record.descriptor.id,
        record.process_id,
        record.timestamp as u64,
        &fields,
    ) {
        Ok(Some(event)) => {
            // Never block the ETW thread.
            if context.sender.try_send(event).is_err() {
                context.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
        Ok(None) => {}
        Err(_) => {
            context.decode_errors.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn properties() -> Box<TraceProperties> {
    // SAFETY: an all-zero TraceProperties is valid.
    let mut p: Box<TraceProperties> = Box::new(unsafe { std::mem::zeroed() });
    p.wnode_size = size_of::<TraceProperties>() as u32;
    p.wnode_flags = WNODE_FLAG_TRACED_GUID;
    p.client_context = 2; // system time, delivered as FILETIME
    p.log_file_mode = EVENT_TRACE_REAL_TIME_MODE;
    p.buffer_size = 64; // KB
    p.minimum_buffers = 4;
    p.maximum_buffers = 32;
    p.flush_timer = 1; // seconds
    p.logger_name_offset = offset_of!(TraceProperties, name) as u32;
    p
}

struct Mutex(Handle);

impl Mutex {
    fn acquire() -> Result<Self, DetectorError> {
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wide(MUTEX_NAME).as_ptr()) };
        let status = unsafe { GetLastError() };
        if handle.is_null() {
            return Err(DetectorError::from_status("CreateMutexW", status));
        }
        let mutex = Mutex(handle);
        if status == ERROR_ALREADY_EXISTS {
            return Err(DetectorError::AlreadyRunning);
        }
        Ok(mutex)
    }
}

impl Drop for Mutex {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Owns the kernel session; dropping it stops the session on every exit path.
struct Session {
    handle: u64,
    stopped: bool,
    events_lost: u32,
}

impl Session {
    fn start() -> Result<Self, DetectorError> {
        let name = wide(SESSION_NAME);
        let mut handle = 0u64;
        let mut status = unsafe { StartTraceW(&mut handle, name.as_ptr(), &mut *properties()) };
        if status == ERROR_ALREADY_EXISTS {
            // We hold the mutex, so this is a leftover from a killed process.
            unsafe {
                ControlTraceW(
                    0,
                    name.as_ptr(),
                    &mut *properties(),
                    EVENT_TRACE_CONTROL_STOP,
                );
                status = StartTraceW(&mut handle, name.as_ptr(), &mut *properties());
            }
        }
        if status != 0 {
            return Err(DetectorError::from_status("StartTraceW", status));
        }
        Ok(Session {
            handle,
            stopped: false,
            events_lost: 0,
        })
    }

    fn enable(&self, provider: Provider) -> Result<(), DetectorError> {
        let ids = provider.event_ids();
        let mut filter = EventIdFilter {
            filter_in: 1,
            reserved: 0,
            count: ids.len() as u16,
            ids: [0; 4],
        };
        filter.ids[..ids.len()].copy_from_slice(ids);
        let descriptor = FilterDescriptor {
            ptr: &filter as *const _ as u64,
            size: (4 + 2 * ids.len()) as u32,
            kind: EVENT_FILTER_TYPE_EVENT_ID,
        };
        let parameters = EnableParameters {
            version: 2,
            enable_property: 0,
            control_flags: 0,
            source_id: [0; 16],
            filter: &descriptor,
            filter_count: 1,
        };
        let status = unsafe {
            EnableTraceEx2(
                self.handle,
                &provider.guid(),
                1, // EVENT_CONTROL_CODE_ENABLE_PROVIDER
                5, // TRACE_LEVEL_VERBOSE
                provider.keywords(),
                0,
                0,
                &parameters,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(DetectorError::from_status("EnableTraceEx2", status))
        }
    }

    fn stop(&mut self) {
        if !self.stopped {
            self.stopped = true;
            let mut p = properties();
            let status = unsafe {
                ControlTraceW(self.handle, ptr::null(), &mut *p, EVENT_TRACE_CONTROL_STOP)
            };
            if status == 0 {
                self.events_lost = p.events_lost.saturating_add(p.real_time_buffers_lost);
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

fn now() -> u64 {
    let mut time = 0u64;
    unsafe { GetSystemTimeAsFileTime(&mut time) };
    time
}

pub(super) fn run(
    config: &DetectorConfig,
    cancel: Arc<AtomicBool>,
    mut on_record: impl FnMut(&Record),
) -> Result<Summary, DetectorError> {
    let tdh = tdh()?;
    let _mutex = Mutex::acquire()?;
    let registered = registered_providers(tdh)?;
    let mut session = Session::start()?;
    let mut summary = Summary::default();

    let mut graphics_enabled = 0;
    for provider in Provider::ALL {
        let result = if registered.contains(&provider.guid()) {
            session.enable(provider)
        } else {
            Err(DetectorError::ProviderMissing(provider.name()))
        };
        match result {
            Ok(()) if provider != Provider::KernelProcess => graphics_enabled += 1,
            Ok(()) => {}
            // Without process events there is nothing to correlate.
            Err(error) if provider == Provider::KernelProcess => return Err(error),
            Err(error) => summary.unavailable.push((provider.name(), error)),
        }
    }
    if graphics_enabled == 0 {
        if let Some((_, error)) = summary.unavailable.pop() {
            return Err(error);
        }
    }

    let (sender, receiver) = sync_channel(256);
    let context = Box::new(Context {
        sender,
        tdh,
        dropped: AtomicU32::new(0),
        decode_errors: AtomicU32::new(0),
    });
    let name = wide(SESSION_NAME);
    // SAFETY: an all-zero EVENT_TRACE_LOGFILEW is valid apart from the callback,
    // which is written before use.
    let trace = unsafe {
        let mut logfile = std::mem::MaybeUninit::<LogFile>::zeroed();
        let p = logfile.as_mut_ptr();
        ptr::addr_of_mut!((*p).logger_name).write(name.as_ptr());
        ptr::addr_of_mut!((*p).process_trace_mode)
            .write(EVENT_TRACE_REAL_TIME_MODE | PROCESS_TRACE_MODE_EVENT_RECORD);
        ptr::addr_of_mut!((*p).event_record_callback).write(on_event);
        ptr::addr_of_mut!((*p).context).write(&*context as *const Context as *mut c_void);
        OpenTraceW(p)
    };
    if trace == u64::MAX {
        return Err(DetectorError::from_status("OpenTraceW", unsafe {
            GetLastError()
        }));
    }

    let consumer =
        std::thread::spawn(move || unsafe { ProcessTrace(&trace, 1, ptr::null(), ptr::null()) });

    // Snapshot after the session is live so no start can fall between the two.
    let mut tracker = Tracker::new(&config.target_image);
    let started = Instant::now();
    let mut session_error = None;
    let reason = match running_pids(&config.target_image) {
        Err(error) => {
            session_error = Some(error);
            StopReason::SessionError
        }
        Ok(pids) => {
            for pid in pids {
                tracker
                    .add_running(pid, now())
                    .iter()
                    .for_each(&mut on_record);
            }
            // Announced after the snapshot: anything the caller launches from
            // here on is reported as a new process.
            on_record(&Record::Ready);
            loop {
                if cancel.load(Ordering::SeqCst) {
                    break StopReason::Cancelled;
                }
                if config
                    .timeout
                    .is_some_and(|limit| started.elapsed() >= limit)
                {
                    break StopReason::TimedOut;
                }
                match receiver.recv_timeout(Duration::from_millis(200)) {
                    Ok(event) => tracker.handle(event).iter().for_each(&mut on_record),
                    Err(RecvTimeoutError::Timeout) => {
                        // Checked when the queue is idle, so late graphics
                        // events are drained before stopping.
                        if config.stop_when_target_exits && tracker.all_targets_exited() {
                            break StopReason::TargetExited;
                        }
                        if consumer.is_finished() {
                            break StopReason::SessionError;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break StopReason::SessionError,
                }
            }
        }
    };

    session.stop();
    unsafe { CloseTrace(trace) };
    let status = consumer.join().unwrap_or(u32::MAX);
    tracker.stop(reason).iter().for_each(&mut on_record);

    if reason == StopReason::SessionError {
        return Err(session_error.unwrap_or(DetectorError::SessionEnded { status }));
    }
    summary.events_lost = session.events_lost;
    summary.events_dropped = context.dropped.load(Ordering::Relaxed);
    summary.decode_errors = context.decode_errors.load(Ordering::Relaxed);
    Ok(summary)
}

static CANCEL: OnceLock<Arc<AtomicBool>> = OnceLock::new();

unsafe extern "system" fn on_console(event: u32) -> i32 {
    if let Some(flag) = CANCEL.get() {
        flag.store(true, Ordering::SeqCst);
        // Close, logoff and shutdown kill the process when this returns.
        if event >= 2 {
            Sleep(3000);
        }
        return 1;
    }
    0
}

pub(super) fn console_cancel_flag() -> Result<Arc<AtomicBool>, DetectorError> {
    let mut first = false;
    let flag = CANCEL.get_or_init(|| {
        first = true;
        Arc::new(AtomicBool::new(false))
    });
    if first && unsafe { SetConsoleCtrlHandler(on_console, 1) } == 0 {
        return Err(DetectorError::from_status(
            "SetConsoleCtrlHandler",
            unsafe { GetLastError() },
        ));
    }
    Ok(flag.clone())
}
