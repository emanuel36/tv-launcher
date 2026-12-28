use std::cell::RefCell;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::wgpu_30::WGPUConfiguration;
use slint::{ComponentHandle, GraphicsAPI, Image, RenderingState, Timer};
use tv_core::carousel::layout;
use tv_core::frame_stats::FrameStats;
use tv_core::navigation::Navigation;
use tv_ui::renderer::CarouselRenderer;
use tv_ui::test_covers;

slint::include_modules!();

/// Longest time of a frame at 60 Hz, in milliseconds.
const BUDGET_MS: f32 = 16.6;
/// How long the measurement watches the screen without movement.
const STILL: Duration = Duration::from_secs(3);

struct Options {
    games: usize,
    /// Size of the drawing, when it is not that of the window.
    size: Option<(u32, u32)>,
    bench: Option<Duration>,
    log: Option<PathBuf>,
}

impl Options {
    fn from_args() -> Result<Self, Box<dyn Error>> {
        let args: Vec<String> = std::env::args().collect();
        let value = |name: &str| {
            let at = args.iter().position(|arg| arg == name)?;
            args.get(at + 1)
        };
        let size = value("--size").map(|size| {
            let (width, height) = size
                .split_once('x')
                .ok_or("--size needs <width>x<height>")?;
            Ok::<_, Box<dyn Error>>((width.parse()?, height.parse()?))
        });
        Ok(Self {
            games: value("--games").map_or(Ok(5), |games| games.parse())?,
            size: size.transpose()?,
            bench: value("--bench")
                .map(|seconds| seconds.parse().map(Duration::from_secs))
                .transpose()?,
            log: value("--log").map(PathBuf::from),
        })
    }
}

/// Everything that changes while the window is open.
struct Scene {
    start: Instant,
    navigation: Navigation,
    renderer: Option<CarouselRenderer>,
    /// The last position that was drawn.
    drawn: Option<f32>,
    direction: i32,
    bench: Option<Duration>,
    last_frame: Option<Instant>,
    frame_ms: Vec<f32>,
    still_frames: u32,
}

impl Scene {
    fn bench_is_over(&self) -> bool {
        self.bench
            .is_some_and(|duration| self.start.elapsed() >= duration)
    }

    /// Counts the frame and, while measuring, keeps the row moving.
    fn measure(&mut self, games: usize) {
        if self.bench.is_none() {
            return;
        }
        let now = Instant::now();
        let last = self.last_frame.replace(now);
        if self.bench_is_over() && !self.navigation.is_moving(self.start.elapsed()) {
            self.still_frames += 1;
            return;
        }
        self.frame_ms
            .extend(last.map(|last| (now - last).as_secs_f32() * 1000.0));
        let elapsed = self.start.elapsed();
        if !self.bench_is_over() && !self.navigation.is_moving(elapsed) {
            // Two games have no loop, so the row goes back and forth.
            if games < 3 && self.drawn.is_some() {
                self.direction = if self.navigation.selected() == 0 {
                    1
                } else {
                    -1
                };
            }
            self.navigation.press(elapsed, self.direction);
        }
    }

    fn report(&self, options: &Options) -> Option<String> {
        // The first frames include creating the window and sending the covers.
        let stats = FrameStats::new(self.frame_ms.get(5..)?)?;
        let mut text = String::new();
        let _ = write!(
            text,
            "games={} size={:?} frames={} p50={:.2} p99={:.2} within={:.4} still={}",
            options.games,
            options.size,
            self.frame_ms.len(),
            stats.p50,
            stats.p99,
            stats.share_within(BUDGET_MS),
            self.still_frames,
        );
        Some(text)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let options = Rc::new(Options::from_args()?);
    slint::BackendSelector::new()
        .require_wgpu_30(WGPUConfiguration::default())
        .select()?;
    let window = MainWindow::new()?;
    let scene = Rc::new(RefCell::new(Scene {
        start: Instant::now(),
        navigation: Navigation::new(options.games),
        renderer: None,
        drawn: None,
        direction: 1,
        bench: options.bench,
        last_frame: None,
        frame_ms: Vec::new(),
        still_frames: 0,
    }));

    window.window().set_rendering_notifier({
        let (window, scene, options) = (window.as_weak(), scene.clone(), options.clone());
        move |state, api| {
            if let Some(window) = window.upgrade() {
                on_render(&window, &mut scene.borrow_mut(), &options, state, api);
            }
        }
    })?;
    window.on_move({
        let (window, scene) = (window.as_weak(), scene.clone());
        move |direction| {
            let mut scene = scene.borrow_mut();
            let now = scene.start.elapsed();
            scene.navigation.press(now, direction);
            if let Some(window) = window.upgrade() {
                window.window().request_redraw();
            }
        }
    });
    window.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    window.window().set_fullscreen(true);
    if let Some(duration) = options.bench {
        Timer::single_shot(duration + STILL, || {
            let _ = slint::quit_event_loop();
        });
    }
    window.run()?;

    if let (Some(log), Some(report)) = (&options.log, scene.borrow().report(&options)) {
        std::fs::write(log, report)?;
    }
    Ok(())
}

fn on_render(
    window: &MainWindow,
    scene: &mut Scene,
    options: &Options,
    state: RenderingState,
    api: &GraphicsAPI,
) {
    match (state, api) {
        (RenderingState::BeforeRendering, GraphicsAPI::WGPU30 { device, queue, .. }) => {
            let renderer = scene.renderer.get_or_insert_with(|| {
                let screen = window.window().size();
                let (width, height) = options.size.unwrap_or((screen.width, screen.height));
                let mut renderer =
                    CarouselRenderer::new(device.clone(), queue.clone(), width, height);
                renderer.set_covers(&test_covers(options.games));
                renderer
            });
            let now = scene.start.elapsed();
            let position = scene.navigation.position(now);
            // Nothing is drawn, and no new frame is asked for, while the row is still.
            if scene.drawn != Some(position) {
                let texture = renderer.render(&layout(options.games, position));
                match Image::try_from(texture) {
                    Ok(image) => window.set_carousel(image),
                    Err(error) => eprintln!("the carousel cannot be shown: {error}"),
                }
                let name = match options.games {
                    0 => String::new(),
                    _ => format!("Game {}", scene.navigation.selected() + 1),
                };
                window.set_game_name(name.into());
                scene.drawn = Some(position);
            }
            scene.measure(options.games);
            if scene.navigation.is_moving(now) || scene.navigation.is_moving(scene.start.elapsed())
            {
                window.window().request_redraw();
            }
        }
        (RenderingState::RenderingTeardown, _) => scene.renderer = None,
        _ => {}
    }
}
