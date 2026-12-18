//! A theme drawn at an effect slot: a Rune compositor that draws the passes there. The login
//! screen has one behind its form; the settings window has one in its preview.

use crate::config::Params;
use crate::layers::Pass;
use crate::login::Signals;
use crate::theme::Ui;
use crate::uniforms::{Lychgate, rgba};
use rune::compose::{Compositor, DeviceKey, Frame};

use super::engine::Engine;

/// The `El::effect` mark of the login screen's full-window backdrop.
pub const BACKDROP: u32 = 1;

/// Whether a GPU can draw themes. Rune draws the form without one, but not a compositor: without
/// this check a machine with no usable GPU would get a black screen and no login. Rune has no
/// way to ask before it starts, so this asks wgpu the same question.
#[cfg(unix)]
pub fn gpu_ready() -> bool {
    let adapters = pollster::block_on(rune::render::Gpu::instance().enumerate_adapters(rune::wgpu::Backends::all()));
    !adapters.is_empty()
}

/// What a backdrop reads from its window's state each frame.
pub trait Stage: 'static {
    /// The login screen's signals: `lg.time`, `lg.typing`, `lg.fail`…
    fn signals(&self) -> Signals;

    /// Where the form's monitor is inside the slot, in pixels, when the slot spans several.
    fn monitor(&self) -> Option<[f32; 4]> {
        None
    }

    /// The width in points of the screen the slot shows shrunk, if it shows one: shaders then
    /// draw at that screen's proportions (its ASCII cells, its blur sizes) rather than the slot's.
    fn shrunk_from(&self) -> Option<f32> {
        None
    }

    /// Another theme to draw from now on, handed over once: its layers and colours.
    fn take_theme(&mut self) -> Option<(Vec<Pass>, Ui)> {
        None
    }

    /// New settings for the theme on show, handed over once. They take new pipelines only, so
    /// a value being dragged doesn't load the theme's pictures again each step.
    fn take_params(&mut self) -> Option<Params> {
        None
    }

    /// What came of the settings last handed over: why they can't draw, if they can't. The
    /// theme then keeps drawing with the ones before.
    fn params_drawn(&mut self, _result: Result<(), String>) {}

    /// Whether the desktop asks for reduced motion, told each frame drawn.
    fn reduced_motion(&mut self, _on: bool) {}
}

pub struct Backdrop {
    /// The `El::effect` mark it draws at.
    mark: u32,
    /// The key of the password field, whose rect shaders get as `lg.field`.
    field: &'static str,
    passes: Vec<Pass>,
    /// The parts of `Lychgate` fixed by the theme.
    theme: Lychgate,
    device: Option<DeviceKey>,
    engine: Option<Engine>,
}

impl Backdrop {
    pub fn new(mark: u32, field: &'static str, passes: Vec<Pass>, ui: &Ui) -> Backdrop {
        let theme = Lychgate {
            background: rgba(&ui.background),
            text: rgba(&ui.text),
            muted: rgba(&ui.muted),
            accent: rgba(&ui.accent),
            panel: rgba(&ui.panel),
            error: rgba(&ui.error),
            ..Lychgate::default()
        };
        Backdrop {
            mark,
            field,
            passes,
            theme,
            device: None,
            engine: None,
        }
    }

    /// Gives the passes the constants `params` sets, for the engine to rebuild the pipelines that
    /// change. Every pass is checked first, so settings that can't draw change nothing.
    fn retune(&mut self, params: &Params) -> Result<(), String> {
        let tuned: Result<Vec<_>, _> = self.passes.iter().map(|p| p.tuned(params)).collect();
        for (pass, constants) in self.passes.iter_mut().zip(tuned.map_err(|e| e.to_string())?) {
            pass.constants = constants;
        }
        Ok(())
    }
}

impl<S: Stage> Compositor<S> for Backdrop {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        let reduced = f.rt.system_reduced_motion();
        f.rt.state.reduced_motion(reduced);
        if let Some((passes, ui)) = f.rt.state.take_theme() {
            *self = Backdrop::new(self.mark, self.field, passes, &ui);
        }
        if let Some(params) = f.rt.state.take_params() {
            f.rt.state.params_drawn(self.retune(&params));
        }
        let Some((rect, scale)) = f.rt.effect_slot(self.mark).map(|s| (s.rect, s.scale)) else {
            return f.draw_ui();
        };
        if self.device != Some(f.device_key()) {
            self.device = Some(f.device_key());
            self.engine = Some(Engine::new(f.device, f.queue, &self.passes));
        }
        let Some(engine) = self.engine.as_mut() else {
            return f.draw_ui();
        };
        let size = [rect[2].round().max(1.0), rect[3].round().max(1.0)];
        let state = &f.rt.state;
        let s = state.signals();
        let field = f.rt.presented(self.field).map_or([0.0; 4], |([x, y, w, h], _)| {
            [x * scale - rect[0], y * scale - rect[1], w * scale, h * scale]
        });
        let screen = state.monitor().map_or([0.0, 0.0, size[0], size[1]], |[x, y, w, h]| {
            [x - rect[0], y - rect[1], w, h]
        });
        let globals = Lychgate {
            field,
            screen,
            resolution: size,
            time: s.time,
            scale: state.shrunk_from().map_or(scale, |w| size[0] / w),
            typing: s.typing,
            since_key: s.since_key,
            fail: s.fail,
            success: s.success,
            chars: s.chars,
            ..self.theme
        };
        engine.draw(f, self.mark, &self.passes, globals);
    }

    fn release_gpu(&mut self) {
        self.engine = None;
        self.device = None;
    }
}
