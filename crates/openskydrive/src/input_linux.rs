//! Portal-authorized input events for Linux Wayland sessions.

use osd_capture::linux::InteractiveCapture;
use osd_command::{Modifiers, MouseButton};
use osd_input::{EventSink, InputError, MouseAction, PictureGeometry, ScreenPoint};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub struct PortalSink {
    portal: Arc<Mutex<InteractiveCapture>>,
    pointer: Option<ScreenPoint>,
    held_modifiers: Modifiers,
    active_modifiers: Modifiers,
}

impl PortalSink {
    pub fn new(portal: Arc<Mutex<InteractiveCapture>>) -> Self {
        Self {
            portal,
            pointer: None,
            held_modifiers: Modifiers::default(),
            active_modifiers: Modifiers::default(),
        }
    }

    fn send(
        &self,
        action: impl FnOnce(&InteractiveCapture) -> Result<(), osd_capture::CaptureError>,
    ) -> Result<(), InputError> {
        action(&lock(&self.portal)).map_err(|error| InputError::Other(error.to_string()))
    }

    fn sync_modifiers(&mut self, requested: Modifiers) -> Result<(), InputError> {
        let keys = [
            (29_u16, self.active_modifiers.control, requested.control),
            (56, self.active_modifiers.option, requested.option),
            (42, self.active_modifiers.shift, requested.shift),
            (125, self.active_modifiers.command, requested.command),
            (464, self.active_modifiers.function, requested.function),
        ];
        for (code, held, requested) in keys {
            if held != requested {
                self.send(|portal| portal.key(i32::from(code), requested))?;
            }
        }
        self.active_modifiers = requested;
        Ok(())
    }

    fn update_held_modifier(&mut self, keycode: u16, is_down: bool) {
        let value = match keycode {
            29 => &mut self.held_modifiers.control,
            42 => &mut self.held_modifiers.shift,
            56 => &mut self.held_modifiers.option,
            125 => &mut self.held_modifiers.command,
            464 => &mut self.held_modifiers.function,
            _ => return,
        };
        *value = is_down;
        self.active_modifiers = self.held_modifiers;
    }
}

impl EventSink for PortalSink {
    fn pointer_position(&mut self) -> Result<ScreenPoint, InputError> {
        self.pointer.ok_or(InputError::PointerUnavailable)
    }

    fn mouse(
        &mut self,
        action: MouseAction,
        button: MouseButton,
        at: ScreenPoint,
        _click_count: u8,
        _modifiers: Modifiers,
    ) -> Result<(), InputError> {
        match action {
            MouseAction::Move | MouseAction::Drag => {
                self.send(|portal| portal.move_pointer(at.x, at.y))?;
                self.pointer = Some(at);
            }
            MouseAction::Down | MouseAction::Up => {
                let button = match button {
                    MouseButton::Left => 0x110,
                    MouseButton::Right => 0x111,
                    MouseButton::Middle => 0x112,
                };
                self.send(|portal| portal.button(button, action == MouseAction::Down))?;
                self.pointer = Some(at);
            }
        }
        Ok(())
    }

    fn move_absolute(&mut self, at: ScreenPoint, _modifiers: Modifiers) -> Result<(), InputError> {
        self.send(|portal| portal.move_pointer(at.x, at.y))?;
        self.pointer = Some(at);
        Ok(())
    }

    fn key(&mut self, keycode: u16, is_down: bool, modifiers: Modifiers) -> Result<(), InputError> {
        if is_modifier_key(keycode) {
            self.send(|portal| portal.key(i32::from(keycode), is_down))?;
            self.update_held_modifier(keycode, is_down);
            return Ok(());
        }
        self.sync_modifiers(modifiers)?;
        self.send(|portal| portal.key(i32::from(keycode), is_down))?;
        if !is_down {
            self.sync_modifiers(self.held_modifiers)?;
        }
        Ok(())
    }

    fn type_character(&mut self, character: char) -> Result<(), InputError> {
        let keysym = unicode_keysym(character)?;
        self.send(|portal| portal.keysym(keysym, true))?;
        self.send(|portal| portal.keysym(keysym, false))
    }

    fn scroll(&mut self, dy: i32, dx: i32, _modifiers: Modifiers) -> Result<(), InputError> {
        self.send(|portal| portal.scroll(f64::from(dx), f64::from(dy)))
    }

    fn pause(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

fn is_modifier_key(keycode: u16) -> bool {
    matches!(keycode, 29 | 42 | 56 | 125 | 464)
}

fn unicode_keysym(character: char) -> Result<i32, InputError> {
    let value = 0x0100_0000_u32 | u32::from(character);
    i32::try_from(value)
        .map_err(|_| InputError::Other(format!("cannot type Unicode character {character:?}")))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn geometry(portal: &InteractiveCapture, frame: &osd_capture::Frame) -> Result<PictureGeometry, String> {
    let (screen_width, screen_height) = portal.stream_size();
    if screen_width == 0 || screen_height == 0 || frame.width == 0 || frame.height == 0 {
        return Err("the shared screen or frame has a zero-sized input coordinate space".to_owned());
    }
    let scale_x = f64::from(screen_width) / f64::from(frame.width);
    let scale_y = f64::from(screen_height) / f64::from(frame.height);
    if !scale_x.is_finite() || !scale_y.is_finite() || (scale_x - scale_y).abs() > scale_x.max(scale_y) * 0.01
    {
        return Err("the shared image and portal input stream have different coordinate scales".to_owned());
    }
    Ok(PictureGeometry {
        display_origin: ScreenPoint { x: 0.0, y: 0.0 },
        points_per_pixel: (scale_x + scale_y) / 2.0,
        width: f64::from(frame.width),
        height: f64::from(frame.height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_keysyms_use_the_xkb_unicode_encoding() {
        assert_eq!(unicode_keysym('a'), Ok(0x0100_0061));
        assert_eq!(unicode_keysym('é'), Ok(0x0100_00e9));
    }

    #[test]
    fn modifier_classification_uses_linux_evdev_codes() {
        for code in [29, 42, 56, 125, 464] {
            assert!(is_modifier_key(code));
        }
        assert!(!is_modifier_key(30));
    }
}
