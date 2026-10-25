use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event as CrosstermEvent, KeyEventKind},
    execute,
};
use jevalan_tui_visual_lab::App;
use std::io::{self, stdout};

fn main() -> io::Result<()> {
    let mut app = App::default();
    execute!(stdout(), EnableMouseCapture)?;
    let result: io::Result<()> = ratatui::run(|terminal| {
        loop {
            terminal.draw(|frame| app.draw(frame))?;
            match event::read()? {
                CrosstermEvent::Key(key) if key.kind == KeyEventKind::Press => {
                    app.handle_key(key.code);
                    if app.should_quit() {
                        break Ok(());
                    }
                }
                CrosstermEvent::Resize(_, _) => {}
                CrosstermEvent::Mouse(mouse) => app.handle_mouse(mouse),
                _ => {}
            }
        }
    });
    let cleanup = execute!(stdout(), DisableMouseCapture);
    result?;
    cleanup?;
    Ok(())
}
