//! Isolate the wait after a wake arrives while a visible window is drawing.
//! Link against the winit library built from the browser's existing lockfile.
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::pump_events::EventLoopExtPumpEvents;
use winit::window::{Window, WindowId};

#[derive(Default)]
struct Probe {
    window: Option<Window>,
    respond: bool,
    user_event: Option<Instant>,
    count: usize,
}

impl ApplicationHandler<()> for Probe {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            self.window = Some(event_loop.create_window(
                Window::default_attributes().with_title("Wake timing").with_active(false)
            ).unwrap());
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        self.user_event = Some(Instant::now());
        self.count += 1;
        if self.respond {
            event_loop.set_control_flow(ControlFlow::Poll);
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

fn main() {
    assert!(cfg!(target_os = "macos"));
    assert_eq!(std::env::var("RUNNER_ENVIRONMENT").as_deref(), Ok("github-hosted"));
    let mut events = EventLoop::<()>::with_user_event().build().unwrap();
    let mut probe = Probe::default();
    let proxy = events.create_proxy();
    for _ in 0..10 {
        let _ = events.pump_app_events(Some(Duration::from_millis(25)), &mut probe);
    }
    assert!(probe.window.is_some());
    println!("round,policy,arrival,turns,handled_ms,returned_ms");
    for round in 0..8 {
        let mut order = [false, true];
        if round % 2 == 1 {
            order.reverse();
        }
        for respond in order {
            probe.respond = respond;
            for mode in ["queued", "waiting", "idle"] {
                events.set_control_flow(ControlFlow::Wait);
                for _ in 0..3 {
                    let _ = events.pump_app_events(Some(Duration::ZERO), &mut probe);
                }
                let before = probe.count;
                probe.user_event = None;
                let deliver = if mode == "waiting" {
                    let sender = proxy.clone();
                    Some(std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(25));
                        sender.send_event(()).unwrap();
                    }))
                } else {
                    if mode == "queued" {
                        proxy.send_event(()).unwrap();
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    None
                };
                let t = Instant::now();
                let mut turns = 0;
                loop {
                    turns += 1;
                    let _ = events.pump_app_events(Some(Duration::from_millis(350)), &mut probe);
                    events.set_control_flow(ControlFlow::Wait);
                    if mode == "idle" || probe.count > before {
                        break;
                    }
                    assert!(t.elapsed() < Duration::from_secs(3));
                }
                let dt = t.elapsed().as_secs_f64() * 1000.0;
                if let Some(thread) = deliver {
                    thread.join().unwrap();
                }
                assert_eq!(probe.count - before, usize::from(mode != "idle"));
                let at = probe.user_event.map_or(0.0, |u| (u - t).as_secs_f64() * 1000.0);
                let policy = if respond { "wake" } else { "default" };
                println!("{round},{policy},{mode},{turns},{at:.4},{dt:.4}");
            }
        }
    }
}
