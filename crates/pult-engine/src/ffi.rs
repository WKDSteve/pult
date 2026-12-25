//! The Windows calls behind process loopback: listing processes, and capturing the sound of
//! one process tree through a WASAPI loopback client (Windows 10 2004 or later, as OBS uses it;
//! Microsoft's documentation names build 20348, and only Windows 11 is tested). Also the device
//! notifications that wake the supervisor when an audio device comes or goes.
//!
//! Beside `ffi_unix` the only module of pult-engine with `unsafe` code. Every block names the condition it
//! relies on; everything outside works with the safe types below.

use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, E_OUTOFMEMORY, ERROR_ALREADY_EXISTS, ERROR_TIMEOUT, GetLastError, HANDLE,
    WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceCompletionHandler, IAudioCaptureClient, IAudioClient, IAudioClient3,
    IMMDeviceEnumerator, IMMNotificationClient, MMDeviceEnumerator,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{
    BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, CreateMutexW,
    GetCurrentProcess, OpenMutexW, OpenProcess, OpenProcessToken,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_SYNCHRONIZE, ProcessPowerThrottling,
    SYNCHRONIZATION_SYNCHRONIZE, SetProcessInformation, WaitForMultipleObjects,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

use crate::recorder::LocalTime;

/// A named mark in the user's session, held while it lives: a mutex that is only named, never
/// waited on, so nothing can deadlock on it.
#[derive(Debug)]
pub(crate) struct SessionMark(HANDLE);

impl SessionMark {
    /// Holds the mark `name`, and tells whether someone held it already. `None` when Windows
    /// refuses the mark.
    pub(crate) fn join(name: &str) -> (Option<Self>, bool) {
        // SAFETY: no security attributes (None) and a name that lives across the call.
        match unsafe { CreateMutexW(None, false, &HSTRING::from(name)) } {
            Ok(handle) => {
                // SAFETY: GetLastError only reads the thread's last error, set by the call
                // just now.
                let held = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
                (Some(Self(handle)), held)
            }
            Err(_) => (None, false),
        }
    }

    /// Whether someone holds the mark `name`, without taking part.
    pub(crate) fn exists(name: &str) -> bool {
        // SAFETY: a name that lives across the call; the handle is closed by the drop.
        unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) }
            .map(Self)
            .is_ok()
    }
}

impl Drop for SessionMark {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful Create/Open call and is closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The calling thread's place in the multimedia class "Pro Audio" (MMCSS), which runs it
/// ahead of ordinary work such as a build on every core. Dropping it leaves the class; drop
/// it on the thread that joined.
#[derive(Debug)]
pub(crate) struct ProAudio(HANDLE);

// SAFETY: the handle is a token of the thread that joined, not memory; it is created and
// dropped on that thread and only moves along with the callback that owns it.
unsafe impl Send for ProAudio {}

impl ProAudio {
    /// Joins the calling thread to the class; `None` when Windows refuses.
    pub(crate) fn join() -> Option<Self> {
        let mut task_index = 0_u32;
        // SAFETY: the task name is a static NUL-terminated wide string and `task_index` a
        // valid place for the index Windows writes.
        unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &raw mut task_index) }
            .ok()
            .map(Self)
    }
}

impl Drop for ProAudio {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful AvSetMmThreadCharacteristicsW and is
        // given back once.
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

/// Takes this process out of Windows' power throttling (EcoQoS): without it Windows may run a
/// process with no visible window, such as a minimised pult or `pult run` in a hidden console,
/// on lower clocks. The MMCSS class protects the audio callbacks, not the supervisor and the
/// hub. Asked once per route; asking again changes nothing.
///
/// # Errors
///
/// Why Windows refused (older than Windows 10 1709, which does not know the setting).
pub(crate) fn keep_full_speed() -> Result<()> {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        // Decide execution speed ourselves, and decide against throttling it.
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    // SAFETY: the pseudo handle of this process needs no closing; `state` is a complete
    // structure of the size passed and lives across the call.
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&raw const state).cast(),
            u32::try_from(size_of::<PROCESS_POWER_THROTTLING_STATE>()).unwrap_or(u32::MAX),
        )
    }
}

/// Whether this process has the rights of an administrator. When Windows does not say: no.
pub(crate) fn elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of this process needs no closing; Windows writes only `token`.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return false;
    }
    let token = Handle(token);
    let mut state = TOKEN_ELEVATION::default();
    let size = u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(u32::MAX);
    let mut written = 0;
    // SAFETY: `token` lives across the call; `state` is a complete
    // structure of the size passed, and Windows writes only into it and `written`.
    let asked = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut state).cast()),
            size,
            &raw mut written,
        )
    };
    asked.is_ok() && state.TokenIsElevated != 0
}

/// One running process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessEntry {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    /// The executable's file name (`Spotify.exe`).
    pub(crate) name: String,
}

/// A kernel handle, closed on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful Create/Open call and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// All processes running now.
pub(crate) fn processes() -> Result<Vec<ProcessEntry>> {
    // SAFETY: a plain system call; the handle is owned and closed by `Handle`.
    let snapshot = Handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? });
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
        ..PROCESSENTRY32W::default()
    };
    let mut list = Vec::new();
    // SAFETY: `entry` is a valid PROCESSENTRY32W with `dwSize` set, as both calls require.
    let mut next = unsafe { Process32FirstW(snapshot.0, &raw mut entry) };
    while next.is_ok() {
        let length = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        list.push(ProcessEntry {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&entry.szExeFile[..length]),
        });
        // SAFETY: as above.
        next = unsafe { Process32NextW(snapshot.0, &raw mut entry) };
    }
    Ok(list)
}

/// COM for the calling thread (multithreaded apartment), released on drop.
pub(crate) struct Com(());

impl Com {
    pub(crate) fn init() -> Result<Self> {
        // SAFETY: initialises COM for this thread; balanced by `CoUninitialize` in drop.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(()))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: this thread initialised COM in `init`.
        unsafe { CoUninitialize() };
    }
}

/// Why [`LoopbackCapture::wait`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wake {
    /// Packets may be waiting.
    Ready,
    /// Nothing happened within the timeout.
    Timeout,
    /// The target process ended.
    Exited,
}

/// One packet of captured sound.
pub(crate) enum Packet<'a> {
    /// Interleaved samples.
    Samples(&'a [f32]),
    /// This many frames of silence.
    Silence(usize),
}

/// A started loopback capture of one process tree. Must stay on the thread that opened it.
pub(crate) struct LoopbackCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Handle,
    process: Handle,
    channels: usize,
}

/// The handler `ActivateAudioInterfaceAsync` calls when the client is ready.
mod completion {
    // The code `implement` generates trips these pedantic lints.
    #![allow(clippy::ref_as_ptr, clippy::inline_always)]

    use std::sync::mpsc;

    use windows::Win32::Media::Audio::{
        IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
        IActivateAudioInterfaceCompletionHandler_Impl,
    };
    use windows::core::{IUnknown, Ref, Result, implement};

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    pub(super) struct Completion(pub(super) mpsc::Sender<Result<IUnknown>>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
        fn ActivateCompleted(
            &self,
            operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
        ) -> Result<()> {
            let result = operation.ok().and_then(|operation| {
                let mut status = windows::core::HRESULT::default();
                let mut interface: Option<IUnknown> = None;
                // SAFETY: both out pointers are valid locals.
                unsafe { operation.GetActivateResult(&raw mut status, &raw mut interface)? };
                status.ok()?;
                interface.ok_or_else(|| {
                    windows::core::Error::from(windows::Win32::Foundation::E_NOINTERFACE)
                })
            });
            let _ = self.0.send(result);
            Ok(())
        }
    }
}

use completion::Completion;

impl LoopbackCapture {
    /// Opens and starts a capture of process `pid` and its children as 32-bit float with
    /// `channels` channels at `sample_rate`; Windows converts from whatever they play.
    /// Needs [`Com`] on the calling thread.
    pub(crate) fn open(
        pid: u32,
        sample_rate: u32,
        channels: u16,
        timeout: Duration,
    ) -> Result<Self> {
        let params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        // Windows takes the blob over and frees it with `CoTaskMemFree`: a blob on the stack
        // or in a Rust allocation corrupted the heap. So it is allocated that way and never
        // freed here.
        let size = size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>();
        // SAFETY: a plain allocation, checked for null below.
        let blob = unsafe { CoTaskMemAlloc(size) }.cast::<AUDIOCLIENT_ACTIVATION_PARAMS>();
        if blob.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        // SAFETY: `blob` is a fresh allocation of the parameters' size, aligned for any
        // type by `CoTaskMemAlloc`.
        unsafe { blob.write(params) };
        let variant = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: u32::try_from(size).unwrap_or(u32::MAX),
                            pBlobData: blob.cast(),
                        },
                    },
                }),
            },
        };
        let (sender, receiver) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Completion(sender).into();
        // SAFETY: `variant` is a valid VT_BLOB variant for the duration of the call.
        unsafe {
            ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&raw const variant),
                &handler,
            )?;
        }
        let client: IAudioClient = receiver
            .recv_timeout(timeout)
            .map_err(|_| windows::core::Error::from(ERROR_TIMEOUT.to_hresult()))??
            .cast()?;

        let block = channels * 4;
        let format = WAVEFORMATEX {
            wFormatTag: u16::try_from(WAVE_FORMAT_IEEE_FLOAT).unwrap_or_default(),
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // 100 ms of buffer in 100 ns units: room for a late wake-up of the capture thread.
        let buffer = 1_000_000;
        // SAFETY: `format` is a complete WAVEFORMATEX and lives across the call; the event
        // and process handles are owned by `Handle`s that outlive the client.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                buffer,
                0,
                &raw const format,
                None,
            )?;
            let event = Handle(CreateEventW(None, false, false, PCWSTR::null())?);
            client.SetEventHandle(event.0)?;
            let process = Handle(OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?);
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                capture,
                event,
                process,
                channels: usize::from(channels),
            })
        }
    }

    /// Waits up to `timeout` for packets or for the process to end.
    pub(crate) fn wait(&self, timeout: Duration) -> Result<Wake> {
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: both handles are open for the lifetime of `self`.
        let woke: WAIT_EVENT =
            unsafe { WaitForMultipleObjects(&[self.event.0, self.process.0], false, millis) };
        match woke {
            WAIT_TIMEOUT => Ok(Wake::Timeout),
            w if w == WAIT_OBJECT_0 => Ok(Wake::Ready),
            w if w.0 == WAIT_OBJECT_0.0 + 1 => Ok(Wake::Exited),
            _ => Err(windows::core::Error::from_thread()),
        }
    }

    /// Hands every waiting packet to `packet`.
    pub(crate) fn drain(&self, mut packet: impl FnMut(Packet<'_>)) -> Result<()> {
        loop {
            // SAFETY: a plain call on a started capture client.
            if unsafe { self.capture.GetNextPacketSize()? } == 0 {
                return Ok(());
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            // SAFETY: the out pointers are valid locals; the buffer stays valid until
            // `ReleaseBuffer`.
            unsafe {
                self.capture.GetBuffer(
                    &raw mut data,
                    &raw mut frames,
                    &raw mut flags,
                    None,
                    None,
                )?;
            }
            let count = frames as usize;
            // The flag is a small positive constant; the cast cannot change it.
            #[allow(clippy::cast_sign_loss)]
            let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            // The audio engine hands out 16-byte aligned buffers; a misaligned one (never seen)
            // would count as silence rather than be read wrongly.
            #[allow(clippy::cast_ptr_alignment)]
            let floats = data.cast::<f32>();
            if silent || data.is_null() || !floats.is_aligned() {
                packet(Packet::Silence(count));
            } else {
                // SAFETY: in the 32-bit float format of `open`, the buffer holds `frames`
                // frames of `channels` aligned f32 samples until `ReleaseBuffer`.
                let samples = unsafe { std::slice::from_raw_parts(floats, count * self.channels) };
                packet(Packet::Samples(samples));
            }
            // SAFETY: releases exactly the frames `GetBuffer` gave.
            unsafe { self.capture.ReleaseBuffer(frames)? };
        }
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        // SAFETY: stopping a started client; failure leaves nothing to clean up.
        let _ = unsafe { self.client.Stop() };
    }
}

/// The client Windows calls when an audio endpoint appears, goes or changes its state: it only
/// sets the alarm. Windows forbids waiting in these callbacks (they run on its own threads and
/// block the audio service), so nothing else happens here.
mod notify {
    // The code `implement` generates trips these pedantic lints.
    #![allow(clippy::ref_as_ptr, clippy::inline_always)]

    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE, EDataFlow, ERole, IMMNotificationClient, IMMNotificationClient_Impl,
    };
    use windows::core::{PCWSTR, Result, implement};

    #[implement(IMMNotificationClient)]
    pub(super) struct Notify(pub(super) Arc<AtomicBool>);

    impl Notify_Impl {
        fn ring(&self) {
            self.0.store(true, Ordering::Release);
        }
    }

    impl IMMNotificationClient_Impl for Notify_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
            self.ring();
            Ok(())
        }

        fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
            self.ring();
            Ok(())
        }

        fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
            self.ring();
            Ok(())
        }

        fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
            Ok(())
        }

        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
            Ok(())
        }
    }
}

/// A thread that keeps a device notification client registered until it is dropped; the client
/// sets the alarm it was given whenever an audio device appears, goes or changes its state.
pub(crate) struct DeviceWatch {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl DeviceWatch {
    /// Registers the client on a thread of its own (with COM of its own, so whatever the
    /// calling thread did with COM does not matter).
    ///
    /// # Errors
    ///
    /// Why it could not be registered; then nothing watches and polling alone finds devices.
    pub(crate) fn start(alarm: Arc<AtomicBool>) -> std::result::Result<Self, String> {
        let (ready, readied) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("pult device watch".to_owned())
            .spawn(move || {
                let registered = Com::init().and_then(|com| {
                    // SAFETY: COM is initialised on this thread (`com` lives below).
                    let enumerator: IMMDeviceEnumerator =
                        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
                    let client: IMMNotificationClient = notify::Notify(alarm).into();
                    // SAFETY: `client` is a live COM object; the enumerator holds a reference
                    // until it is unregistered below, before either is dropped.
                    unsafe { enumerator.RegisterEndpointNotificationCallback(&client)? };
                    Ok((com, enumerator, client))
                });
                match registered {
                    Ok((com, enumerator, client)) => {
                        let _ = ready.send(Ok(()));
                        // Until the route ends (or the sender is gone).
                        let _ = stopped.recv();
                        // SAFETY: the client was registered on this enumerator above.
                        let _ =
                            unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
                        drop(client);
                        drop(enumerator);
                        drop(com);
                    }
                    Err(err) => {
                        let _ = ready.send(Err(err.message()));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        match readied.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                stop: Some(stop),
                thread: Some(thread),
            }),
            Ok(Err(why)) => {
                let _ = thread.join();
                Err(why)
            }
            // Hung in COM: leave the thread, it ends with the process.
            Err(_) => Err("registering for device notifications took too long".to_owned()),
        }
    }
}

impl Drop for DeviceWatch {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The engine periods of the endpoints `ids` (as `IMMDevice::GetId` names them), one per id
/// and in their order; `None` for a missing id and wherever Windows does not tell. Asks on a
/// thread of its own with COM of its own, so whatever the calling thread did with COM (cpal
/// sets it up there) does not matter. Opens no stream: the client is only activated.
pub(crate) fn engine_periods(ids: &[Option<String>]) -> Vec<Option<crate::EnginePeriod>> {
    let ids = ids.to_vec();
    let count = ids.len();
    std::thread::Builder::new()
        .name("pult engine periods".to_owned())
        .spawn(move || {
            let Ok(com) = Com::init() else {
                return vec![None; ids.len()];
            };
            // SAFETY: COM is initialised on this thread (`com` lives to the end).
            let enumerator: Option<IMMDeviceEnumerator> =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
            let periods = ids
                .iter()
                .map(|id| {
                    let (enumerator, id) = (enumerator.as_ref()?, id.as_ref()?);
                    engine_period(enumerator, id).ok()
                })
                .collect();
            drop(enumerator);
            drop(com);
            periods
        })
        .ok()
        .and_then(|thread| thread.join().ok())
        .unwrap_or_else(|| vec![None; count])
}

/// The engine period of endpoint `id` at its mix format. Needs [`Com`] on the calling thread.
fn engine_period(enumerator: &IMMDeviceEnumerator, id: &str) -> Result<crate::EnginePeriod> {
    // SAFETY: COM is initialised on this thread (the caller's `Com`); the id lives across
    // the call.
    let device = unsafe { enumerator.GetDevice(&HSTRING::from(id))? };
    // SAFETY: as above; no activation parameters.
    let client: IAudioClient3 = unsafe { device.Activate(CLSCTX_ALL, None)? };
    // SAFETY: the client is live; Windows allocates the format with `CoTaskMemAlloc`.
    let format = unsafe { client.GetMixFormat()? };
    let (mut default, mut fundamental, mut min, mut max) = (0, 0, 0, 0);
    // SAFETY: `format` is the client's own mix format, valid until freed below; the four out
    // pointers are valid locals.
    let asked = unsafe {
        client.GetSharedModeEnginePeriod(
            format,
            &raw mut default,
            &raw mut fundamental,
            &raw mut min,
            &raw mut max,
        )
    };
    // SAFETY: `format` came from `GetMixFormat` and is read before it is freed, once.
    let rate = unsafe { (*format).nSamplesPerSec };
    // SAFETY: as above; nothing reads it after this.
    unsafe { CoTaskMemFree(Some(format.cast_const().cast())) };
    asked?;
    Ok(crate::EnginePeriod {
        rate,
        default,
        fundamental,
        min,
        max,
    })
}

/// The space free for the user on the disk of `dir`, in bytes.
pub(crate) fn free_space(dir: &Path) -> std::result::Result<u64, String> {
    let dir = HSTRING::from(dir.as_os_str());
    let mut free = 0_u64;
    // SAFETY: the path ends in a NUL and lives across the call; `free` is a u64 of this frame. The
    // first value is what this user may use, which a quota can make less than what is free.
    unsafe { GetDiskFreeSpaceExW(&dir, Some(&raw mut free), None, None) }
        .map_err(|err| err.message())?;
    Ok(free)
}

/// Date and time where the user is.
pub(crate) fn local_time() -> LocalTime {
    // SAFETY: no arguments and no conditions; it returns the time by value.
    let now = unsafe { GetLocalTime() };
    LocalTime {
        year: i32::from(now.wYear),
        month: now.wMonth.into(),
        day: now.wDay.into(),
        hour: now.wHour.into(),
        minute: now.wMinute.into(),
        second: now.wSecond.into(),
    }
}

/// Memory a shell call handed over, freed when it goes.
struct TaskMemory(PWSTR);

impl Drop for TaskMemory {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a call that allocates with the COM task allocator, or is
        // null, which CoTaskMemFree takes; nothing uses it afterwards.
        unsafe { CoTaskMemFree(Some(self.0.0.cast())) }
    }
}

/// `FOLDERID_Music` of `KnownFolders.h`.
const MUSIC: GUID = GUID::from_u128(0x4bd8d571_6d19_48d3_be97_422220080e43);

/// The user's folder for music, wherever they moved it. It has to be there.
pub(crate) fn music_folder() -> std::result::Result<PathBuf, String> {
    // Linked here and not taken from the `windows` crate: its wrapper forgets the pointer on an
    // error, and what the call allocated is to be freed then too.
    windows_core::link!("shell32.dll" "system" fn SHGetKnownFolderPath(
        id: *const GUID, flags: u32, token: HANDLE, path: *mut PWSTR
    ) -> HRESULT);
    let mut path = TaskMemory(PWSTR::null());
    // SAFETY: the id and `path` live across the call, no flags, and a null token means the user of
    // this process. Whatever it stores in `path` is freed when `path` goes, on an error too.
    unsafe { SHGetKnownFolderPath(&MUSIC, 0, HANDLE::default(), &raw mut path.0) }
        .ok()
        .map_err(|err| err.message())?;
    // SAFETY: the call succeeded, so this is a string that ends in a NUL and lives until `path` is
    // dropped at the end of this function.
    let music = PathBuf::from(OsString::from_wide(unsafe { path.0.as_wide() }));
    if music.is_dir() {
        Ok(music)
    } else {
        Err(format!("{} is not there", music.display()))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        ProcessPowerThrottling,
    };

    use super::{Com, LoopbackCapture, keep_full_speed};

    /// Measurement M15 (`pult/messung-windows-fragen`): a process capture takes one or two
    /// channels and refuses more, and its client tells no mix format, so there is nothing to
    /// ask for more. Found on Windows 11 build 26200 (2026-11-15). Captures this test's own
    /// process, so no device is touched; needs the Windows audio service, hence by hand:
    /// `cargo test -p pult-engine --lib process_capture_channels -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the Windows audio service"]
    fn process_capture_channels() {
        let _com = Com::init().expect("COM");
        for channels in [1_u16, 2, 4, 6, 8] {
            let opened =
                LoopbackCapture::open(std::process::id(), 48_000, channels, Duration::from_secs(5));
            println!("{channels} channels: {:?}", opened.as_ref().map(|_| ()));
            if channels > 2 {
                assert_eq!(opened.err().map(|e| e.code()), Some(E_INVALIDARG));
                continue;
            }
            let capture = opened.expect("one or two channels open");
            // SAFETY: the client is live; a format it might return is freed at once.
            let mix = unsafe {
                capture.client.GetMixFormat().map(|format| {
                    windows::Win32::System::Com::CoTaskMemFree(Some(format.cast_const().cast()));
                })
            };
            assert_eq!(mix.err().map(|e| e.code()), Some(E_NOTIMPL));
        }
    }

    #[test]
    fn the_process_is_taken_out_of_power_throttling() {
        keep_full_speed().expect("Windows 10 1709 or later");
        let mut state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ..Default::default()
        };
        // SAFETY: the pseudo handle needs no closing; `state` is a complete structure of the
        // size passed and Windows writes only into it.
        unsafe {
            GetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw mut state).cast(),
                u32::try_from(size_of::<PROCESS_POWER_THROTTLING_STATE>()).unwrap(),
            )
        }
        .expect("the state reads back");
        assert_eq!(
            state.ControlMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            "pult decides the execution speed itself"
        );
        assert_eq!(
            state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            0,
            "and decides against throttling"
        );
    }
}
