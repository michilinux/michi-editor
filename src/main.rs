mod app;
mod buffer;
mod config;
mod encoding;
mod files;
mod find;
mod i18n;
mod instance;
mod palette;
mod syntax;
mod ui;

use iced::window;

fn main() -> iced::Result {
    let mut paths: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let new_window = paths.iter().any(|p| p.as_os_str() == "--new-window");
    paths.retain(|p| p.as_os_str() != "--new-window");

    // One window per user: while an editor runs, a launch hands its files to it and exits.
    let socket = instance::socket_path().filter(|_| !new_window);
    let mut listening = false;
    if let Some(socket) = &socket {
        if instance::send(socket, &paths) {
            return Ok(());
        }
        // no editor is running: this one listens, so the next launch hands over to it
        listening = instance::listen(socket).is_ok();
    }

    let result = iced::application(
        move || {
            let (mut app, task) = app::App::new();
            app.open_all(paths.clone());
            (app, task)
        },
        app::App::update,
        app::App::view,
    )
    .title("michi-editor")
    .default_font(app::ui_font())
    .subscription(app::App::subscription)
    .window(window::Settings {
        size: iced::Size::new(960.0, 640.0),
        min_size: Some(iced::Size::new(640.0, 400.0)),
        position: window::Position::Centered,
        // No compositor decorations: the tab bar is the title bar.
        decorations: false,
        // Closing asks about unsaved tabs first; the app closes the window itself.
        exit_on_close_request: false,
        platform_specific: window::settings::PlatformSpecific {
            application_id: "io.github.michilinux.MichiEditor".into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .run();

    if let (true, Some(socket)) = (listening, &socket) {
        instance::unlisten(socket);
    }
    result
}
