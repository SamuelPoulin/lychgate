//! The theme behind the form: a Rune compositor that draws the passes at the backdrop slot.

use lychgate::layers::Pass;
use lychgate::theme::Ui;
use lychgate::uniforms::{Lychgate, rgba};
use rune::compose::{Compositor, DeviceKey, Frame};
use rune::wgpu;

use super::State;
use super::engine::Engine;
use super::view::PASSWORD;

/// The `El::effect` mark of the full-window backdrop.
pub const BACKDROP: u32 = 1;

/// Whether a GPU can draw themes. Rune draws the form without one, but not a compositor: without
/// this check a machine with no usable GPU would get a black screen and no login. Rune has no
/// way to ask before it starts, so this asks wgpu the same question.
pub fn gpu_ready() -> Result<(), &'static str> {
    let adapters = pollster::block_on(rune::render::Gpu::instance().enumerate_adapters(wgpu::Backends::all()));
    if adapters
        .iter()
        .any(|a| a.features().contains(wgpu::Features::IMMEDIATES))
    {
        Ok(())
    } else {
        Err("no GPU can draw themes here, so the theme is off")
    }
}

pub struct Backdrop {
    passes: Vec<Pass>,
    /// The parts of `Lychgate` fixed by the theme.
    theme: Lychgate,
    device: Option<DeviceKey>,
    engine: Option<Engine>,
}

impl Backdrop {
    pub fn new(passes: Vec<Pass>, ui: &Ui) -> Backdrop {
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
            passes,
            theme,
            device: None,
            engine: None,
        }
    }
}

impl Compositor<State> for Backdrop {
    fn features(&self) -> wgpu::Features {
        wgpu::Features::IMMEDIATES
    }

    fn render(&mut self, f: &mut Frame<'_, State>) {
        let Some((rect, scale)) = f.rt.effect_slot(BACKDROP).map(|s| (s.rect, s.scale)) else {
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
        let s = state.screen.signals(state.password.text.chars().count());
        let field = f.rt.presented(PASSWORD).map_or([0.0; 4], |([x, y, w, h], _)| {
            [x * scale - rect[0], y * scale - rect[1], w * scale, h * scale]
        });
        let screen = state.monitor.map_or([0.0, 0.0, size[0], size[1]], |[x, y, w, h]| {
            [x - rect[0], y - rect[1], w, h]
        });
        let globals = Lychgate {
            field,
            screen,
            resolution: size,
            time: s.time,
            scale,
            typing: s.typing,
            since_key: s.since_key,
            fail: s.fail,
            success: s.success,
            chars: s.chars,
            ..self.theme
        };
        engine.draw(f, &self.passes, globals);
    }

    fn release_gpu(&mut self) {
        self.engine = None;
        self.device = None;
    }
}
