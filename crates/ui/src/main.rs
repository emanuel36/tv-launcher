use std::cell::RefCell;
use std::error::Error;
use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use slint::wgpu_30::WGPUConfiguration;
use slint::{ComponentHandle, GraphicsAPI, PhysicalPosition, RenderingState, Timer};
use tv_core::game::{Button, FromUi, ToUi, from_line, to_line};
use tv_core::texts::Language;
use tv_ui::images::{self, Opened};
use tv_ui::{specs, system};

use crate::app::App;
use crate::bench::{Bench, Files};

mod app;
mod bench;

slint::include_modules!();

/// Time to close in the usual way once the agent is gone.
const CLOSES: Duration = Duration::from_secs(2);

struct Options {
    language: Language,
    /// How many games to invent for the measurement.
    games: usize,
    /// Size of the drawing, when it is not that of the window.
    size: Option<(u32, u32)>,
    /// Corner of the display to open on, or that of Windows if there is none.
    at: Option<(i32, i32)>,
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
        let at = value("--at").and_then(|at| {
            let (x, y) = at.split_once(',')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        });
        Ok(Self {
            at,
            language: value("--language")
                .map_or_else(system::language, |name| Language::from_locale(name)),
            games: value("--games").map_or(Ok(5), |games| games.parse())?,
            size: size.transpose()?,
            bench: value("--bench")
                .map(|seconds| seconds.parse().map(Duration::from_secs))
                .transpose()?,
            log: value("--log").map(PathBuf::from),
        })
    }
}

/// What reaches the thread of the interface from the others.
enum News {
    Message(ToUi),
    /// A press of the measurement, with the moment when it was sent.
    Press(Button, Instant),
    Image(Opened),
    /// The agent is gone, or the measurement is over.
    End,
}

/// Sends news to the thread of the interface.
#[derive(Clone)]
struct Mailbox {
    news: Sender<News>,
    window: slint::Weak<MainWindow>,
}

impl Mailbox {
    fn send(&self, news: News) {
        if self.news.send(news).is_ok() {
            let _ = self
                .window
                .upgrade_in_event_loop(|window| window.invoke_news());
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let options = Options::from_args()?;
    slint::BackendSelector::new()
        .require_wgpu_30(WGPUConfiguration::default())
        .select()?;
    let window = MainWindow::new()?;
    let (news, inbox) = channel();
    let mailbox = Mailbox {
        news,
        window: window.as_weak(),
    };
    let images = images::start({
        let mailbox = mailbox.clone();
        move |image| mailbox.send(News::Image(image))
    });
    let app = App::new(window.as_weak(), options.language, options.size, images);
    let app = Rc::new(RefCell::new(app));

    window.window().set_rendering_notifier({
        let app = app.clone();
        move |state, api| on_render(&mut app.borrow_mut(), &state, api)
    })?;
    window.on_press({
        let app = app.clone();
        move |pressed| {
            let answers = app.borrow_mut().press(pressed.into());
            answers.into_iter().for_each(answer);
        }
    });
    window.on_news({
        let app = app.clone();
        move || on_news(&app, &inbox)
    });
    window.on_rest({
        let app = app.clone();
        move || app.borrow_mut().take_rest()
    });
    tick(app.clone());
    // Windows may take a moment to tell, and the games do not wait for it.
    std::thread::spawn({
        let window = window.as_weak();
        move || {
            let [processor, graphics, memory] = specs::read().map(Into::into);
            let specs = Specs {
                processor,
                graphics,
                memory,
            };
            window.upgrade_in_event_loop(move |window| window.set_specs(specs))
        }
    });

    let files = match options.bench {
        Some(duration) => {
            let files = Files::new()?;
            let games = files.games(options.games)?;
            app.borrow_mut().bench = Some(Bench::new(duration));
            app.borrow_mut().receive(games);
            let end = mailbox.clone();
            let press = move |button| mailbox.send(News::Press(button, Instant::now()));
            bench::drive(options.games, duration, press, move || end.send(News::End));
            Some(files)
        }
        None => {
            listen(mailbox);
            answer(FromUi::Ready);
            None
        }
    };
    if let Some((x, y)) = options.at {
        window.window().set_position(PhysicalPosition::new(x, y));
    }
    window.window().set_fullscreen(true);
    window.run()?;
    drop(files);

    let app = app.borrow();
    let report = app
        .bench
        .as_ref()
        .and_then(|bench| bench.report(app.games()));
    if let (Some(log), Some(report)) = (&options.log, report) {
        std::fs::write(log, report)?;
    }
    Ok(())
}

/// Reads what the agent writes, until it closes.
fn listen(mailbox: Mailbox) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(message) = from_line(&line) {
                mailbox.send(News::Message(message));
            }
        }
        mailbox.send(News::End);
        // While the window is still opening, that may be lost, and nobody else would close it.
        std::thread::sleep(CLOSES);
        std::process::exit(0);
    });
}

fn on_news(app: &RefCell<App>, inbox: &Receiver<News>) {
    for news in inbox.try_iter() {
        match news {
            News::Message(ToUi::Front(window)) => system::give_front(window),
            News::Message(message) => {
                let answers = match message {
                    ToUi::Press(button) => app.borrow_mut().press(button),
                    ToUi::Call => app.borrow_mut().call(),
                    message => app.borrow_mut().receive(message),
                };
                answers.into_iter().for_each(answer);
            }
            News::Press(button, sent) => {
                let mut app = app.borrow_mut();
                app.bench.iter_mut().for_each(|bench| bench.press(sent));
                app.press(button);
            }
            News::Image(image) => app.borrow_mut().take_image(image),
            News::End => {
                let _ = slint::quit_event_loop();
            }
        }
    }
}

/// Tells the agent what the user wants.
fn answer(message: FromUi) {
    let mut out = std::io::stdout().lock();
    // Without an agent there is nobody to tell.
    let _ = out.write_all(to_line(&message).as_bytes());
    let _ = out.flush();
    if message == FromUi::Exit {
        let _ = slint::quit_event_loop();
    }
}

/// Updates the clock now and at the start of each minute.
fn tick(app: Rc<RefCell<App>>) {
    app.borrow().tick();
    let left = Duration::from_secs(60 - system::unix_now() % 60);
    Timer::single_shot(left, move || tick(app));
}

fn on_render(app: &mut App, state: &RenderingState, api: &GraphicsAPI) {
    match (state, api) {
        (RenderingState::BeforeRendering, GraphicsAPI::WGPU30 { device, queue, .. }) => {
            app.before_frame(device, queue);
        }
        (RenderingState::AfterRendering, _) => app.after_frame(),
        (RenderingState::RenderingTeardown, _) => app.drop_renderer(),
        _ => {}
    }
}
