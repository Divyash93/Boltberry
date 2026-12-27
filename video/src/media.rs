//! Everything that talks to Windows Media Foundation. Nothing here knows about time or threads.
//!
//! The objects of Windows stay on the thread that made them.

use crate::picture::{Planes, Shape};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, HRESULT, Interface, PCSTR, PCWSTR, Result as Win, s, w};

const PICTURES: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
/// Windows counts time in steps of 100 nanoseconds.
const STEPS: f64 = 10_000_000.0;

/// Where a video comes from.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Memory(Arc<[u8]>),
}

type Raw = *mut c_void;

/// The start points of Media Foundation. They are looked up by name when the first video opens,
/// because some Windows versions ("N") come without it, and there a game must still start.
struct Calls {
    startup: unsafe extern "system" fn(u32, u32) -> HRESULT,
    shutdown: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut Raw, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(*mut Raw) -> HRESULT,
    file: unsafe extern "system" fn(i32, i32, i32, PCWSTR, *mut Raw) -> HRESULT,
    stream: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
    graphics: unsafe extern "system" fn(*mut u32, *mut Raw) -> HRESULT,
    reader: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT,
}

#[allow(clippy::missing_transmute_annotations)] // the types stand in `Calls`
fn calls() -> Result<&'static Calls, String> {
    static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
    // Safe: each name has exactly the shape that the Windows headers give it.
    let load = || unsafe {
        let open = |name| LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok();
        let (plat, read) = (open(w!("mfplat.dll"))?, open(w!("mfreadwrite.dll"))?);
        let find = |from: HMODULE, name: PCSTR| GetProcAddress(from, name);
        use std::mem::transmute as shape;
        Some(Calls {
            startup: shape::<_, Option<_>>(find(plat, s!("MFStartup")))?,
            shutdown: shape::<_, Option<_>>(find(plat, s!("MFShutdown")))?,
            attributes: shape::<_, Option<_>>(find(plat, s!("MFCreateAttributes")))?,
            media_type: shape::<_, Option<_>>(find(plat, s!("MFCreateMediaType")))?,
            file: shape::<_, Option<_>>(find(plat, s!("MFCreateFile")))?,
            stream: shape::<_, Option<_>>(find(plat, s!("MFCreateMFByteStreamOnStream")))?,
            graphics: shape::<_, Option<_>>(find(plat, s!("MFCreateDXGIDeviceManager")))?,
            reader: shape::<_, Option<_>>(find(read, s!("MFCreateSourceReaderFromByteStream")))?,
        })
    };
    CALLS.get_or_init(load).as_ref().ok_or_else(|| {
        "this Windows has no Media Foundation, so it cannot play videos. \
         Install the \"Media Feature Pack\" from Windows settings"
            .into()
    })
}

/// Calls a function that hands out a new object.
fn make<T: Interface>(call: impl FnOnce(*mut Raw) -> HRESULT) -> Win<T> {
    let mut raw = std::ptr::null_mut();
    call(&mut raw).ok()?;
    if raw.is_null() {
        return Err(Error::empty());
    }
    // Safe: Windows filled it with an object of this type and gave us our own share of it.
    Ok(unsafe { T::from_raw(raw) })
}

/// Media Foundation, switched on for this thread as long as this lives.
pub struct Media {
    calls: &'static Calls,
}

impl Media {
    pub fn start() -> Result<Self, String> {
        let calls = calls()?;
        // Safe: every start has its end in `drop`, on the same thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(plain)?;
            if let Err(e) = (calls.startup)(MF_VERSION, MFSTARTUP_LITE).ok() {
                CoUninitialize();
                return Err(plain(e));
            }
        }
        Ok(Self { calls })
    }

    fn attributes(&self) -> Win<IMFAttributes> {
        make(|out| unsafe { (self.calls.attributes)(out, 4) })
    }

    /// Opens the file. Only the wanted stream is read from it.
    fn reader(&self, source: &Source, stream: u32, settings: &IMFAttributes) -> Result<IMFSourceReader, String> {
        let bytes: IMFByteStream = match source {
            Source::File(path) => {
                std::fs::File::open(path).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => "there is no such file".to_string(),
                    _ => format!("the file cannot be opened ({e})"),
                })?;
                let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                let (read, exist) = (MF_ACCESSMODE_READ.0, MF_OPENMODE_FAIL_IF_NOT_EXIST.0);
                // Safe: the name ends with a zero and lives until the call is over.
                make(|out| unsafe { (self.calls.file)(read, exist, 0, PCWSTR(name.as_ptr()), out) })
            }
            // Safe: Windows copies the bytes.
            Source::Memory(bytes) => match unsafe { SHCreateMemStream(Some(bytes)) } {
                Some(stream) => make(|out| unsafe { (self.calls.stream)(stream.as_raw(), out) }),
                None => return Err("there is not enough memory".into()),
            },
        }
        .map_err(plain)?;
        // Safe: plain calls with objects that are alive.
        let reader: IMFSourceReader =
            make(|out| unsafe { (self.calls.reader)(bytes.as_raw(), settings.as_raw(), out) }).map_err(plain)?;
        unsafe {
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(plain)?;
            // A file without this stream gives an error, which is told apart by the caller.
            let _ = reader.SetStreamSelection(stream, true);
        }
        Ok(reader)
    }

    fn wanted(&self, major: &GUID, sub: &GUID) -> Win<IMFMediaType> {
        // Safe: plain calls with objects that are alive.
        unsafe {
            let kind: IMFMediaType = make(|out| (self.calls.media_type)(out))?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
            kind.SetGUID(&MF_MT_SUBTYPE, sub)?;
            Ok(kind)
        }
    }

    /// Lets the graphics card decode.
    fn graphics_card(&self) -> Win<IMFDXGIDeviceManager> {
        let mut device = None;
        // Safe: plain calls with objects that are alive. The device is told that several threads
        // use it, as Windows asks for.
        unsafe {
            let flags = D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let (kind, version) = (D3D_DRIVER_TYPE_HARDWARE, D3D11_SDK_VERSION);
            D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, version, Some(&mut device), None, None)?;
            let device = device.ok_or_else(Error::empty)?;
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let mut token = 0;
            let manager: IMFDXGIDeviceManager = make(|out| (self.calls.graphics)(&mut token, out))?;
            manager.ResetDevice(&device, token)?;
            Ok(manager)
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        // Safe: the end of what `start` began.
        unsafe {
            let _ = (self.calls.shutdown)();
            CoUninitialize();
        }
    }
}

/// One decoded picture that still belongs to the decoder.
pub struct Picture {
    sample: IMFSample,
    /// When it is shown and how long, in seconds.
    pub time: f64,
    pub length: f64,
}

/// Lets a test act as if the graphics card failed once.
#[cfg(test)]
pub static LOSE_CARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Reads one picture after the other.
pub struct Pictures {
    reader: IMFSourceReader,
    pub shape: Shape,
    /// The usual length of a picture, for files that do not tell it.
    usual: f64,
    /// The length of the video, if the file tells it.
    pub duration: Option<f64>,
    pub on_card: bool,
    /// The time that the file gives to the first picture, when it should be 0.
    start: Option<f64>,
}

impl Pictures {
    pub fn open(media: &Media, source: &Source, on_card: bool) -> Result<Self, String> {
        let settings = media.attributes().map_err(plain)?;
        // Safe: plain calls with objects that are alive.
        unsafe {
            settings.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1).map_err(plain)?;
            if on_card {
                let card = media.graphics_card().map_err(plain)?;
                settings.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &card).map_err(plain)?;
                settings.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(plain)?;
            }
            let reader = media.reader(source, PICTURES, &settings)?;
            let Ok(native) = reader.GetNativeMediaType(PICTURES, 0) else {
                return Err("this file has no picture in it, or none that Windows knows".into());
            };
            let wanted = media.wanted(&MFMediaType_Video, &MFVideoFormat_NV12).map_err(plain)?;
            if let Err(e) = reader.SetCurrentMediaType(PICTURES, None, &wanted) {
                return Err(missing(&native, e));
            }
            let rate = native.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
            let (count, seconds) = ((rate >> 32) as f64, (rate & 0xFFFF_FFFF) as f64);
            let usual = if count > 0.0 && seconds > 0.0 { seconds / count } else { 1.0 / 30.0 };
            let duration = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|v| u64::try_from(&v).ok())
                .filter(|steps| *steps > 0)
                .map(|steps| steps as f64 / STEPS);
            let shape = shape(&reader, &native).map_err(plain)?;
            Ok(Self { reader, shape, usual, duration, on_card, start: None })
        }
    }

    /// Goes on with another reader of the same file.
    pub fn replace(&mut self, other: Self) {
        // Known even when nothing was read, so that the next seek is done.
        *self = Self { start: self.start.or(Some(0.0)), ..other };
    }

    /// `None` at the end.
    pub fn next(&mut self) -> Result<Option<Picture>, String> {
        #[cfg(test)]
        if self.on_card && LOSE_CARD.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return Err("the graphics card is gone".into());
        }
        while let Some((sample, time, flags)) = read(&self.reader, PICTURES).map_err(plain)? {
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                // Safe: plain calls with objects that are alive.
                let native = unsafe { self.reader.GetNativeMediaType(PICTURES, 0) };
                self.shape = native.and_then(|native| shape(&self.reader, &native)).map_err(plain)?;
            }
            if let Some(sample) = sample {
                // Safe: as above.
                let length = unsafe { sample.GetSampleDuration() }.unwrap_or(0) as f64 / STEPS;
                let length = if length > 0.0 { length } else { self.usual };
                // Files with pictures that point to later ones often begin a few pictures late, and
                // say in a list that Windows does not read that this is meant to be 0.
                let start = *self.start.get_or_insert_with(|| {
                    let late = time / length;
                    if (0.5..4.5).contains(&late) && (late - late.round()).abs() < 0.03 { time } else { 0.0 }
                });
                return Ok(Some(Picture { sample, time: time - start, length }));
            }
        }
        Ok(None)
    }

    /// Goes to the last full picture at or before this time. The first seek must go to 0.
    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        match self.start {
            Some(start) => seek(&self.reader, seconds + start),
            // Nothing was read yet, so it is still at 0. Some files do not like to go there.
            None => Ok(()),
        }
    }

    /// Shows the bytes of a picture for a moment.
    pub fn look(&self, picture: &Picture, use_it: impl FnOnce(Planes)) -> Result<(), String> {
        let shape = &self.shape;
        // Safe: the memory is only used between lock and unlock, and `Planes::new` checks that
        // the wanted part lies inside the length that Windows tells.
        unsafe {
            let buffer = match picture.sample.GetBufferCount() {
                Ok(1) => picture.sample.GetBufferByIndex(0),
                _ => picture.sample.ConvertToContiguousBuffer(),
            }
            .map_err(plain)?;
            let (mut start, mut length) = (std::ptr::null_mut(), 0);
            if let Ok(flat) = buffer.cast::<IMF2DBuffer2>() {
                let (mut first, mut stride) = (std::ptr::null_mut(), 0);
                flat.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut first, &mut stride, &mut start, &mut length)
                    .map_err(plain)?;
                let bytes = std::slice::from_raw_parts(start, length as usize);
                // NV12 is never upside down, so the first row is the start.
                let planes = if first == start { Planes::new(bytes, stride as usize, shape) } else { None };
                let found = planes.map(use_it);
                let _ = flat.Unlock2D();
                found
            } else {
                buffer.Lock(&mut start, None, Some(&mut length)).map_err(plain)?;
                let bytes = std::slice::from_raw_parts(start, length as usize);
                let found = Planes::new(bytes, shape.stride, shape).map(use_it);
                let _ = buffer.Unlock();
                found
            }
            .ok_or_else(|| "a picture in this video is broken".into())
        }
    }
}

/// A time, and the left and right numbers from there on.
type Sound<'a> = (f64, &'a [[f32; 2]]);

/// Reads one bit of sound after the other, as left and right numbers.
pub struct Sounds {
    reader: IMFSourceReader,
    samples: Vec<[f32; 2]>,
}

impl Sounds {
    /// `None` when the video has no sound.
    pub fn open(media: &Media, source: &Source, rate: u32) -> Result<Option<Self>, String> {
        let settings = media.attributes().map_err(plain)?;
        let reader = media.reader(source, SOUND, &settings)?;
        // Safe: plain calls with objects that are alive.
        unsafe {
            let Ok(native) = reader.GetNativeMediaType(SOUND, 0) else { return Ok(None) };
            let set = || {
                let wanted = media.wanted(&MFMediaType_Audio, &MFAudioFormat_Float)?;
                wanted.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                wanted.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
                wanted.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 8)?;
                wanted.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 8)?;
                wanted.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
                reader.SetCurrentMediaType(SOUND, None, &wanted)
            };
            set().map_err(|e| missing(&native, e))?;
        }
        Ok(Some(Self { reader, samples: Vec::new() }))
    }

    /// `None` at the end.
    pub fn next(&mut self) -> Result<Option<Sound<'_>>, String> {
        while let Some((sample, time, _)) = read(&self.reader, SOUND).map_err(plain)? {
            let Some(sample) = sample else { continue };
            self.samples.clear();
            // Safe: the memory is only used between lock and unlock.
            unsafe {
                let buffer = sample.ConvertToContiguousBuffer().map_err(plain)?;
                let (mut start, mut length) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut start, None, Some(&mut length)).map_err(plain)?;
                let bytes = std::slice::from_raw_parts(start, length as usize);
                let side = |b: &[u8; 4]| f32::from_le_bytes(*b);
                self.samples.extend(bytes.as_chunks().0.as_chunks().0.iter().map(|b: &[_; 2]| b.each_ref().map(side)));
                let _ = buffer.Unlock();
            }
            return Ok(Some((time, &self.samples)));
        }
        Ok(None)
    }

    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        seek(&self.reader, seconds)
    }
}

/// The next sample with its time and flags. `None` at the end.
fn read(reader: &IMFSourceReader, stream: u32) -> Win<Option<(Option<IMFSample>, f64, u32)>> {
    let (mut flags, mut time, mut sample) = (0, 0, None);
    // Safe: all places to write to are alive during the call.
    unsafe { reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))? };
    if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
        return Err(Error::from_hresult(MF_E_INVALID_FILE_FORMAT));
    }
    let over = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 && sample.is_none();
    Ok(if over { None } else { Some((sample, time as f64 / STEPS, flags)) })
}

fn seek(reader: &IMFSourceReader, seconds: f64) -> Result<(), String> {
    let place = PROPVARIANT::from((seconds.max(0.0) * STEPS) as i64);
    // Safe: plain call with objects that are alive. The empty GUID means steps of 100 ns.
    unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &place) }.map_err(plain)
}

/// How the decoded pictures lie in memory, and which part of them is seen.
fn shape(reader: &IMFSourceReader, native: &IMFMediaType) -> Win<Shape> {
    // Safe: plain calls with objects that are alive, and the area has the size of its type.
    unsafe {
        let now = reader.GetCurrentMediaType(PICTURES)?;
        let size = now.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
        let mut area = MFVideoArea::default();
        let bytes = std::slice::from_raw_parts_mut((&raw mut area).cast(), size_of::<MFVideoArea>());
        let seen = now.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok();
        let (left, top, wide, high) = if seen && area.Area.cx > 0 && area.Area.cy > 0 {
            let start = |o: MFOffset| o.value.max(0) as usize;
            (start(area.OffsetX), start(area.OffsetY), area.Area.cx as usize, area.Area.cy as usize)
        } else {
            (0, 0, width, height)
        };
        // Some decoders round the size up, and only the file knows the real one.
        let real = native.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(size);
        let cut = |all: usize, real: usize| if real > 0 && real < all && all - real < 16 { real } else { all };
        let (wide, high) = (cut(wide, (real >> 32) as usize), cut(high, (real & 0xFFFF_FFFF) as usize));
        let either = |name: &GUID| now.GetUINT32(name).or_else(|_| native.GetUINT32(name)).unwrap_or(0) as i32;
        let turn = native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
        // Old, small videos use other colour numbers than HD ones when the file does not tell.
        let old = match either(&MF_MT_YUV_MATRIX) {
            0 => high <= 576 && wide <= 1024,
            kind => kind == MFVideoTransferMatrix_BT601.0,
        };
        Ok(Shape {
            stride: now.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(width, |s| (s as i32).unsigned_abs() as usize),
            rows: height,
            left,
            top,
            width: wide.min(width.saturating_sub(left)),
            height: high.min(height.saturating_sub(top)),
            quarter_turns: (turn / 90 % 4) as u8,
            old_colors: old,
            full_range: either(&MF_MT_VIDEO_NOMINAL_RANGE) == MFNominalRange_0_255.0,
        })
    }
}

/// Windows error numbers in plain words.
fn plain(e: Error) -> String {
    match e.code() {
        MF_E_UNSUPPORTED_BYTESTREAM_TYPE | MF_E_INVALID_FILE_FORMAT | MF_E_UNSUPPORTED_FORMAT => {
            "this is not a video that Windows can read, or the file is broken".into()
        }
        MF_E_TOPO_CODEC_NOT_FOUND => "Windows has no decoder for this video".into(),
        code => format!("Windows cannot play this video: {} (error {:08X})", e.message().trim_end_matches(['.', ' ']), code.0),
    }
}

/// The error for a stream that cannot be decoded, with the name of what is missing.
fn missing(native: &IMFMediaType, e: Error) -> String {
    if ![MF_E_TOPO_CODEC_NOT_FOUND, MF_E_INVALIDMEDIATYPE].contains(&e.code()) {
        return plain(e);
    }
    // Safe: plain call with an object that is alive.
    let kind = unsafe { native.GetGUID(&MF_MT_SUBTYPE) }.unwrap_or_default();
    let letters = kind.data1.to_le_bytes();
    let name = match &letters {
        b"H264" | b"avc1" => "H.264".into(),
        b"HEVC" | b"HVC1" | b"hvc1" | b"hev1" => "HEVC (H.265)".into(),
        [_, b'c', b'p', b'a'] => "ProRes".into(),
        l if l.iter().all(|c| c.is_ascii_graphic()) => String::from_utf8_lossy(l).into_owned(),
        _ => "this format".into(),
    };
    format!("Windows has no decoder for {name}. Save the video as MP4 with H.264 and AAC")
}
