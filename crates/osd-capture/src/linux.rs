//! One-shot screen capture through the XDG ScreenCast portal and PipeWire.

use crate::{CaptureError, Frame, PixelLayout, picture_size, thumbnail};
use ashpd::{
    Error as PortalError,
    desktop::{
        PersistMode, ResponseError,
        remote_desktop::{DeviceType, KeyState, RemoteDesktop},
        screencast::{CursorMode, Screencast, SourceType},
    },
};
use image::{ExtendedColorType, ImageBuffer, Rgb, imageops::FilterType};
use pipewire as pw;
use pw::{properties::properties, spa};
use std::{
    io::Cursor,
    os::fd::OwnedFd,
    sync::{Mutex, OnceLock, PoisonError, mpsc},
    time::{Duration, Instant},
};

const CAPTURE_TIMEOUT: Duration = Duration::from_secs(8);
const JPEG_QUALITY: u8 = 70;
static RESTORE_TOKEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();

/// Requests the user to select a screen or window, then captures one downscaled JPEG.
///
/// The desktop portal owns the permission prompt and returns a PipeWire stream. This function
/// closes the portal session after the first frame. When supported, the portal's restore token
/// is kept in memory so later captures during this process can reuse the user's selection.
///
/// # Errors
/// Returns an actionable error if the portal is unavailable, the user cancels, permission is
/// denied, PipeWire fails, or a valid JPEG cannot be produced.
pub fn capture_once(max_width: u32) -> Result<Frame, CaptureError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| CaptureError::System(format!("could not start the portal runtime: {error}")))?;

    let restore_token = lock_restore_token().clone();
    let (session, node_id, remote_fd, next_restore_token) = runtime.block_on(async {
        let proxy = Screencast::new().await.map_err(portal_error)?;
        let session = proxy.create_session().await.map_err(portal_error)?;
        proxy
            .select_sources(
                &session,
                CursorMode::Embedded,
                SourceType::Monitor | SourceType::Window,
                false,
                restore_token.as_deref(),
                PersistMode::Application,
            )
            .await
            .map_err(portal_error)?;

        let streams =
            proxy.start(&session, None).await.map_err(portal_error)?.response().map_err(portal_error)?;
        let stream = streams
            .streams()
            .first()
            .ok_or_else(|| CaptureError::System("the portal returned no screen stream".to_owned()))?;
        let node_id = stream.pipe_wire_node_id();
        let remote_fd = proxy.open_pipe_wire_remote(&session).await.map_err(portal_error)?;
        let restore_token = streams.restore_token().map(str::to_owned);
        Ok::<_, CaptureError>((session, node_id, remote_fd, restore_token))
    })?;

    if let Some(token) = next_restore_token {
        *lock_restore_token() = Some(token);
    }
    let capture_result = capture_pipewire_frame(node_id, remote_fd, max_width);
    let close_result = runtime.block_on(session.close()).map_err(portal_error);
    match (capture_result, close_result) {
        (Ok(frame), Ok(())) => Ok(frame),
        (Err(capture_error), Ok(())) => Err(capture_error),
        (Ok(_), Err(close_error)) => Err(close_error),
        (Err(capture_error), Err(close_error)) => Err(CaptureError::System(format!(
            "{capture_error}; additionally, the portal session could not be closed: {close_error}"
        ))),
    }
}

/// A user-authorized ScreenCast and RemoteDesktop portal session.
///
/// The session is deliberately not persisted. Desktop input remains subject to the portal's
/// consent prompt and is closed when this value is dropped.
pub struct InteractiveCapture {
    runtime: tokio::runtime::Runtime,
    remote: RemoteDesktop<'static>,
    screencast: Screencast<'static>,
    session: ashpd::desktop::Session<'static, RemoteDesktop<'static>>,
    stream_id: u32,
    stream_width: u32,
    stream_height: u32,
}

impl InteractiveCapture {
    /// Requests portal permission to share one display/window and inject pointer and keyboard
    /// events. The user must approve this request.
    ///
    /// # Errors
    /// Returns an actionable error if the portal is unavailable, permission is refused, or
    /// the portal does not provide both input devices and a screen stream.
    pub fn request(max_width: u32) -> Result<(Self, Frame), CaptureError> {
        let runtime =
            tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(
                |error| CaptureError::System(format!("could not start the desktop portal runtime: {error}")),
            )?;
        let (remote, screencast, session, stream_id, stream_width, stream_height) =
            runtime.block_on(async {
                let remote = RemoteDesktop::new().await.map_err(portal_error)?;
                let screencast = Screencast::new().await.map_err(portal_error)?;
                let session = remote.create_session().await.map_err(portal_error)?;
                remote
                    .select_devices(
                        &session,
                        DeviceType::Keyboard | DeviceType::Pointer,
                        None,
                        PersistMode::DoNot,
                    )
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                screencast
                    .select_sources(
                        &session,
                        CursorMode::Embedded,
                        SourceType::Monitor | SourceType::Window,
                        false,
                        None,
                        PersistMode::DoNot,
                    )
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                let response = remote
                    .start(&session, None)
                    .await
                    .map_err(portal_error)?
                    .response()
                    .map_err(portal_error)?;
                if !response.devices().contains(DeviceType::Keyboard)
                    || !response.devices().contains(DeviceType::Pointer)
                {
                    return Err(CaptureError::System(
                        "the desktop portal did not grant both keyboard and pointer access".to_owned(),
                    ));
                }
                let stream = response
                    .streams()
                    .and_then(|streams| streams.first())
                    .ok_or_else(|| CaptureError::System("the portal returned no screen stream".to_owned()))?;
                let (width, height) = stream.size().ok_or_else(|| {
                    CaptureError::System("the portal did not report the screen stream size".to_owned())
                })?;
                let width = u32::try_from(width).ok().filter(|width| *width > 0).ok_or_else(|| {
                    CaptureError::System("the portal returned an invalid screen width".to_owned())
                })?;
                let height = u32::try_from(height).ok().filter(|height| *height > 0).ok_or_else(|| {
                    CaptureError::System("the portal returned an invalid screen height".to_owned())
                })?;
                Ok::<_, CaptureError>((
                    remote,
                    screencast,
                    session,
                    stream.pipe_wire_node_id(),
                    width,
                    height,
                ))
            })?;

        let portal = Self { runtime, remote, screencast, session, stream_id, stream_width, stream_height };
        let frame = portal.capture_frame(max_width)?;
        Ok((portal, frame))
    }

    /// Captures the already-authorized screen stream without opening a new portal dialog.
    ///
    /// # Errors
    /// Returns an error if PipeWire does not deliver a valid frame.
    pub fn capture_frame(&self, max_width: u32) -> Result<Frame, CaptureError> {
        let remote_fd = self
            .runtime
            .block_on(self.screencast.open_pipe_wire_remote(&self.session))
            .map_err(portal_error)?;
        capture_pipewire_frame(self.stream_id, remote_fd, max_width)
    }

    /// Screen size in the portal's logical coordinate space.
    pub fn stream_size(&self) -> (u32, u32) {
        (self.stream_width, self.stream_height)
    }

    /// Moves the pointer to a position in portal stream coordinates.
    pub fn move_pointer(&self, x: f64, y: f64) -> Result<(), CaptureError> {
        self.runtime
            .block_on(self.remote.notify_pointer_motion_absolute(&self.session, self.stream_id, x, y))
            .map_err(input_portal_error)
    }

    /// Sends a keyboard keycode using the desktop portal's Linux keycode convention.
    pub fn key(&self, keycode: i32, pressed: bool) -> Result<(), CaptureError> {
        let state = if pressed { KeyState::Pressed } else { KeyState::Released };
        self.runtime
            .block_on(self.remote.notify_keyboard_keycode(&self.session, keycode, state))
            .map_err(input_portal_error)
    }

    /// Sends an XKB keysym, used for Unicode text entry.
    pub fn keysym(&self, keysym: i32, pressed: bool) -> Result<(), CaptureError> {
        let state = if pressed { KeyState::Pressed } else { KeyState::Released };
        self.runtime
            .block_on(self.remote.notify_keyboard_keysym(&self.session, keysym, state))
            .map_err(input_portal_error)
    }

    /// Sends a mouse button using its Linux evdev button code.
    pub fn button(&self, button: i32, pressed: bool) -> Result<(), CaptureError> {
        let state = if pressed { KeyState::Pressed } else { KeyState::Released };
        self.runtime
            .block_on(self.remote.notify_pointer_button(&self.session, button, state))
            .map_err(input_portal_error)
    }

    /// Sends a smooth scroll delta.
    pub fn scroll(&self, dx: f64, dy: f64) -> Result<(), CaptureError> {
        self.runtime
            .block_on(self.remote.notify_pointer_axis(&self.session, dx, dy, true))
            .map_err(input_portal_error)
    }
}

fn input_portal_error(error: PortalError) -> CaptureError {
    CaptureError::System(format!(
        "the desktop portal refused an input event; confirm that desktop control is still approved: {error}"
    ))
}

fn lock_restore_token() -> std::sync::MutexGuard<'static, Option<String>> {
    RESTORE_TOKEN.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(PoisonError::into_inner)
}

fn portal_error(error: PortalError) -> CaptureError {
    match error {
        PortalError::Response(ResponseError::Cancelled) => CaptureError::Cancelled,
        PortalError::Response(ResponseError::Other) => CaptureError::System(
            "the desktop portal denied this request; retry and approve the requested screen-sharing or keyboard/pointer access in the privacy dialog, then check your desktop privacy settings".to_owned(),
        ),
        PortalError::PortalNotFound(_) => CaptureError::PortalUnavailable,
        error => CaptureError::System(format!(
            "{error}. Check that your graphical session's ScreenCast portal and PipeWire service are running."
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PixelFormat {
    Rgb,
    Bgr,
    Rgba,
    Bgra,
    Rgbx,
    Bgrx,
    Xrgb,
    Xbgr,
    Argb,
    Abgr,
}

impl PixelFormat {
    fn from_spa(format: spa::param::video::VideoFormat) -> Option<Self> {
        use spa::param::video::VideoFormat as SpaFormat;
        match format {
            SpaFormat::RGB => Some(Self::Rgb),
            SpaFormat::BGR => Some(Self::Bgr),
            SpaFormat::RGBA => Some(Self::Rgba),
            SpaFormat::BGRA => Some(Self::Bgra),
            SpaFormat::RGBx => Some(Self::Rgbx),
            SpaFormat::BGRx => Some(Self::Bgrx),
            SpaFormat::xRGB => Some(Self::Xrgb),
            SpaFormat::xBGR => Some(Self::Xbgr),
            SpaFormat::ARGB => Some(Self::Argb),
            SpaFormat::ABGR => Some(Self::Abgr),
            _ => None,
        }
    }

    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb | Self::Bgr => 3,
            Self::Rgba
            | Self::Bgra
            | Self::Rgbx
            | Self::Bgrx
            | Self::Xrgb
            | Self::Xbgr
            | Self::Argb
            | Self::Abgr => 4,
        }
    }

    fn rgb(self, pixel: &[u8]) -> [u8; 3] {
        match self {
            Self::Rgb | Self::Rgba | Self::Rgbx => [pixel[0], pixel[1], pixel[2]],
            Self::Bgr | Self::Bgra | Self::Bgrx => [pixel[2], pixel[1], pixel[0]],
            Self::Xrgb | Self::Argb => [pixel[1], pixel[2], pixel[3]],
            Self::Xbgr | Self::Abgr => [pixel[3], pixel[2], pixel[1]],
        }
    }
}

struct CaptureData {
    video_info: spa::param::video::VideoInfoRaw,
    pixel_format: Option<PixelFormat>,
    sender: mpsc::Sender<Result<CapturedFrame, CaptureError>>,
}

struct CapturedFrame {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn capture_pipewire_frame(node_id: u32, remote_fd: OwnedFd, max_width: u32) -> Result<Frame, CaptureError> {
    let mainloop = pw::main_loop::MainLoopBox::new(None)
        .map_err(|error| CaptureError::System(format!("could not create the PipeWire main loop: {error}")))?;
    let context = pw::context::ContextBox::new(mainloop.loop_(), None)
        .map_err(|error| CaptureError::System(format!("could not create the PipeWire context: {error}")))?;
    let core = context.connect_fd(remote_fd, None).map_err(|error| {
        CaptureError::System(format!(
            "could not connect to the portal's PipeWire stream: {error}. Check that PipeWire is running."
        ))
    })?;
    let (sender, receiver) = mpsc::channel();
    let stream = pw::stream::StreamBox::new(
        &core,
        "openskydrive-screen-capture",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(|error| CaptureError::System(format!("could not create a PipeWire capture stream: {error}")))?;
    let data = CaptureData { video_info: Default::default(), pixel_format: None, sender };
    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|_, data, _, new| {
            if let pw::stream::StreamState::Error(message) = new {
                let _ = data
                    .sender
                    .send(Err(CaptureError::System(format!("the PipeWire screen stream failed: {message}"))));
            }
        })
        .param_changed(|_, data, id, param| {
            let Some(param) = param else {
                return;
            };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let (media_type, media_subtype) = match spa::param::format_utils::parse_format(param) {
                Ok(format) => format,
                Err(error) => {
                    let _ = data.sender.send(Err(CaptureError::System(format!(
                        "could not read the PipeWire video format: {error}"
                    ))));
                    return;
                }
            };
            if media_type != spa::param::format::MediaType::Video
                || media_subtype != spa::param::format::MediaSubtype::Raw
            {
                return;
            }
            if let Err(error) = data.video_info.parse(param) {
                let _ = data.sender.send(Err(CaptureError::System(format!(
                    "could not parse the PipeWire video format: {error}"
                ))));
                return;
            }
            data.pixel_format = PixelFormat::from_spa(data.video_info.format());
            if data.pixel_format.is_none() {
                let _ = data.sender.send(Err(CaptureError::System(format!(
                    "the PipeWire stream selected an unsupported pixel format: {:?}",
                    data.video_info.format()
                ))));
            }
        })
        .process(|stream, data| {
            let Some(pixel_format) = data.pixel_format else {
                return;
            };
            let width = data.video_info.size().width;
            let height = data.video_info.size().height;
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(pipewire_data) = buffer.datas_mut().first_mut() else {
                let _ = data.sender.send(Err(CaptureError::System(
                    "the PipeWire stream returned a buffer without video data".to_owned(),
                )));
                return;
            };
            let (offset, size, stride) = {
                let chunk = pipewire_data.chunk();
                (chunk.offset() as usize, chunk.size() as usize, chunk.stride())
            };
            let Some(end) = offset.checked_add(size) else {
                let _ = data.sender.send(Err(CaptureError::System(
                    "the PipeWire video buffer has an invalid size".to_owned(),
                )));
                return;
            };
            let bytes = match pipewire_data.data().and_then(|bytes| bytes.get(offset..end)) {
                Some(bytes) => bytes.to_vec(),
                None => {
                    let _ = data.sender.send(Err(CaptureError::System(
                        "the PipeWire video buffer is not mapped or is truncated".to_owned(),
                    )));
                    return;
                }
            };
            let result = packed_rgb(&bytes, width as usize, height as usize, stride, pixel_format)
                .map(|pixels| CapturedFrame { width, height, pixels });
            let _ = data.sender.send(result);
        })
        .register()
        .map_err(|error| CaptureError::System(format!("could not subscribe to PipeWire frames: {error}")))?;

    let params_bytes = video_format_params()?;
    let param = spa::pod::Pod::from_bytes(&params_bytes)
        .ok_or_else(|| CaptureError::System("could not read PipeWire format options".to_owned()))?;
    let mut params = [param];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node_id),
            pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::DONT_RECONNECT,
            &mut params,
        )
        .map_err(|error| {
            CaptureError::System(format!("could not connect the PipeWire screen stream: {error}"))
        })?;

    let started = Instant::now();
    let captured = loop {
        match receiver.try_recv() {
            Ok(result) => break result?,
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(CaptureError::System(
                    "the PipeWire screen stream stopped before returning a frame".to_owned(),
                ));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if started.elapsed() >= CAPTURE_TIMEOUT {
            return Err(CaptureError::TimedOut);
        }
        mainloop.loop_().iterate(Duration::from_millis(50));
    };

    encode_frame(captured, max_width)
}

fn video_format_params() -> Result<Vec<u8>, CaptureError> {
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            spa::param::video::VideoFormat::RGB,
            spa::param::video::VideoFormat::RGB,
            spa::param::video::VideoFormat::BGR,
            spa::param::video::VideoFormat::RGBA,
            spa::param::video::VideoFormat::BGRA,
            spa::param::video::VideoFormat::RGBx,
            spa::param::video::VideoFormat::BGRx,
            spa::param::video::VideoFormat::xRGB,
            spa::param::video::VideoFormat::xBGR,
            spa::param::video::VideoFormat::ARGB,
            spa::param::video::VideoFormat::ABGR
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle { width: 1920, height: 1080 },
            spa::utils::Rectangle { width: 1, height: 1 },
            spa::utils::Rectangle { width: 8192, height: 8192 }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 30, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction { num: 60, denom: 1 }
        ),
    );
    Ok(spa::pod::serialize::PodSerializer::serialize(
        Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map_err(|error| CaptureError::System(format!("could not build PipeWire format options: {error}")))?
    .0
    .into_inner())
}

fn packed_rgb(
    pixels: &[u8],
    width: usize,
    height: usize,
    stride: i32,
    format: PixelFormat,
) -> Result<Vec<u8>, CaptureError> {
    let bytes_per_pixel = format.bytes_per_pixel();
    let row_bytes = width
        .checked_mul(bytes_per_pixel)
        .ok_or_else(|| CaptureError::System("the PipeWire video row size overflowed".to_owned()))?;
    let stride = usize::try_from(stride).map_err(|_| {
        CaptureError::System("the PipeWire video stream returned a negative row stride".to_owned())
    })?;
    if width == 0 || height == 0 || stride == 0 || stride < row_bytes {
        return Err(CaptureError::System(
            "the PipeWire video row stride is smaller than the image width".to_owned(),
        ));
    }
    let required = stride
        .checked_mul(height.saturating_sub(1))
        .and_then(|length| length.checked_add(row_bytes))
        .ok_or_else(|| CaptureError::System("the PipeWire video size overflowed".to_owned()))?;
    if pixels.len() < required {
        return Err(CaptureError::System(
            "the PipeWire video buffer does not contain a complete frame".to_owned(),
        ));
    }
    let output_len = width
        .checked_mul(height)
        .and_then(|length| length.checked_mul(3))
        .ok_or_else(|| CaptureError::System("the converted frame size overflowed".to_owned()))?;
    let mut output = Vec::with_capacity(output_len);
    for row in pixels.chunks(stride).take(height) {
        for pixel in row[..row_bytes].chunks_exact(bytes_per_pixel) {
            output.extend_from_slice(&format.rgb(pixel));
        }
    }
    Ok(output)
}

fn encode_frame(frame: CapturedFrame, max_width: u32) -> Result<Frame, CaptureError> {
    let (width, height) = picture_size(f64::from(frame.width), f64::from(frame.height), max_width);
    let image: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_raw(frame.width, frame.height, frame.pixels).ok_or(CaptureError::Encoding)?;
    let image = image::imageops::resize(&image, width, height, FilterType::Lanczos3);
    let pixels = image.into_raw();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
        .encode(&pixels, width, height, ExtendedColorType::Rgb8)
        .map_err(|_| CaptureError::Encoding)?;
    let cells = thumbnail(
        &pixels,
        PixelLayout {
            width: width as usize,
            height: height as usize,
            bytes_per_row: width as usize * 3,
            bytes_per_pixel: 3,
        },
    );
    Ok(Frame { jpeg, width, height, thumbnail: cells })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_packed_rgb_channel_order() {
        for (format, input, expected) in [
            (PixelFormat::Rgb, &[1, 2, 3][..], &[1, 2, 3][..]),
            (PixelFormat::Bgr, &[3, 2, 1][..], &[1, 2, 3][..]),
            (PixelFormat::Rgba, &[1, 2, 3, 4][..], &[1, 2, 3][..]),
            (PixelFormat::Bgra, &[3, 2, 1, 4][..], &[1, 2, 3][..]),
            (PixelFormat::Rgbx, &[1, 2, 3, 0][..], &[1, 2, 3][..]),
            (PixelFormat::Bgrx, &[3, 2, 1, 0][..], &[1, 2, 3][..]),
            (PixelFormat::Xrgb, &[0, 1, 2, 3][..], &[1, 2, 3][..]),
            (PixelFormat::Xbgr, &[0, 3, 2, 1][..], &[1, 2, 3][..]),
            (PixelFormat::Argb, &[4, 1, 2, 3][..], &[1, 2, 3][..]),
            (PixelFormat::Abgr, &[4, 3, 2, 1][..], &[1, 2, 3][..]),
        ] {
            assert_eq!(
                packed_rgb(input, 1, 1, input.len() as i32, format).expect("valid packed pixel"),
                expected
            );
        }
    }

    #[test]
    fn conversion_ignores_row_padding() {
        let pixels = [1, 2, 3, 90, 4, 5, 6, 91];
        assert_eq!(
            packed_rgb(&pixels, 1, 2, 4, PixelFormat::Rgb).expect("valid padded frame"),
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn conversion_rejects_negative_stride_and_truncated_frames() {
        assert!(packed_rgb(&[1, 2, 3], 1, 1, -3, PixelFormat::Rgb).is_err());
        assert!(packed_rgb(&[1, 2, 3], 1, 2, 3, PixelFormat::Rgb).is_err());
        assert!(packed_rgb(&[1, 2, 3], 2, 1, 3, PixelFormat::Rgb).is_err());
        assert!(packed_rgb(&[], 0, 1, 0, PixelFormat::Rgb).is_err());
    }

    #[test]
    fn portal_cancellation_is_reported_without_fallback() {
        assert_eq!(portal_error(PortalError::Response(ResponseError::Cancelled)), CaptureError::Cancelled);
    }

    #[test]
    fn portal_refusal_has_actionable_permission_guidance() {
        let error = portal_error(PortalError::Response(ResponseError::Other));
        assert!(
            error.to_string().contains("approve the requested screen-sharing or keyboard/pointer access")
        );
    }

    #[test]
    fn jpeg_encoding_produces_a_valid_sized_frame() {
        let frame =
            encode_frame(CapturedFrame { width: 640, height: 400, pixels: vec![80; 640 * 400 * 3] }, 320)
                .expect("valid RGB frame should encode");
        assert_eq!((frame.width, frame.height), (320, 200));
        assert!(frame.jpeg.starts_with(&[0xff, 0xd8]));
        assert_eq!(frame.thumbnail.len(), crate::THUMBNAIL_COLUMNS * crate::THUMBNAIL_ROWS);
    }
}
