//! Gamepad input on a dedicated polling thread.
//!
//! Only pressed edges are emitted for A/B/Y, so holding A or Y never launches
//! a game twice. D-pad and left stick navigation repeat with a delay.

use eframe::egui;
use gilrs::{Axis, Button, Gilrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Left,
    Right,
    Up,
    Down,
    Confirm,
    Back,
    Both,
}

pub struct Gamepad {
    actions: Receiver<Action>,
    connected: Arc<AtomicBool>,
}

impl Gamepad {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let flag = connected.clone();
        thread::Builder::new()
            .name("gamepad-input".to_string())
            .spawn(move || poll_gamepad(ctx, tx, flag))
            .ok();
        Self {
            actions: rx,
            connected,
        }
    }

    pub fn poll(&self) -> Vec<Action> {
        let mut out = Vec::new();
        while let Ok(action) = self.actions.try_recv() {
            out.push(action);
        }
        out
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }
}

fn poll_gamepad(ctx: egui::Context, tx: mpsc::Sender<Action>, connected: Arc<AtomicBool>) {
    let mut gilrs = match Gilrs::new() {
        Ok(g) => g,
        Err(_) => return,
    };
    let mut prev = [false; 3]; // confirm, back, both
    let mut nav = (0i32, 0i32);
    let mut next_repeat = Instant::now();
    loop {
        while gilrs.next_event().is_some() {}
        let pad = gilrs
            .gamepads()
            .find(|(_, pad)| pad.is_connected())
            .map(|(_, pad)| pad);
        let Some(pad) = pad else {
            connected.store(false, Ordering::Relaxed);
            // Do not spam the UI while no pad is connected.
            thread::sleep(Duration::from_millis(400));
            prev = [false; 3];
            nav = (0, 0);
            continue;
        };
        connected.store(true, Ordering::Relaxed);

        let mut actions: Vec<Action> = Vec::new();
        let buttons = [
            (Button::South, 0usize),
            (Button::East, 1usize),
            (Button::North, 2usize),
        ];
        for (button, idx) in buttons {
            let pressed = pad.is_pressed(button);
            if pressed && !prev[idx] {
                actions.push(match idx {
                    0 => Action::Confirm,
                    1 => Action::Back,
                    _ => Action::Both,
                });
            }
            prev[idx] = pressed;
        }

        let axis_x = pad.axis_data(Axis::LeftStickX).map_or(0.0, |a| a.value());
        let axis_y = pad.axis_data(Axis::LeftStickY).map_or(0.0, |a| a.value());
        let dir_x = if pad.is_pressed(Button::DPadLeft) || axis_x < -0.55 {
            -1
        } else if pad.is_pressed(Button::DPadRight) || axis_x > 0.55 {
            1
        } else {
            0
        };
        let dir_y = if pad.is_pressed(Button::DPadUp) || axis_y > 0.55 {
            -1
        } else if pad.is_pressed(Button::DPadDown) || axis_y < -0.55 {
            1
        } else {
            0
        };
        let now = Instant::now();
        let new_nav = (dir_x, dir_y);
        if new_nav != nav {
            nav = new_nav;
            next_repeat = now + Duration::from_millis(380);
            if dir_x < 0 {
                actions.push(Action::Left);
            } else if dir_x > 0 {
                actions.push(Action::Right);
            }
            if dir_y < 0 {
                actions.push(Action::Up);
            } else if dir_y > 0 {
                actions.push(Action::Down);
            }
        } else if new_nav != (0, 0) && now >= next_repeat {
            next_repeat = now + Duration::from_millis(120);
            if dir_x < 0 {
                actions.push(Action::Left);
            } else if dir_x > 0 {
                actions.push(Action::Right);
            }
            if dir_y < 0 {
                actions.push(Action::Up);
            } else if dir_y > 0 {
                actions.push(Action::Down);
            }
        }

        for action in actions {
            if tx.send(action).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        thread::sleep(Duration::from_millis(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_type_is_copy_and_distinct() {
        let a = Action::Confirm;
        let b = a;
        assert_eq!(a, b);
        assert_ne!(Action::Confirm, Action::Back);
        assert_ne!(Action::Both, Action::Confirm);
    }
}