//! Minimal dynamic binding to libmpv (client API + software render API).
//! libmpv-2.dll is loaded at runtime so no import library is required.
#![allow(non_camel_case_types)]
use crate::player::vot_mixer::TranslationMixConfig;
use anyhow::{Result, anyhow};
use libloading::Library;
use parking_lot::{Condvar, Mutex};
use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

type mpv_handle = c_void;
type mpv_render_context = c_void;

#[repr(C)]
struct mpv_render_param {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event_property {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event_end_file {
    reason: c_int,
    error: c_int,
}

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;
const MPV_FORMAT_NODE: c_int = 6;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;
const MPV_FORMAT_NODE_MAP: c_int = 8;

#[repr(C)]
struct Node {
    value: NodeValue,
    format: c_int,
}

#[cfg(any(test, feature = "native-vot"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MpvTrack {
    pub id: i64,
    pub track_type: String,
    pub title: Option<String>,
    pub language: Option<String>,
    pub external: bool,
    pub selected: bool,
}

#[repr(C)]
union NodeValue {
    number: f64,
    integer: i64,
    flag: c_int,
    string: *const c_char,
    list: *const NodeList,
}

#[repr(C)]
struct NodeList {
    num: c_int,
    values: *const Node,
    keys: *const *const c_char,
}

impl Node {
    // All nodes and strings in an observed property belong to the current
    // mpv event and are consumed before the next call to mpv_wait_event.
    unsafe fn entries(&self, format: c_int) -> Option<(&NodeList, &[Node])> {
        if self.format != format {
            return None;
        }
        let list = unsafe { self.value.list.as_ref()? };
        let values = if list.num <= 0 {
            &[]
        } else {
            if list.values.is_null() {
                return None;
            }
            unsafe { std::slice::from_raw_parts(list.values, list.num as usize) }
        };
        Some((list, values))
    }

    unsafe fn field(&self, key: &[u8]) -> Option<&Node> {
        let (list, values) = unsafe { self.entries(MPV_FORMAT_NODE_MAP)? };
        if list.keys.is_null() {
            return None;
        }
        values.iter().enumerate().find_map(|(i, value)| {
            let key_ptr = unsafe { *list.keys.add(i) };
            if key_ptr.is_null() {
                return None;
            }
            let name = unsafe { CStr::from_ptr(key_ptr) };
            (name.to_bytes() == key).then_some(value)
        })
    }

    fn number(&self) -> Option<f64> {
        (self.format == MPV_FORMAT_DOUBLE).then(|| unsafe { self.value.number })
    }

    #[cfg(any(test, feature = "native-vot"))]
    fn integer(&self) -> Option<i64> {
        (self.format == MPV_FORMAT_INT64).then(|| unsafe { self.value.integer })
    }

    #[cfg(any(test, feature = "native-vot"))]
    fn flag(&self) -> Option<bool> {
        (self.format == MPV_FORMAT_FLAG).then(|| unsafe { self.value.flag != 0 })
    }

    #[cfg(any(test, feature = "native-vot"))]
    unsafe fn text(&self) -> Option<String> {
        if self.format != MPV_FORMAT_STRING {
            return None;
        }
        let value = unsafe { self.value.string };
        (!value.is_null()).then(|| unsafe { CStr::from_ptr(value).to_string_lossy().into_owned() })
    }

    #[cfg(any(test, feature = "native-vot"))]
    unsafe fn track(&self) -> Option<MpvTrack> {
        let id = unsafe { self.field(b"id")? }.integer()?;
        let track_type = unsafe { self.field(b"type")?.text()? };
        Some(MpvTrack {
            id,
            track_type,
            title: unsafe { self.field(b"title") }.and_then(|node| unsafe { node.text() }),
            language: unsafe { self.field(b"lang") }.and_then(|node| unsafe { node.text() }),
            external: unsafe { self.field(b"external") }
                .and_then(Node::flag)
                .unwrap_or(false),
            selected: unsafe { self.field(b"selected") }
                .and_then(Node::flag)
                .unwrap_or(false),
        })
    }

    #[cfg(any(test, feature = "native-vot"))]
    unsafe fn tracks(&self) -> Option<Vec<MpvTrack>> {
        let (_, entries) = unsafe { self.entries(MPV_FORMAT_NODE_ARRAY)? };
        Some(
            entries
                .iter()
                .filter_map(|node| unsafe { node.track() })
                .collect(),
        )
    }

    unsafe fn cache_state(&self) -> Option<PropValue> {
        let ranges = unsafe { self.field(b"seekable-ranges")? };
        let (_, ranges) = unsafe { ranges.entries(MPV_FORMAT_NODE_ARRAY)? };
        let ranges = ranges
            .iter()
            .filter_map(|entry| {
                let start = unsafe { entry.field(b"start")? }.number()?;
                let end = unsafe { entry.field(b"end")? }.number()?;
                (start.is_finite() && end.is_finite() && end > start).then_some((start, end))
            })
            .collect();
        let disk_bytes = unsafe { self.field(b"file-cache-bytes") }
            .filter(|n| n.format == MPV_FORMAT_INT64)
            .and_then(|n| u64::try_from(unsafe { n.value.integer }).ok())
            .unwrap_or(0);
        Some(PropValue::Cache { ranges, disk_bytes })
    }
}

const EV_SHUTDOWN: c_int = 1;
const EV_END_FILE: c_int = 7;
const EV_FILE_LOADED: c_int = 8;
const EV_PROPERTY_CHANGE: c_int = 22;
const EV_PLAYBACK_RESTART: c_int = 21;

const RP_API_TYPE: c_int = 1;
const RP_NEXT_FRAME_INFO: c_int = 11;
const RP_BLOCK_FOR_TARGET_TIME: c_int = 12;
const RP_SW_SIZE: c_int = 17;
const RP_SW_FORMAT: c_int = 18;
const RP_SW_STRIDE: c_int = 19;
const RP_SW_POINTER: c_int = 20;
const RENDER_UPDATE_FRAME: u64 = 1;
const FRAME_PRESENT: u64 = 1;
const FRAME_REDRAW: u64 = 2;
const FRAME_REPEAT: u64 = 4;

#[repr(C)]
#[derive(Default)]
struct RenderFrameInfo {
    flags: u64,
    target_time: i64,
}

struct Fns {
    create: unsafe extern "C" fn() -> *mut mpv_handle,
    initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    set_property_async:
        unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    command: unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut mpv_event,
    free: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    rc_create: unsafe extern "C" fn(
        *mut *mut mpv_render_context,
        *mut mpv_handle,
        *mut mpv_render_param,
    ) -> c_int,
    rc_set_update_callback: unsafe extern "C" fn(
        *mut mpv_render_context,
        Option<unsafe extern "C" fn(*mut c_void)>,
        *mut c_void,
    ),
    rc_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    rc_get_info: unsafe extern "C" fn(*mut mpv_render_context, mpv_render_param) -> c_int,
    rc_render: unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int,
    rc_free: unsafe extern "C" fn(*mut mpv_render_context),
    client_api_version: unsafe extern "C" fn() -> c_ulong,
}

#[cfg(windows)]
const LIBRARY_NAMES: &[&str] = &["libmpv-2.dll", "mpv-2.dll"];
#[cfg(target_os = "macos")]
const LIBRARY_NAMES: &[&str] = &["libmpv.2.dylib"];
#[cfg(not(any(windows, target_os = "macos")))]
const LIBRARY_NAMES: &[&str] = &["libmpv.so.2", "libmpv.so.1", "libmpv.so"];

#[cfg(windows)]
pub(super) const MISSING_WINDOWS_MPV: &str = "libmpv-2.dll is missing. Extract the entire Windows ZIP before opening streamtube.exe, or use the Windows installer.";

/// Linux lookup order for libmpv.
///
/// A distro's own `libmpv.so.2` (mpv ≥ 0.35) is tried before a bundled
/// `libmpv.so.1` (mpv 0.34, FFmpeg 4.4): seeking past the demuxer cache of
/// an HLS fMP4 stream corrupts VP9 packets there and playback freezes
/// forever (issue #178). No system libmpv.so.2 is worse than that, and
/// current distro builds (FFmpeg 9-era) seek these streams correctly — as
/// does the stack the Linux workflow now bundles. A bundled `libmpv.so.2`
/// still comes first, though: it ships with this build and is the one it
/// was tested against. The bundled `.so.1` is only a fallback, for systems
/// where no libmpv is installed at all.
#[cfg(target_os = "linux")]
fn linux_candidates(exe_dir: Option<&std::path::Path>) -> Vec<PathBuf> {
    // the AppImage carries its own libmpv in usr/lib, next to usr/bin
    let bundled = |name: &str| {
        exe_dir
            .map(|d| d.join("../lib").join(name))
            .filter(|p| p.is_file())
    };
    let [so2, so1, bare] = LIBRARY_NAMES else {
        unreachable!()
    };
    let mut c = Vec::new();
    if let Some(p) = bundled(so2) {
        c.push(p);
    }
    c.push(PathBuf::from(so2));
    if let Some(p) = bundled(so1) {
        c.push(p);
    }
    c.push(PathBuf::from(so1));
    c.push(PathBuf::from(bare));
    c
}

fn lib() -> Result<&'static (Library, Fns)> {
    static LIB: std::sync::OnceLock<Result<(Library, Fns), String>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        #[cfg(windows)]
        unsafe {
            preload_vulkan_loader();
        }
        #[cfg(any(windows, target_os = "linux"))]
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.to_path_buf()));
        // Linux fixes the whole order up front, plain names included.
        #[cfg(target_os = "linux")]
        let candidates = linux_candidates(exe_dir.as_deref());
        #[cfg(not(target_os = "linux"))]
        let mut candidates = Vec::new();
        #[cfg(windows)]
        if let Some(d) = &exe_dir {
            candidates.extend(LIBRARY_NAMES.iter().map(|name| d.join(name)));
        }
        #[cfg(windows)]
        candidates.push(PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/third_party/mpv/libmpv-2.dll"
        )));
        #[cfg(not(target_os = "linux"))]
        candidates.extend(LIBRARY_NAMES.iter().map(PathBuf::from));
        open_library(candidates)
    })
    .as_ref()
    .map_err(|e| anyhow!("{e}"))
}

fn open_library(candidates: impl IntoIterator<Item = PathBuf>) -> Result<(Library, Fns), String> {
    unsafe {
        let mut last_err = String::from("libmpv not found");
        // the error from a copy that is there but won't load says more than
        // "not found" from the names tried after it
        let mut first_real_err: Option<String> = None;
        for c in candidates {
            match Library::new(&c) {
                Ok(l) => {
                    macro_rules! sym {
                        ($n:literal) => {
                            *l.get(concat!($n, "\0").as_bytes())
                                .map_err(|e| e.to_string())?
                        };
                    }
                    let fns = Fns {
                        create: sym!("mpv_create"),
                        initialize: sym!("mpv_initialize"),
                        terminate_destroy: sym!("mpv_terminate_destroy"),
                        set_option_string: sym!("mpv_set_option_string"),
                        set_property_async: sym!("mpv_set_property_async"),
                        get_property: sym!("mpv_get_property"),
                        command: sym!("mpv_command"),
                        command_async: sym!("mpv_command_async"),
                        observe_property: sym!("mpv_observe_property"),
                        wait_event: sym!("mpv_wait_event"),
                        free: sym!("mpv_free"),
                        error_string: sym!("mpv_error_string"),
                        rc_create: sym!("mpv_render_context_create"),
                        rc_set_update_callback: sym!("mpv_render_context_set_update_callback"),
                        rc_update: sym!("mpv_render_context_update"),
                        rc_get_info: sym!("mpv_render_context_get_info"),
                        rc_render: sym!("mpv_render_context_render"),
                        rc_free: sym!("mpv_render_context_free"),
                        client_api_version: sym!("mpv_client_api_version"),
                    };
                    if crate::perf::on() {
                        let v = (fns.client_api_version)();
                        eprintln!(
                            "[mpv] loaded {} (client API {}.{})",
                            c.display(),
                            v >> 16,
                            v & 0xffff
                        );
                    }
                    return Ok((l, fns));
                }
                Err(e) => {
                    last_err = match e.source() {
                        Some(source) => format!("{} ({e}, {source})", c.display()),
                        None => format!("{} ({e})", c.display()),
                    };
                    if first_real_err.is_none() && c.is_absolute() && c.is_file() {
                        first_real_err = Some(last_err.clone());
                    }
                }
            }
        }
        #[cfg(windows)]
        if first_real_err.is_none() {
            return Err(MISSING_WINDOWS_MPV.into());
        }
        Err(first_real_err.unwrap_or(last_err))
    }
}

#[cfg(all(test, windows))]
mod windows_loader_tests {
    use super::{MISSING_WINDOWS_MPV, open_library};

    #[test]
    fn missing_dll_explains_how_to_open_the_portable_app() {
        let path = crate::store::data_dir()
            .join("missing-test-engine")
            .join("libmpv-2.dll");
        let error = open_library([path])
            .err()
            .expect("missing playback library");
        assert_eq!(error, MISSING_WINDOWS_MPV);
    }

    #[test]
    fn existing_dll_keeps_the_windows_loader_error() {
        let path = crate::store::data_dir().join("invalid-test-engine.dll");
        std::fs::write(&path, b"invalid DLL").unwrap();
        let error = open_library([path.clone()])
            .err()
            .expect("invalid playback library");
        assert!(error.contains(&*path.to_string_lossy()));
        assert!(error.contains("193"), "{error}");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_loader_tests {
    use super::linux_candidates;
    use std::path::{Path, PathBuf};

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("streamtube-mpv-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        // "bin" must exist: is_file() follows bin/../lib, and .. needs the real parent
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::create_dir_all(d.join("lib")).unwrap();
        d
    }

    fn bundled(dir: &Path, name: &str) {
        std::fs::write(dir.join("lib").join(name), b"").unwrap();
    }

    fn pos(candidates: &[PathBuf], name: &str) -> usize {
        candidates
            .iter()
            .position(|p| p.file_name().is_some_and(|n| n.to_str() == Some(name)))
            .unwrap_or_else(|| panic!("{name} missing: {candidates:?}"))
    }

    /// The 0.7.x AppImage bundles mpv 0.34 / FFmpeg 4.4, whose HLS demuxer
    /// freezes playback on fMP4 seeks (#178): the system's libmpv.so.2 must
    /// be tried before that bundled .so.1.
    #[test]
    fn system_libmpv2_beats_a_bundled_libmpv1() {
        let d = scratch("bundled1");
        bundled(&d, "libmpv.so.1");
        let c = linux_candidates(Some(&d.join("bin")));
        assert!(pos(&c, "libmpv.so.2") < pos(&c, "libmpv.so.1"), "{c:?}");
        // the .so.1 left in the list is the bundled copy, not the system's
        assert!(c.iter().any(|p| p.ends_with("lib/libmpv.so.1")), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_bundled_libmpv2_still_wins_over_the_system_one() {
        let d = scratch("bundled2");
        bundled(&d, "libmpv.so.2");
        bundled(&d, "libmpv.so.1");
        let c = linux_candidates(Some(&d.join("bin")));
        assert!(c[0].ends_with("lib/libmpv.so.2"), "{c:?}");
        assert!(pos(&c, "libmpv.so.2") < pos(&c, "libmpv.so.1"), "{c:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_a_bundled_library_the_plain_names_keep_their_order() {
        assert_eq!(
            linux_candidates(None),
            ["libmpv.so.2", "libmpv.so.1", "libmpv.so"]
                .iter()
                .map(PathBuf::from)
                .collect::<Vec<_>>()
        );
    }
}

/// libmpv-2.dll links against vulkan-1.dll, which Windows only has when the GPU
/// driver installed it (not with older Intel graphics such as HD 4000, or in
/// some VMs). Without it libmpv fails to load at all, even though playback here
/// never uses Vulkan. The app ships the Khronos loader in a sub-folder and loads
/// it only when the system has none; once a module named vulkan-1.dll is loaded,
/// Windows uses it to satisfy libmpv's import.
#[cfg(windows)]
unsafe fn preload_vulkan_loader() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::SeqCst) {
        return;
    }
    // system copy (System32), never one from the current directory
    let sys = std::env::var_os("SystemRoot")
        .map(|r| {
            std::path::PathBuf::from(r)
                .join("System32")
                .join("vulkan-1.dll")
        })
        .filter(|p| p.is_file());
    if sys.is_some() {
        return;
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.to_path_buf()))
    else {
        return;
    };
    for p in [
        dir.join("vulkan").join("vulkan-1.dll"),
        std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/third_party/vulkan/vulkan-1.dll"
        )),
    ] {
        if p.is_file() {
            if let Ok(l) = unsafe { Library::new(&p) } {
                // stays loaded for the life of the process
                std::mem::forget(l);
                return;
            }
        }
    }
}

pub fn available() -> bool {
    lib().is_ok()
}

#[derive(Clone, Debug)]
pub enum MpvEvent {
    FileLoaded,
    PlaybackRestart,
    EndFile { eof: bool, error: Option<String> },
    Prop(&'static str, PropValue),
    Frame,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum PropValue {
    Double(f64),
    Flag(bool),
    Str(String),
    Cache {
        ranges: Vec<(f64, f64)>,
        disk_bytes: u64,
    },
    #[cfg(any(test, feature = "native-vot"))]
    Tracks(Vec<MpvTrack>),
}

const OBSERVED: &[(&str, c_int)] = &[
    ("time-pos", MPV_FORMAT_DOUBLE),
    ("duration", MPV_FORMAT_DOUBLE),
    ("pause", MPV_FORMAT_FLAG),
    ("eof-reached", MPV_FORMAT_FLAG),
    ("paused-for-cache", MPV_FORMAT_FLAG),
    ("seeking", MPV_FORMAT_FLAG),
    ("demuxer-cache-time", MPV_FORMAT_DOUBLE),
    ("demuxer-cache-state", MPV_FORMAT_NODE),
    ("speed", MPV_FORMAT_DOUBLE),
    ("volume", MPV_FORMAT_DOUBLE),
    #[cfg(any(test, feature = "native-vot"))]
    ("mute", MPV_FORMAT_FLAG),
    ("dwidth", MPV_FORMAT_DOUBLE),
    ("dheight", MPV_FORMAT_DOUBLE),
    ("container-fps", MPV_FORMAT_DOUBLE),
    ("core-idle", MPV_FORMAT_FLAG),
    #[cfg(any(test, feature = "native-vot"))]
    ("avsync", MPV_FORMAT_DOUBLE),
    #[cfg(any(test, feature = "native-vot"))]
    ("track-list", MPV_FORMAT_NODE),
    ("audio-device-list", MPV_FORMAT_STRING),
];

#[cfg(windows)]
fn set_playback_awake(playing: bool) {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }

    let flags = ES_CONTINUOUS | if playing { ES_SYSTEM_REQUIRED } else { 0 };
    unsafe { SetThreadExecutionState(flags) };
}

struct Handle(*mut mpv_handle);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

struct RenderCtx(*mut mpv_render_context);
unsafe impl Send for RenderCtx {}

/// A rendered video frame (BGRA, alpha forced to 255).
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub picture_serial: u64,
}

struct RenderShared {
    wake: Mutex<bool>,
    cv: Condvar,
    target: Mutex<(u32, u32)>,
    frame: Mutex<Option<VideoFrame>>,
    presented_frames: AtomicU64,
    stop: AtomicBool,
    force: AtomicBool,
}

#[cfg(any(test, feature = "native-vot"))]
pub type MpvCommandReply = std::result::Result<(), String>;
#[cfg(any(test, feature = "native-vot"))]
type PendingCommands =
    Arc<Mutex<std::collections::HashMap<u64, futures::channel::oneshot::Sender<MpvCommandReply>>>>;

#[cfg(any(test, feature = "native-vot"))]
fn complete_command_reply(pending: &PendingCommands, id: u64, result: MpvCommandReply) -> bool {
    let Some(sender) = pending.lock().remove(&id) else {
        return false;
    };
    sender.send(result).is_ok()
}

#[cfg(any(test, feature = "native-vot"))]
fn fail_pending_commands(pending: &PendingCommands, reason: &str) {
    let senders: Vec<_> = pending.lock().drain().map(|(_, sender)| sender).collect();
    for sender in senders {
        let _ = sender.send(Err(reason.to_owned()));
    }
}

#[cfg(any(test, feature = "native-vot"))]
pub(crate) fn wait_command_reply_blocking(
    mut receiver: futures::channel::oneshot::Receiver<MpvCommandReply>,
    timeout: std::time::Duration,
    operation: &str,
) -> Result<()> {
    let started = std::time::Instant::now();
    loop {
        match receiver.try_recv() {
            Ok(Some(Ok(()))) => return Ok(()),
            Ok(Some(Err(error))) => return Err(anyhow!("{operation} failed: {error}")),
            Ok(None) => {}
            Err(_) => return Err(anyhow!("{operation} reply channel was cancelled")),
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return Err(anyhow!("timed out waiting for {operation}"));
        }
        std::thread::sleep(
            std::time::Duration::from_millis(20).min(timeout.saturating_sub(elapsed)),
        );
    }
}

#[cfg(any(test, feature = "native-vot"))]
fn validate_external_audio_url(url: &str) -> Result<()> {
    let parsed = url::Url::parse(url).map_err(|_| anyhow!("invalid external audio URL"))?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port_or_known_default() != Some(443)
    {
        return Err(anyhow!("external audio URL must use plain HTTPS"));
    }
    Ok(())
}

#[cfg(any(test, feature = "native-vot"))]
fn format_mix_gain(gain: f64) -> Result<String> {
    if !gain.is_finite() || !(0.0..=4.0).contains(&gain) {
        return Err(anyhow!("audio mix gain must be between 0 and 4"));
    }
    let mut value = format!("{gain:.3}");
    while value.contains('.') && value.ends_with('0') {
        value.pop();
    }
    if value.ends_with('.') {
        value.pop();
    }
    Ok(value)
}

/// Builds a libavfilter graph using the actual mpv audio track IDs.
/// The graph is safe to pass as one argument to the mpv set command.
#[cfg(any(test, feature = "native-vot"))]
pub fn build_translation_mix_graph(
    original_audio_id: i64,
    translated_audio_id: i64,
    config: &TranslationMixConfig,
) -> Result<String> {
    if original_audio_id < 0 || translated_audio_id < 0 || original_audio_id == translated_audio_id
    {
        return Err(anyhow!("invalid or duplicate mpv audio track IDs"));
    }
    let original_gain = format_mix_gain(config.original_gain)?;
    let translated_gain = format_mix_gain(config.translated_gain)?;

    if let Some(strength) = config.ducking_strength {
        if !strength.is_finite() || !(0.0..=1.0).contains(&strength) {
            return Err(anyhow!("audio ducking strength must be between 0 and 1"));
        }
        let strength = format_mix_gain(strength)?;
        Ok(format!(
            "[aid{original_audio_id}]volume={original_gain}[orig];[aid{translated_audio_id}]volume={translated_gain},asplit=2[voice][side];[orig][side]sidechaincompress=threshold=0.012:ratio=20:attack=110:release=600:detection=rms:mix={strength}[ducked];[ducked][voice]amix=inputs=2:normalize=0[ao]"
        ))
    } else {
        Ok(format!(
            "[aid{original_audio_id}]volume={original_gain}[orig];[aid{translated_audio_id}]volume={translated_gain}[voice];[orig][voice]amix=inputs=2:normalize=0[ao]"
        ))
    }
}

#[cfg(any(test, feature = "native-vot"))]
fn find_added_audio_track(
    tracks: &[MpvTrack],
    previous_ids: &std::collections::HashSet<i64>,
) -> Option<MpvTrack> {
    tracks
        .iter()
        .find(|track| track.track_type == "audio" && !previous_ids.contains(&track.id))
        .cloned()
}

#[cfg(any(test, feature = "native-vot"))]
const COMMAND_REPLY_BASE: u64 = 1 << 63;
#[cfg(any(test, feature = "native-vot"))]
const EV_COMMAND_REPLY: c_int = 5;

pub struct Mpv {
    h: Arc<Handle>,
    render: Arc<RenderShared>,
    threads: Mutex<Vec<std::thread::JoinHandle<()>>>,
    #[cfg(any(test, feature = "native-vot"))]
    tracks: Arc<Mutex<Vec<MpvTrack>>>,
    #[cfg(any(test, feature = "native-vot"))]
    tracks_ready: Arc<AtomicBool>,
    #[cfg(any(test, feature = "native-vot"))]
    pending_commands: PendingCommands,
    #[cfg(any(test, feature = "native-vot"))]
    next_command_id: AtomicU64,
}

/// The shortest time between two rendered pictures (60 a second).
const MIN_FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_micros(16_400);

unsafe extern "C" fn on_render_update(ctx: *mut c_void) {
    let shared = unsafe { &*(ctx as *const RenderShared) };
    let mut w = shared.wake.lock();
    *w = true;
    shared.cv.notify_one();
}

#[repr(C, align(64))]
#[derive(Clone, Copy)]
struct Block([u8; 64]);

impl Mpv {
    /// Creates a player. `events` receives property changes and frame notifications.
    pub fn new(
        options: &[(&str, &str)],
        events: impl Fn(MpvEvent) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let (_, f) = lib()?;
        let events = Arc::new(events);
        unsafe {
            let h = (f.create)();
            if h.is_null() {
                return Err(anyhow!("mpv_create failed"));
            }
            for (k, v) in options {
                let k = CString::new(*k)?;
                let v = CString::new(*v)?;
                (f.set_option_string)(h, k.as_ptr(), v.as_ptr());
            }
            let rc = (f.initialize)(h);
            if rc < 0 {
                return Err(anyhow!("mpv_initialize failed: {}", err_str(rc)));
            }
            for (i, (name, fmt)) in OBSERVED.iter().enumerate() {
                let n = CString::new(*name)?;
                (f.observe_property)(h, i as u64, n.as_ptr(), *fmt);
            }
            #[cfg(any(test, feature = "native-vot"))]
            let tracks = Arc::new(Mutex::new(Vec::<MpvTrack>::new()));
            #[cfg(any(test, feature = "native-vot"))]
            let tracks_ready = Arc::new(AtomicBool::new(false));
            #[cfg(any(test, feature = "native-vot"))]
            let pending_commands: PendingCommands =
                Arc::new(Mutex::new(std::collections::HashMap::new()));
            let render = Arc::new(RenderShared {
                wake: Mutex::new(false),
                cv: Condvar::new(),
                target: Mutex::new((640, 360)),
                frame: Mutex::new(None),
                presented_frames: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                force: AtomicBool::new(false),
            });
            // render context
            let api = CString::new("sw")?;
            let mut params = [
                mpv_render_param {
                    kind: RP_API_TYPE,
                    data: api.as_ptr() as *mut c_void,
                },
                mpv_render_param {
                    kind: 0,
                    data: std::ptr::null_mut(),
                },
            ];
            let mut rctx: *mut mpv_render_context = std::ptr::null_mut();
            let rc = (f.rc_create)(&mut rctx, h, params.as_mut_ptr());
            if rc < 0 {
                (f.terminate_destroy)(h);
                return Err(anyhow!("render context: {}", err_str(rc)));
            }
            (f.rc_set_update_callback)(
                rctx,
                Some(on_render_update),
                Arc::as_ptr(&render) as *mut c_void,
            );

            let handle = Arc::new(Handle(h));
            let mpv = Arc::new(Mpv {
                h: handle.clone(),
                render: render.clone(),
                threads: Mutex::new(Vec::new()),
                #[cfg(any(test, feature = "native-vot"))]
                tracks: tracks.clone(),
                #[cfg(any(test, feature = "native-vot"))]
                tracks_ready: tracks_ready.clone(),
                #[cfg(any(test, feature = "native-vot"))]
                pending_commands: pending_commands.clone(),
                #[cfg(any(test, feature = "native-vot"))]
                next_command_id: AtomicU64::new(COMMAND_REPLY_BASE),
            });

            // event thread
            let ev_handle = handle.clone();
            let ev_cb = events.clone();
            #[cfg(any(test, feature = "native-vot"))]
            let ev_tracks = tracks.clone();
            #[cfg(any(test, feature = "native-vot"))]
            let ev_tracks_ready = tracks_ready.clone();
            #[cfg(any(test, feature = "native-vot"))]
            let ev_pending_commands = pending_commands.clone();
            let t1 = std::thread::Builder::new().name("mpv-events".into()).spawn(move || {
                let (_, f) = lib().unwrap();
                loop {
                    let e = (f.wait_event)(ev_handle.0, -1.0);
                    if e.is_null() {
                        continue;
                    }
                    let e = &*e;
                    match e.event_id {
                        0 => {}
                        EV_SHUTDOWN => {
                            #[cfg(any(test, feature = "native-vot"))]
                            fail_pending_commands(
                                &ev_pending_commands,
                                "mpv shut down before the command replied",
                            );
                            ev_cb(MpvEvent::Shutdown);
                            break;
                        }
                        EV_FILE_LOADED => ev_cb(MpvEvent::FileLoaded),
                        EV_PLAYBACK_RESTART => ev_cb(MpvEvent::PlaybackRestart),
                        #[cfg(any(test, feature = "native-vot"))]
                        EV_COMMAND_REPLY => {
                            if e.reply_userdata >= COMMAND_REPLY_BASE {
                                let result = if e.error < 0 {
                                    Err(err_str(e.error))
                                } else {
                                    Ok(())
                                };
                                complete_command_reply(&ev_pending_commands, e.reply_userdata, result);
                            }
                        }
                        EV_END_FILE => {
                            let d = &*(e.data as *const mpv_event_end_file);
                            // reason: 0 eof, 2 stop, 3 quit, 4 error, 5 redirect
                            ev_cb(MpvEvent::EndFile {
                                eof: d.reason == 0,
                                error: (d.reason == 4).then(|| err_str(d.error)),
                            });
                        }
                        EV_PROPERTY_CHANGE => {
                            let p = &*(e.data as *const mpv_event_property);
                            let idx = e.reply_userdata as usize;
                            if idx < OBSERVED.len() {
                                let name = OBSERVED[idx].0;
                                let val = if p.data.is_null() {
                                    None
                                } else {
                                    match p.format {
                                        MPV_FORMAT_DOUBLE => Some(PropValue::Double(*(p.data as *const f64))),
                                        MPV_FORMAT_FLAG => Some(PropValue::Flag(*(p.data as *const c_int) != 0)),
                                        MPV_FORMAT_NODE if name == "demuxer-cache-state" => (&*p.data.cast::<Node>()).cache_state(),
                                        #[cfg(any(test, feature = "native-vot"))]
                                        MPV_FORMAT_NODE if name == "track-list" => {
                                            let current = (&*p.data.cast::<Node>()).tracks();
                                            current.map(|current| {
                                                *ev_tracks.lock() = current.clone();
                                                ev_tracks_ready.store(true, Ordering::Release);
                                                PropValue::Tracks(current)
                                            })
                                        }
                                        MPV_FORMAT_STRING => {
                                            let s = *(p.data as *const *const c_char);
                                            (!s.is_null()).then(|| PropValue::Str(CStr::from_ptr(s).to_string_lossy().into_owned()))
                                        }
                                        _ => None,
                                    }
                                };
                                #[cfg(windows)]
                                if name == "core-idle" {
                                    set_playback_awake(matches!(val.as_ref(), Some(PropValue::Flag(false))));
                                }
                                if let Some(v) = val {
                                    ev_cb(MpvEvent::Prop(name, v));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                #[cfg(windows)]
                set_playback_awake(false);
            })?;

            // render thread
            let r = render.clone();
            let frame_cb = events.clone();
            let rc_ptr = RenderCtx(rctx);
            let t2 = std::thread::Builder::new()
                .name("mpv-render".into())
                .spawn(move || {
                    let rc_ptr = rc_ptr;
                    let (_, f) = lib().unwrap();
                    let mut buf: Vec<Block> = Vec::new();
                    let mut last_size = (0u32, 0u32);
                    let mut last_render = std::time::Instant::now() - MIN_FRAME_INTERVAL;
                    let fmt = CString::new("bgr0").unwrap();
                    loop {
                        {
                            let mut w = r.wake.lock();
                            while !*w && !r.stop.load(Ordering::Relaxed) {
                                r.cv.wait(&mut w);
                            }
                            *w = false;
                        }
                        if r.stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let flags = (f.rc_update)(rc_ptr.0);
                        let forced = r.force.swap(false, Ordering::Relaxed);
                        if flags & RENDER_UPDATE_FRAME == 0 && !forced {
                            continue;
                        }
                        // At most 60 pictures a second: a 60 fps video at 2x would otherwise
                        // render, copy and upload 120 full frames a second and fall behind
                        // (stutter, then freezes). mpv drops the frames that arrive meanwhile
                        // and the next render shows the newest one.
                        if !forced {
                            let since = last_render.elapsed();
                            if since < MIN_FRAME_INTERVAL {
                                std::thread::sleep(MIN_FRAME_INTERVAL - since);
                            }
                        }
                        last_render = std::time::Instant::now();
                        let (tw, th) = *r.target.lock();
                        let w = ((tw.max(16) + 15) / 16) * 16;
                        let h = th.max(16);
                        let stride = w as usize * 4;
                        let bytes = stride * h as usize;
                        let blocks = bytes.div_ceil(64);
                        if (w, h) != last_size {
                            // a new size reinterprets the old pixels at a different stride, which
                            // shows up as streaks until mpv has a frame to draw: start from black
                            last_size = (w, h);
                            buf.clear();
                            buf.resize(blocks, Block([0; 64]));
                        }
                        let mut size = [w as c_int, h as c_int];
                        let mut stride_v: usize = stride;
                        let mut no_block: c_int = 0;
                        let mut params = [
                            mpv_render_param {
                                kind: RP_SW_SIZE,
                                data: size.as_mut_ptr() as *mut c_void,
                            },
                            mpv_render_param {
                                kind: RP_SW_FORMAT,
                                data: fmt.as_ptr() as *mut c_void,
                            },
                            mpv_render_param {
                                kind: RP_SW_STRIDE,
                                data: &mut stride_v as *mut usize as *mut c_void,
                            },
                            mpv_render_param {
                                kind: RP_SW_POINTER,
                                data: buf.as_mut_ptr() as *mut c_void,
                            },
                            mpv_render_param {
                                kind: RP_BLOCK_FOR_TARGET_TIME,
                                data: &mut no_block as *mut c_int as *mut c_void,
                            },
                            mpv_render_param {
                                kind: 0,
                                data: std::ptr::null_mut(),
                            },
                        ];
                        let t0 = std::time::Instant::now();
                        let mut info = RenderFrameInfo::default();
                        let param = mpv_render_param {
                            kind: RP_NEXT_FRAME_INFO,
                            data: (&mut info as *mut RenderFrameInfo).cast(),
                        };
                        let info_result = (f.rc_get_info)(rc_ptr.0, param);
                        let rc = (f.rc_render)(rc_ptr.0, params.as_mut_ptr());
                        crate::perf::add(
                            &crate::perf::MPV_RENDER_US,
                            t0.elapsed().as_micros() as u64,
                        );
                        crate::perf::add(&crate::perf::MPV_FRAMES, 1);
                        if rc < 0 {
                            continue;
                        }
                        // one pass: copy each pixel out with its padding byte set to opaque
                        // (the buffer is 64-byte aligned, so reading it as u32 is fine)
                        let src = std::slice::from_raw_parts(buf.as_ptr() as *const u32, bytes / 4);
                        let opaque = u32::from_ne_bytes([0, 0, 0, 0xFF]);
                        // a frame the UI never picked up gives its buffer back; otherwise a
                        // fresh one, written once (not zeroed first: ~8 MB a frame at 1080p)
                        let mut data = r
                            .frame
                            .lock()
                            .take()
                            .map(|f| f.data)
                            .filter(|d| d.capacity() >= bytes)
                            .unwrap_or_default();
                        data.clear();
                        data.reserve_exact(bytes);
                        for (d, s) in data.spare_capacity_mut()[..bytes]
                            .chunks_exact_mut(4)
                            .zip(src)
                        {
                            for (o, b) in d.iter_mut().zip((s | opaque).to_ne_bytes()) {
                                o.write(b);
                            }
                        }
                        // SAFETY: the loop above wrote all `bytes` bytes (bytes is w*h*4, src has w*h pixels)
                        data.set_len(bytes);
                        // Resizing the window and redrawing subtitles can both
                        // repaint the last picture while the decoder is stuck.
                        let new_picture = if info_result >= 0 {
                            info.flags & (FRAME_PRESENT | FRAME_REDRAW | FRAME_REPEAT)
                                == FRAME_PRESENT
                        } else {
                            flags & RENDER_UPDATE_FRAME != 0
                        };
                        let picture_serial = if new_picture {
                            r.presented_frames.fetch_add(1, Ordering::Relaxed) + 1
                        } else {
                            r.presented_frames.load(Ordering::Relaxed)
                        };
                        *r.frame.lock() = Some(VideoFrame {
                            width: w,
                            height: h,
                            data,
                            picture_serial,
                        });
                        frame_cb(MpvEvent::Frame);
                    }
                    (f.rc_free)(rc_ptr.0);
                })?;
            mpv.threads.lock().extend([t1, t2]);
            Ok(mpv)
        }
    }

    /// Sets the size frames are rendered at (physical pixels).
    pub fn set_render_size(&self, w: u32, h: u32) {
        let mut t = self.render.target.lock();
        let (w, h) = (w.clamp(16, 3840), h.clamp(16, 2160));
        if *t != (w, h) {
            *t = (w, h);
            drop(t);
            self.redraw();
        }
    }

    /// Forces a re-render of the current frame (e.g. after resize while paused).
    pub fn redraw(&self) {
        self.render.force.store(true, Ordering::Relaxed);
        let mut w = self.render.wake.lock();
        *w = true;
        self.render.cv.notify_one();
    }

    pub fn presented_frames(&self) -> u64 {
        self.render.presented_frames.load(Ordering::Relaxed)
    }

    pub fn take_frame(&self) -> Option<VideoFrame> {
        self.render.frame.lock().take()
    }

    /// Returns a snapshot of the most recently observed mpv track-list.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn tracks(&self) -> Vec<MpvTrack> {
        self.tracks.lock().clone()
    }

    /// True after mpv has delivered the first observed track-list snapshot.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn tracks_ready(&self) -> bool {
        self.tracks_ready.load(Ordering::Acquire)
    }

    /// Runs an mpv command asynchronously and resolves only when libmpv emits
    /// the matching command-reply event. Await this receiver off the GPUI thread.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn command_with_reply(
        &self,
        args: &[&str],
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        if args.is_empty() {
            return Err(anyhow!("mpv command cannot be empty"));
        }
        let cs: Vec<CString> = args
            .iter()
            .map(|arg| CString::new(*arg))
            .collect::<std::result::Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let (_, f) = lib()?;
        let id = self
            .next_command_id
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current.checked_add(1)
            })
            .map_err(|_| anyhow!("mpv command reply ID space exhausted"))?;
        if id < COMMAND_REPLY_BASE {
            return Err(anyhow!("mpv command reply ID space exhausted"));
        }
        let (sender, receiver) = futures::channel::oneshot::channel();
        self.pending_commands.lock().insert(id, sender);

        let rc = unsafe { (f.command_async)(self.h.0, id, ptrs.as_mut_ptr()) };
        if rc < 0 {
            self.pending_commands.lock().remove(&id);
            return Err(anyhow!("mpv command {:?}: {}", args.first(), err_str(rc)));
        }
        Ok(receiver)
    }

    /// Adds an HTTPS external audio track and returns its asynchronous reply.
    /// Call only after the current video's Yandex translation has completed and
    /// the returned HTTPS audio URL has passed validation.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn add_external_audio_track(
        &self,
        url: &str,
        title: &str,
        language: &str,
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        validate_external_audio_url(url)?;
        // Keep the original track selected. The translation mix references the
        // external track by ID; selecting it here would leave mpv on the removed
        // track when the mix is later cleared.
        self.command_with_reply(&["audio-add", url, "auto", title, language])
    }

    /// Blocking helper: waits for audio-add acknowledgement and then for the
    /// matching new audio track to appear in track-list. Call only on a
    /// background/blocking executor, never on the GPUI thread.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn add_external_audio_track_and_wait(
        &self,
        url: &str,
        title: &str,
        language: &str,
        timeout: std::time::Duration,
    ) -> Result<MpvTrack> {
        let started = std::time::Instant::now();
        while !self.tracks_ready() {
            if started.elapsed() >= timeout {
                return Err(anyhow!("timed out waiting for the initial mpv track-list"));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let existing_ids: std::collections::HashSet<i64> =
            self.tracks().into_iter().map(|track| track.id).collect();
        let mut reply = self.add_external_audio_track(url, title, language)?;

        loop {
            match reply.try_recv() {
                Ok(Some(Ok(()))) => break,
                Ok(Some(Err(error))) => return Err(anyhow!("mpv audio-add failed: {error}")),
                Ok(None) => {}
                Err(_) => return Err(anyhow!("mpv audio-add reply channel was cancelled")),
            }
            if started.elapsed() >= timeout {
                return Err(anyhow!("timed out waiting for mpv audio-add reply"));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }

        loop {
            let current_tracks = self.tracks();
            if let Some(track) = find_added_audio_track(&current_tracks, &existing_ids) {
                return Ok(track);
            }
            if started.elapsed() >= timeout {
                return Err(anyhow!(
                    "mpv acknowledged audio-add but track-list did not update"
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Applies a two-track mix using mpv's track IDs and the requested gains.
    /// Await the reply off-thread; never wait for it on the GPUI event thread.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn set_translation_mix_graph(
        &self,
        original_audio_id: i64,
        translated_audio_id: i64,
        config: &TranslationMixConfig,
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        let graph = build_translation_mix_graph(original_audio_id, translated_audio_id, config)?;
        self.command_with_reply(&["set", "lavfi-complex", &graph])
    }

    /// Queues a mix graph replacement without waiting for mpv's command reply.
    /// Suitable for frequent slider previews on the GPUI event thread.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn apply_translation_mix_graph(
        &self,
        original_audio_id: i64,
        translated_audio_id: i64,
        config: &TranslationMixConfig,
    ) -> Result<()> {
        let graph = build_translation_mix_graph(original_audio_id, translated_audio_id, config)?;
        self.command(&["set", "lavfi-complex", &graph])
    }

    /// Removes the complex graph and returns to mpv's normal track selection.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn clear_translation_mix_graph(
        &self,
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        self.command_with_reply(&["set", "lavfi-complex", ""])
    }

    /// Applies the translation mix and waits for mpv to acknowledge it.
    /// Call only from a background/blocking executor.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn set_translation_mix_graph_blocking(
        &self,
        original_audio_id: i64,
        translated_audio_id: i64,
        config: &TranslationMixConfig,
        timeout: std::time::Duration,
    ) -> Result<()> {
        let reply =
            self.set_translation_mix_graph(original_audio_id, translated_audio_id, config)?;
        wait_command_reply_blocking(reply, timeout, "set translation audio mix")
    }

    /// Blocking cleanup for stop/reload/cancel paths. It attempts to clear the
    /// complex graph before removing the translated track, even if graph reset
    /// reports an error. Call only on a background/blocking executor.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn cleanup_translation_audio_blocking(
        &self,
        track_id: i64,
        timeout: std::time::Duration,
    ) -> Result<()> {
        let started = std::time::Instant::now();
        let clear_result = self
            .clear_translation_mix_graph()
            .and_then(|reply| wait_command_reply_blocking(reply, timeout, "clear lavfi-complex"));

        let remaining = timeout.saturating_sub(started.elapsed());
        let remove_result = self.remove_audio_track(track_id).and_then(|reply| {
            wait_command_reply_blocking(reply, remaining, "remove translated audio track")
        });

        match (clear_result, remove_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(clear), Ok(())) => Err(anyhow!("track removed, but graph reset failed: {clear}")),
            (Ok(()), Err(remove)) => {
                Err(anyhow!("graph reset, but track removal failed: {remove}"))
            }
            (Err(clear), Err(remove)) => Err(anyhow!(
                "graph reset failed: {clear}; track removal also failed: {remove}"
            )),
        }
    }

    /// Selects an existing audio track by its mpv track ID.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn select_audio_track(
        &self,
        track_id: i64,
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        if track_id < 0 {
            return Err(anyhow!("invalid mpv audio track ID"));
        }
        self.command_with_reply(&["set", "aid", &track_id.to_string()])
    }

    /// Selects an existing audio track and waits for mpv to acknowledge it.
    /// Call only from a background/blocking executor.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn select_audio_track_blocking(
        &self,
        track_id: i64,
        timeout: std::time::Duration,
    ) -> Result<()> {
        let reply = self.select_audio_track(track_id)?;
        wait_command_reply_blocking(reply, timeout, "restore original audio track")
    }

    /// Removes an external audio track by ID from the current track-list.
    #[cfg(any(test, feature = "native-vot"))]
    pub fn remove_audio_track(
        &self,
        track_id: i64,
    ) -> Result<futures::channel::oneshot::Receiver<MpvCommandReply>> {
        if track_id < 0 {
            return Err(anyhow!("invalid mpv audio track ID"));
        }
        self.command_with_reply(&["audio-remove", &track_id.to_string()])
    }

    pub fn command(&self, args: &[&str]) -> Result<()> {
        let (_, f) = lib()?;
        let cs: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).unwrap_or_default())
            .collect();
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (f.command_async)(self.h.0, 0, ptrs.as_mut_ptr()) };
        if rc < 0 {
            Err(anyhow!("mpv command {:?}: {}", args.first(), err_str(rc)))
        } else {
            Ok(())
        }
    }

    pub fn command_sync(&self, args: &[&str]) -> Result<()> {
        let (_, f) = lib()?;
        let cs: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).unwrap_or_default())
            .collect();
        let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (f.command)(self.h.0, ptrs.as_mut_ptr()) };
        if rc < 0 {
            Err(anyhow!("mpv command {:?}: {}", args.first(), err_str(rc)))
        } else {
            Ok(())
        }
    }

    // async, like `command`: setting properties from the UI never waits on mpv's
    // dispatch lock while the core thread is opening or tearing down a stream
    pub fn set(&self, name: &str, value: &str) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            let v = CString::new(value).unwrap_or_default();
            let mut p: *const c_char = v.as_ptr();
            unsafe {
                (f.set_property_async)(
                    self.h.0,
                    0,
                    n.as_ptr(),
                    MPV_FORMAT_STRING,
                    &mut p as *mut *const c_char as *mut c_void,
                );
            }
        }
    }

    pub fn set_f64(&self, name: &str, mut value: f64) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            unsafe {
                (f.set_property_async)(
                    self.h.0,
                    0,
                    n.as_ptr(),
                    MPV_FORMAT_DOUBLE,
                    &mut value as *mut f64 as *mut c_void,
                );
            }
        }
    }

    pub fn set_flag(&self, name: &str, value: bool) {
        if let Ok((_, f)) = lib() {
            let n = CString::new(name).unwrap_or_default();
            let mut v: c_int = value as c_int;
            unsafe {
                (f.set_property_async)(
                    self.h.0,
                    0,
                    n.as_ptr(),
                    MPV_FORMAT_FLAG,
                    &mut v as *mut c_int as *mut c_void,
                );
            }
        }
    }

    pub fn get_f64(&self, name: &str) -> Option<f64> {
        let (_, f) = lib().ok()?;
        let n = CString::new(name).ok()?;
        let mut v: f64 = 0.0;
        let t = std::time::Instant::now();
        let rc = unsafe {
            (f.get_property)(
                self.h.0,
                n.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut v as *mut f64 as *mut c_void,
            )
        };
        if crate::perf::on() && t.elapsed() > std::time::Duration::from_millis(30) {
            eprintln!(
                "[mpv] slow get {name}: {:?} on {:?}",
                t.elapsed(),
                std::thread::current().name()
            );
        }
        (rc >= 0).then_some(v)
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        let (_, f) = lib().ok()?;
        let n = CString::new(name).ok()?;
        let mut p: *mut c_char = std::ptr::null_mut();
        let t = std::time::Instant::now();
        let rc = unsafe {
            (f.get_property)(
                self.h.0,
                n.as_ptr(),
                MPV_FORMAT_STRING,
                &mut p as *mut *mut c_char as *mut c_void,
            )
        };
        if crate::perf::on() && t.elapsed() > std::time::Duration::from_millis(30) {
            eprintln!(
                "[mpv] slow get {name}: {:?} on {:?}",
                t.elapsed(),
                std::thread::current().name()
            );
        }
        if rc < 0 || p.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() };
        unsafe { (f.free)(p as *mut c_void) };
        Some(s)
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.render.stop.store(true, Ordering::Relaxed);
        {
            let mut w = self.render.wake.lock();
            *w = true;
            self.render.cv.notify_all();
        }
        let threads: Vec<_> = self.threads.lock().drain(..).collect();
        let mut it = threads.into_iter();
        let ev = it.next();
        // 1) join the render thread (it frees the render context)
        for t in it {
            let _ = t.join();
        }
        // 2) ask the core to quit; the event thread exits on SHUTDOWN
        let _ = self.command_sync(&["quit"]);
        if let Some(t) = ev {
            let _ = t.join();
        }
        // 3) destroy once nobody is waiting on the handle
        if let Ok((_, f)) = lib() {
            unsafe {
                (f.terminate_destroy)(self.h.0);
            }
        }
    }
}

fn err_str(rc: c_int) -> String {
    lib()
        .ok()
        .map(|(_, f)| unsafe {
            CStr::from_ptr((f.error_string)(rc))
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| rc.to_string())
}

#[cfg(test)]
mod native_track_tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn parses_track_list_node_into_owned_track_values() {
        let key_id = CString::new("id").unwrap();
        let key_type = CString::new("type").unwrap();
        let key_title = CString::new("title").unwrap();
        let key_lang = CString::new("lang").unwrap();
        let key_external = CString::new("external").unwrap();
        let key_selected = CString::new("selected").unwrap();
        let audio_type = CString::new("audio").unwrap();
        let title = CString::new("Translated Russian").unwrap();
        let language = CString::new("ru").unwrap();

        let fields = [
            Node {
                value: NodeValue { integer: 7 },
                format: MPV_FORMAT_INT64,
            },
            Node {
                value: NodeValue {
                    string: audio_type.as_ptr(),
                },
                format: MPV_FORMAT_STRING,
            },
            Node {
                value: NodeValue {
                    string: title.as_ptr(),
                },
                format: MPV_FORMAT_STRING,
            },
            Node {
                value: NodeValue {
                    string: language.as_ptr(),
                },
                format: MPV_FORMAT_STRING,
            },
            Node {
                value: NodeValue { flag: 1 },
                format: MPV_FORMAT_FLAG,
            },
            Node {
                value: NodeValue { flag: 1 },
                format: MPV_FORMAT_FLAG,
            },
        ];
        let keys = [
            key_id.as_ptr(),
            key_type.as_ptr(),
            key_title.as_ptr(),
            key_lang.as_ptr(),
            key_external.as_ptr(),
            key_selected.as_ptr(),
        ];
        let map = NodeList {
            num: fields.len() as c_int,
            values: fields.as_ptr(),
            keys: keys.as_ptr(),
        };
        let track_node = Node {
            value: NodeValue { list: &map },
            format: MPV_FORMAT_NODE_MAP,
        };
        let items = [track_node];
        let list = NodeList {
            num: items.len() as c_int,
            values: items.as_ptr(),
            keys: std::ptr::null(),
        };
        let root = Node {
            value: NodeValue { list: &list },
            format: MPV_FORMAT_NODE_ARRAY,
        };

        let parsed = unsafe { root.tracks() }.unwrap();
        assert_eq!(
            parsed,
            vec![MpvTrack {
                id: 7,
                track_type: "audio".into(),
                title: Some("Translated Russian".into()),
                language: Some("ru".into()),
                external: true,
                selected: true,
            }]
        );
        // The parser copies all borrowed libmpv event data.
        drop(root);
        assert_eq!(parsed[0].title.as_deref(), Some("Translated Russian"));
    }

    #[test]
    fn track_list_parser_rejects_wrong_root_format() {
        let node = Node {
            value: NodeValue { integer: 0 },
            format: MPV_FORMAT_INT64,
        };
        assert!(unsafe { node.tracks() }.is_none());
    }

    #[test]
    fn command_reply_completes_only_the_matching_waiter() {
        let pending: PendingCommands = Arc::new(Mutex::new(std::collections::HashMap::new()));
        let (sender, mut receiver) = futures::channel::oneshot::channel();
        pending.lock().insert(COMMAND_REPLY_BASE + 4, sender);

        assert!(complete_command_reply(
            &pending,
            COMMAND_REPLY_BASE + 4,
            Ok(())
        ));
        assert_eq!(receiver.try_recv().unwrap(), Some(Ok(())));
        assert!(!complete_command_reply(
            &pending,
            COMMAND_REPLY_BASE + 4,
            Ok(())
        ));
        assert!(pending.lock().is_empty());
    }

    #[test]
    fn command_reply_preserves_mpv_error_and_shutdown_fails_pending_waiters() {
        let pending: PendingCommands = Arc::new(Mutex::new(std::collections::HashMap::new()));
        let (sender_error, mut receiver_error) = futures::channel::oneshot::channel();
        let (sender_shutdown, mut receiver_shutdown) = futures::channel::oneshot::channel();
        pending.lock().insert(COMMAND_REPLY_BASE + 1, sender_error);
        pending
            .lock()
            .insert(COMMAND_REPLY_BASE + 2, sender_shutdown);

        assert!(complete_command_reply(
            &pending,
            COMMAND_REPLY_BASE + 1,
            Err("invalid audio track".into())
        ));
        assert_eq!(
            receiver_error.try_recv().unwrap(),
            Some(Err("invalid audio track".into()))
        );

        fail_pending_commands(&pending, "mpv shut down");
        assert_eq!(
            receiver_shutdown.try_recv().unwrap(),
            Some(Err("mpv shut down".into()))
        );
        assert!(pending.lock().is_empty());
    }

    #[test]
    fn translated_audio_url_must_be_plain_https() {
        assert!(validate_external_audio_url("https://cdn.example.invalid/audio.mp3").is_ok());
        assert!(validate_external_audio_url("http://cdn.example.invalid/audio.mp3").is_err());
        assert!(
            validate_external_audio_url("https://user:pass@cdn.example.invalid/audio.mp3").is_err()
        );
        assert!(validate_external_audio_url("https://cdn.example.invalid:8443/audio.mp3").is_err());
        assert!(validate_external_audio_url("file:///tmp/audio.mp3").is_err());
    }
}

#[cfg(test)]
mod mix_graph_tests {
    use super::*;

    #[test]
    fn fixed_mix_uses_independent_gains_and_no_sidechain() {
        let config = TranslationMixConfig {
            original_gain: 0.35,
            translated_gain: 2.4,
            ducking_strength: None,
        };
        let graph = build_translation_mix_graph(3, 9, &config).unwrap();

        assert_eq!(
            graph,
            "[aid3]volume=0.35[orig];[aid9]volume=2.4[voice];[orig][voice]amix=inputs=2:normalize=0[ao]"
        );
        assert!(!graph.contains("sidechaincompress"));
    }

    #[test]
    fn smart_ducking_uses_rms_detector_and_configured_strength() {
        let config = TranslationMixConfig {
            original_gain: 0.25,
            translated_gain: 1.2,
            ducking_strength: Some(0.8),
        };
        let graph = build_translation_mix_graph(2, 11, &config).unwrap();

        assert!(graph.contains("[aid2]volume=0.25[orig]"));
        assert!(graph.contains("[aid11]volume=1.2,asplit=2[voice][side]"));
        assert!(graph.contains(
            "sidechaincompress=threshold=0.012:ratio=20:attack=110:release=600:detection=rms:mix=0.8"
        ));
        assert!(graph.ends_with("[ducked][voice]amix=inputs=2:normalize=0[ao]"));
    }

    #[test]
    fn fixed_mix_accepts_zero_and_maximum_gains() {
        let config = TranslationMixConfig {
            original_gain: 0.0,
            translated_gain: 4.0,
            ducking_strength: None,
        };
        let graph = build_translation_mix_graph(1, 2, &config).unwrap();

        assert!(graph.contains("[aid1]volume=0[orig]"));
        assert!(graph.contains("[aid2]volume=4[voice]"));
    }

    #[test]
    fn mix_graph_rejects_invalid_track_ids_gains_and_ducking_strength() {
        let valid = TranslationMixConfig {
            original_gain: 1.0,
            translated_gain: 1.0,
            ducking_strength: None,
        };
        assert!(build_translation_mix_graph(-1, 2, &valid).is_err());
        assert!(build_translation_mix_graph(2, 2, &valid).is_err());

        let invalid_gain = TranslationMixConfig {
            original_gain: f64::NAN,
            ..valid
        };
        assert!(build_translation_mix_graph(1, 2, &invalid_gain).is_err());

        let excessive_gain = TranslationMixConfig {
            translated_gain: 4.1,
            ..valid
        };
        assert!(build_translation_mix_graph(1, 2, &excessive_gain).is_err());

        for ducking_strength in [Some(f64::NAN), Some(-0.1), Some(1.1)] {
            let invalid_ducking = TranslationMixConfig {
                ducking_strength,
                ..valid
            };
            assert!(build_translation_mix_graph(1, 2, &invalid_ducking).is_err());
        }
    }
}

#[cfg(test)]
mod mpv_lifecycle_helpers_tests {
    use super::*;

    #[test]
    fn newly_added_audio_track_selection_ignores_old_audio_and_new_video_tracks() {
        let previous_ids = std::collections::HashSet::from([1, 2]);
        let tracks = vec![
            MpvTrack {
                id: 1,
                track_type: "audio".into(),
                title: Some("Original".into()),
                language: Some("en".into()),
                external: false,
                selected: true,
            },
            MpvTrack {
                id: 5,
                track_type: "video".into(),
                title: Some("Cover image".into()),
                language: None,
                external: true,
                selected: false,
            },
            MpvTrack {
                id: 8,
                track_type: "audio".into(),
                title: Some("Translated Russian".into()),
                language: Some("ru".into()),
                external: true,
                selected: true,
            },
        ];

        let added = find_added_audio_track(&tracks, &previous_ids).unwrap();
        assert_eq!(added.id, 8);
        assert_eq!(added.track_type, "audio");
        assert_eq!(added.title.as_deref(), Some("Translated Russian"));
    }

    #[test]
    fn newly_added_audio_track_selection_returns_none_without_a_new_audio_id() {
        let previous_ids = std::collections::HashSet::from([1]);
        let tracks = vec![
            MpvTrack {
                id: 1,
                track_type: "audio".into(),
                title: Some("Original".into()),
                language: None,
                external: false,
                selected: true,
            },
            MpvTrack {
                id: 4,
                track_type: "sub".into(),
                title: Some("Russian subtitles".into()),
                language: Some("ru".into()),
                external: true,
                selected: false,
            },
        ];
        assert!(find_added_audio_track(&tracks, &previous_ids).is_none());
    }

    #[test]
    fn blocking_command_reply_wait_handles_success_error_and_timeout() {
        let (sender_ok, receiver_ok) = futures::channel::oneshot::channel();
        sender_ok.send(Ok(())).unwrap();
        assert!(
            wait_command_reply_blocking(
                receiver_ok,
                std::time::Duration::from_millis(10),
                "fixture command"
            )
            .is_ok()
        );

        let (sender_error, receiver_error) = futures::channel::oneshot::channel();
        sender_error.send(Err("fixture failure".into())).unwrap();
        assert!(
            wait_command_reply_blocking(
                receiver_error,
                std::time::Duration::from_millis(10),
                "fixture command"
            )
            .unwrap_err()
            .to_string()
            .contains("fixture failure")
        );

        let (_sender_pending, receiver_pending) = futures::channel::oneshot::channel();
        assert!(
            wait_command_reply_blocking(
                receiver_pending,
                std::time::Duration::ZERO,
                "fixture command"
            )
            .unwrap_err()
            .to_string()
            .contains("timed out")
        );
    }
}

#[cfg(all(test, windows))]
mod pinned_libmpv_runtime_tests {
    use super::*;
    use std::io::Write;

    fn write_pcm_wave(path: &std::path::Path, frequency_hz: f64) -> anyhow::Result<()> {
        let sample_rate = 48_000u32;
        let duration_secs = 20u32;
        let samples = sample_rate * duration_secs;
        let data_len = samples * 2;
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());

        for index in 0..samples {
            let t = index as f64 / sample_rate as f64;
            let sample = (t * frequency_hz * std::f64::consts::TAU).sin() * 5000.0;
            bytes.extend_from_slice(&(sample as i16).to_le_bytes());
        }

        let mut file = std::fs::File::create(path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    }

    fn wait_for_audio_tracks(player: &Mpv, count: usize) -> anyhow::Result<Vec<MpvTrack>> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            let tracks = player.tracks();
            let audio: Vec<_> = tracks
                .into_iter()
                .filter(|track| track.track_type == "audio")
                .collect();
            if audio.len() >= count {
                return Ok(audio);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(anyhow!(
            "timed out waiting for {count} audio tracks in libmpv track-list"
        ))
    }

    /// Manual, network-free integration test using the exact libmpv build
    /// pinned by .github/workflows/windows.yml. Requires the DLL in
    /// third_party/mpv/libmpv-2.dll and a working system Vulkan loader.
    #[test]
    #[ignore = "manual runtime test: requires pinned libmpv DLL; local WAV files only"]
    fn pinned_libmpv_loads_tracks_builds_mix_and_cleans_up() {
        let root =
            std::env::temp_dir().join(format!("streamtube-mpv-runtime-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let original = root.join("original.wav");
        let translated = root.join("translated.wav");
        write_pcm_wave(&original, 440.0).unwrap();
        write_pcm_wave(&translated, 660.0).unwrap();

        let options = [
            ("vo", "libmpv"),
            ("ao", "null"),
            ("hwdec", "no"),
            ("keep-open", "yes"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("ytdl", "no"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("cache", "no"),
            ("audio-display", "no"),
            ("audio-client-name", "Stream Tube VOT Runtime Test"),
        ];

        let player = Mpv::new(&options, |_| {}).expect("pinned libmpv must initialise");
        let result = (|| -> anyhow::Result<()> {
            let tracks_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !player.tracks_ready() && std::time::Instant::now() < tracks_deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(
                player.tracks_ready(),
                "mpv did not send the initial track-list"
            );

            let original_arg = original.to_string_lossy().into_owned();
            let load_reply = player.command_with_reply(&["loadfile", &original_arg, "replace"])?;
            wait_command_reply_blocking(
                load_reply,
                std::time::Duration::from_secs(10),
                "load original fixture",
            )?;

            let initial_tracks = wait_for_audio_tracks(&player, 1)?;
            let original_track = initial_tracks
                .iter()
                .find(|track| !track.external)
                .cloned()
                .ok_or_else(|| anyhow!("original audio track not identified"))?;

            let translated_arg = translated.to_string_lossy().into_owned();
            let add_reply = player.command_with_reply(&[
                "audio-add",
                &translated_arg,
                "auto",
                "Native VOT local fixture",
                "ru",
            ])?;
            wait_command_reply_blocking(
                add_reply,
                std::time::Duration::from_secs(10),
                "audio-add local translated fixture",
            )?;

            let all_tracks = wait_for_audio_tracks(&player, 2)?;
            assert!(
                all_tracks
                    .iter()
                    .any(|track| track.id == original_track.id && track.selected),
                "adding translation must keep the original audio selected"
            );
            let translated_track = all_tracks
                .iter()
                .find(|track| track.external && track.id != original_track.id)
                .cloned()
                .ok_or_else(|| anyhow!("new external audio track ID not identified"))?;

            let mix_config = TranslationMixConfig {
                original_gain: 0.25,
                translated_gain: 1.0,
                ducking_strength: Some(0.8),
            };
            let graph_reply = player.set_translation_mix_graph(
                original_track.id,
                translated_track.id,
                &mix_config,
            )?;
            wait_command_reply_blocking(
                graph_reply,
                std::time::Duration::from_secs(10),
                "activate lavfi-complex sidechain mix",
            )?;

            player.cleanup_translation_audio_blocking(
                translated_track.id,
                std::time::Duration::from_secs(10),
            )?;
            let after_cleanup = wait_for_audio_tracks(&player, 1)?;
            assert!(
                after_cleanup
                    .iter()
                    .any(|track| track.id == original_track.id)
            );
            assert!(
                !after_cleanup
                    .iter()
                    .any(|track| track.id == original_track.id && track.selected),
                "mpv must not be assumed to restore the original aid after graph/track removal"
            );
            player.select_audio_track_blocking(
                original_track.id,
                std::time::Duration::from_secs(10),
            )?;
            let remaining = wait_for_audio_tracks(&player, 1)?;
            assert!(remaining.iter().any(|track| track.id == original_track.id));
            assert!(
                remaining
                    .iter()
                    .any(|track| track.id == original_track.id && track.selected),
                "original audio must remain selected after translation cleanup"
            );
            assert!(
                !remaining
                    .iter()
                    .any(|track| track.id == translated_track.id)
            );
            Ok(())
        })();

        drop(player);
        let _ = std::fs::remove_dir_all(&root);
        result.unwrap();
    }

    /// Manual Windows audio-output test. Forces WASAPI and hard-mutes mpv
    /// before playback; uses only a generated local WAV and never emits sound.
    #[test]
    #[ignore = "manual runtime test: requires a Windows WASAPI output device; muted local WAV only"]
    fn pinned_libmpv_opens_wasapi_output_muted() {
        let root =
            std::env::temp_dir().join(format!("streamtube-mpv-wasapi-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let fixture = root.join("wasapi-muted.wav");
        write_pcm_wave(&fixture, 440.0).unwrap();

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let options = [
            ("vo", "libmpv"),
            ("ao", "wasapi"),
            ("hwdec", "no"),
            ("keep-open", "yes"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("mute", "yes"),
            ("volume", "0"),
            ("ytdl", "no"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("cache", "no"),
            ("audio-display", "no"),
            ("audio-client-name", "Stream Tube muted WASAPI test"),
        ];

        let player = Mpv::new(&options, move |event| {
            let _ = event_tx.send(event);
        })
        .expect("pinned libmpv must initialise with forced WASAPI");

        let result = (|| -> anyhow::Result<()> {
            let tracks_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !player.tracks_ready() && std::time::Instant::now() < tracks_deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(
                player.tracks_ready(),
                "mpv did not send the initial track-list"
            );

            let fixture_arg = fixture.to_string_lossy().into_owned();
            let load_reply = player.command_with_reply(&["loadfile", &fixture_arg, "replace"])?;
            wait_command_reply_blocking(
                load_reply,
                std::time::Duration::from_secs(10),
                "load muted WASAPI fixture",
            )?;

            let play_reply = player.command_with_reply(&["set", "pause", "no"])?;
            wait_command_reply_blocking(
                play_reply,
                std::time::Duration::from_secs(10),
                "start muted WASAPI playback",
            )?;

            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            let mut playback_restarted = false;
            let mut time_advanced = false;
            while std::time::Instant::now() < deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::PlaybackRestart) => playback_restarted = true,
                    Ok(MpvEvent::Prop("time-pos", PropValue::Double(position)))
                        if position > 0.05 =>
                    {
                        time_advanced = true;
                    }
                    Ok(MpvEvent::EndFile {
                        error: Some(error), ..
                    }) => {
                        return Err(anyhow!("muted WASAPI playback ended with error: {error}"));
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
                if playback_restarted && time_advanced {
                    break;
                }
            }

            assert!(
                playback_restarted,
                "libmpv did not report PlaybackRestart with forced WASAPI"
            );
            assert!(
                time_advanced,
                "playback time-pos did not advance with forced WASAPI"
            );
            Ok(())
        })();

        drop(player);
        let _ = std::fs::remove_dir_all(&root);
        result.unwrap();
    }

    /// Manual low-volume audible WASAPI test for core playback lifecycle.
    /// Uses only a locally generated sine-wave WAV; mpv's own volume is capped at 5%.
    #[test]
    #[ignore = "manual runtime test: audible low-volume WASAPI output; local WAV only"]
    fn pinned_libmpv_wasapi_audible_playback_lifecycle() {
        let root = std::env::temp_dir().join(format!(
            "streamtube-mpv-wasapi-audible-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let fixture = root.join("audible-low-volume.wav");
        write_pcm_wave(&fixture, 440.0).unwrap();

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let options = [
            ("vo", "libmpv"),
            ("ao", "wasapi"),
            ("hwdec", "no"),
            ("keep-open", "yes"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("mute", "no"),
            ("volume", "5"),
            ("ytdl", "no"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("cache", "no"),
            ("audio-display", "no"),
            (
                "audio-client-name",
                "Stream Tube low-volume WASAPI lifecycle test",
            ),
        ];

        let player = Mpv::new(&options, move |event| {
            let _ = event_tx.send(event);
        })
        .expect("pinned libmpv must initialise with WASAPI");

        let result = (|| -> anyhow::Result<()> {
            let tracks_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !player.tracks_ready() && std::time::Instant::now() < tracks_deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(
                player.tracks_ready(),
                "mpv did not send the initial track-list"
            );

            let fixture_arg = fixture.to_string_lossy().into_owned();
            let load = player.command_with_reply(&["loadfile", &fixture_arg, "replace"])?;
            wait_command_reply_blocking(
                load,
                std::time::Duration::from_secs(10),
                "load audible fixture",
            )?;
            let play = player.command_with_reply(&["set", "pause", "no"])?;
            wait_command_reply_blocking(
                play,
                std::time::Duration::from_secs(10),
                "start low-volume playback",
            )?;

            let first_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut restarted = false;
            let mut initial_position = 0.0_f64;
            while std::time::Instant::now() < first_deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::PlaybackRestart) => restarted = true,
                    Ok(MpvEvent::Prop("time-pos", PropValue::Double(position))) => {
                        initial_position = initial_position.max(position);
                    }
                    Ok(MpvEvent::EndFile {
                        error: Some(error), ..
                    }) => {
                        return Err(anyhow!("WASAPI playback error: {error}"));
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
                if restarted && initial_position > 0.10 {
                    break;
                }
            }
            assert!(restarted, "WASAPI did not report PlaybackRestart");
            assert!(
                initial_position > 0.10,
                "WASAPI playback clock did not advance"
            );

            let pause = player.command_with_reply(&["set", "pause", "yes"])?;
            wait_command_reply_blocking(
                pause,
                std::time::Duration::from_secs(5),
                "pause playback",
            )?;
            let seek = player.command_with_reply(&["seek", "2", "absolute+exact"])?;
            wait_command_reply_blocking(
                seek,
                std::time::Duration::from_secs(5),
                "seek while paused",
            )?;
            let speed = player.command_with_reply(&["set", "speed", "1.25"])?;
            wait_command_reply_blocking(
                speed,
                std::time::Duration::from_secs(5),
                "set playback speed",
            )?;

            let seek_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut reached_seek = false;
            let mut speed_confirmed = false;
            while std::time::Instant::now() < seek_deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::Prop("time-pos", PropValue::Double(position)))
                        if (1.90..=2.20).contains(&position) =>
                    {
                        reached_seek = true
                    }
                    Ok(MpvEvent::Prop("speed", PropValue::Double(value)))
                        if (value - 1.25).abs() < 0.01 =>
                    {
                        speed_confirmed = true
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
                if reached_seek && speed_confirmed {
                    break;
                }
            }
            assert!(reached_seek, "seek did not land near 2.0 seconds");
            assert!(speed_confirmed, "mpv did not report playback speed 1.25");

            let resume = player.command_with_reply(&["set", "pause", "no"])?;
            wait_command_reply_blocking(
                resume,
                std::time::Duration::from_secs(5),
                "resume playback",
            )?;
            let resume_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            let mut resumed_progress = false;
            while std::time::Instant::now() < resume_deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::Prop("time-pos", PropValue::Double(position)))
                        if position > 2.20 =>
                    {
                        resumed_progress = true
                    }
                    Ok(MpvEvent::EndFile {
                        error: Some(error), ..
                    }) => {
                        return Err(anyhow!("WASAPI playback failed after resume: {error}"));
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
                if resumed_progress {
                    break;
                }
            }
            assert!(
                resumed_progress,
                "playback clock did not advance after resume"
            );

            let stop = player.command_with_reply(&["stop"])?;
            wait_command_reply_blocking(stop, std::time::Duration::from_secs(5), "stop playback")?;

            let reload = player.command_with_reply(&["loadfile", &fixture_arg, "replace"])?;
            wait_command_reply_blocking(
                reload,
                std::time::Duration::from_secs(5),
                "reload local WAV after stop",
            )?;
            let reload_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            let mut file_reloaded = false;
            while std::time::Instant::now() < reload_deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::FileLoaded) => {
                        file_reloaded = true;
                        break;
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
            }
            assert!(file_reloaded, "libmpv did not emit FileLoaded after reload");
            let final_stop = player.command_with_reply(&["stop"])?;
            wait_command_reply_blocking(
                final_stop,
                std::time::Duration::from_secs(5),
                "stop reloaded fixture",
            )?;
            Ok(())
        })();

        drop(player);
        let _ = std::fs::remove_dir_all(&root);
        result.unwrap();
    }

    /// Manual offline A/V decode and sync telemetry test. Requires ffmpeg.exe in PATH.
    #[test]
    #[ignore = "manual runtime test: generates a synthetic local MP4 and inspects libmpv avsync"]
    fn pinned_libmpv_decodes_av_and_reports_sync() {
        use std::process::Command;

        let root =
            std::env::temp_dir().join(format!("streamtube-mpv-avsync-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let fixture = root.join("synthetic-av.mp4");
        let ffmpeg = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=8",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=8",
                "-c:v",
                "mpeg4",
                "-q:v",
                "5",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-shortest",
            ])
            .arg(&fixture)
            .output()
            .expect("ffmpeg.exe must be available for this manual test");
        assert!(
            ffmpeg.status.success(),
            "ffmpeg failed to generate local synthetic A/V fixture: {}",
            String::from_utf8_lossy(&ffmpeg.stderr)
        );

        let (event_tx, event_rx) = std::sync::mpsc::channel();
        let options = [
            ("vo", "libmpv"),
            ("ao", "wasapi"),
            ("hwdec", "no"),
            ("keep-open", "yes"),
            ("idle", "yes"),
            ("pause", "yes"),
            ("mute", "yes"),
            ("volume", "0"),
            ("ytdl", "no"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("cache", "no"),
            ("audio-display", "no"),
            (
                "audio-client-name",
                "Stream Tube muted WASAPI synthetic A/V sync test",
            ),
        ];

        let player = Mpv::new(&options, move |event| {
            let _ = event_tx.send(event);
        })
        .expect("pinned libmpv must initialise for synthetic A/V test");

        let result = (|| -> anyhow::Result<()> {
            let tracks_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !player.tracks_ready() && std::time::Instant::now() < tracks_deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(player.tracks_ready(), "mpv did not send initial track-list");

            let fixture_arg = fixture.to_string_lossy().into_owned();
            let load = player.command_with_reply(&["loadfile", &fixture_arg, "replace"])?;
            wait_command_reply_blocking(
                load,
                std::time::Duration::from_secs(10),
                "load synthetic A/V fixture",
            )?;
            let play = player.command_with_reply(&["set", "pause", "no"])?;
            wait_command_reply_blocking(
                play,
                std::time::Duration::from_secs(10),
                "start synthetic A/V playback",
            )?;

            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
            let mut playback_restarted = false;
            let mut position = 0.0_f64;
            let mut video_width = 0.0_f64;
            let mut video_height = 0.0_f64;
            let mut avsync_samples = Vec::new();
            while std::time::Instant::now() < deadline {
                match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(MpvEvent::PlaybackRestart) => playback_restarted = true,
                    Ok(MpvEvent::Prop("time-pos", PropValue::Double(value))) => {
                        position = position.max(value);
                    }
                    Ok(MpvEvent::Prop("dwidth", PropValue::Double(value))) => video_width = value,
                    Ok(MpvEvent::Prop("dheight", PropValue::Double(value))) => video_height = value,
                    Ok(MpvEvent::Prop("avsync", PropValue::Double(value))) if value.is_finite() => {
                        avsync_samples.push(value);
                    }
                    Ok(MpvEvent::EndFile {
                        error: Some(error), ..
                    }) => {
                        return Err(anyhow!("synthetic A/V playback failed: {error}"));
                    }
                    Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err(anyhow!("libmpv event channel disconnected"));
                    }
                }
                if playback_restarted
                    && position > 1.0
                    && video_width >= 640.0
                    && video_height >= 360.0
                    && !avsync_samples.is_empty()
                {
                    break;
                }
            }

            assert!(
                playback_restarted,
                "libmpv did not restart synthetic A/V playback"
            );
            assert!(
                position > 1.0,
                "synthetic A/V playback clock did not advance past 1 s"
            );
            assert!(
                video_width >= 640.0 && video_height >= 360.0,
                "video stream dimensions were not observed"
            );
            assert!(
                !avsync_samples.is_empty(),
                "libmpv did not publish the avsync property"
            );
            let max_abs_avsync = avsync_samples
                .iter()
                .map(|value| value.abs())
                .fold(0.0_f64, f64::max);
            println!(
                "Synthetic A/V: t={position:.3}s, video={video_width:.0}x{video_height:.0}, samples={}, max_abs_avsync={max_abs_avsync:.4}s",
                avsync_samples.len()
            );
            assert!(
                max_abs_avsync < 0.150,
                "synthetic A/V sync drift exceeded 150 ms: max abs avsync={max_abs_avsync:.4}s, samples={avsync_samples:?}"
            );

            let stop = player.command_with_reply(&["stop"])?;
            wait_command_reply_blocking(
                stop,
                std::time::Duration::from_secs(5),
                "stop synthetic A/V playback",
            )?;
            Ok(())
        })();

        drop(player);
        let _ = std::fs::remove_dir_all(&root);
        result.unwrap();
    }
}