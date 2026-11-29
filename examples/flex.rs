use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use screenful::{
    backend::{Backend, CrosstermBackend},
    layout::flex::{Edges, FlexDirection, FlexStyle, Gutter, Justify},
    style::{Color, Modifier, Style},
    widgets::{Block, BorderType, Borders, Button, Flex, Link, Paragraph, Spacer, Widget},
    Frame, Terminal,
};
use std::{error::Error, io};

fn main() -> Result<(), Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run(&mut terminal);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    if let Err(err) = result {
        println!("{:?}", err);
    }
    Ok(())
}

fn run<B: Backend>(terminal: &mut Terminal<B>) -> io::Result<()> {
    loop {
        terminal.draw(ui)?;
        if let Event::Key(key) = event::read()? {
            if key.code == KeyCode::Char('q') {
                return Ok(());
            }
        }
    }
}

fn ui<B: Backend>(f: &mut Frame<B>) {
    let ui = Flex::column()
        .style(
            FlexStyle::default()
                .padding(Edges::all(1.0))
                .gap(Gutter::Row, 1.0),
        )
        .child(FlexStyle::default().height(3), |area, buf| {
            Block::default()
                .title(" screenful ")
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .render(area, buf);
        })
        .child(FlexStyle::default().height(3).flex_grow(1.0), |area, buf| {
            let row = Flex::row()
                .style(FlexStyle::default().gap(Gutter::Column, 1.0))
                .child(FlexStyle::default().width(20), |area, buf| {
                    Paragraph::new("flexbox in screenful").render(area, buf);
                })
                .spacer()
                .child(FlexStyle::default().width(12), |area, buf| {
                    Button::new("Quit (q)")
                        .focused(true)
                        .style(Style::default().fg(Color::Yellow))
                        .render(area, buf);
                });
            Block::default()
                .title(" flexbox ")
                .borders(Borders::ALL)
                .render(area, buf);
            let inner = Block::default().borders(Borders::ALL).inner(area);
            row.render(inner, buf);
        })
        .child(FlexStyle::default().height(1), |area, buf| {
            Link::new("https://github.com/discoveryos/screenful", "screenful on GitHub")
                .style(Style::default().add_modifier(Modifier::BOLD))
                .render(area, buf);
        });

    f.render_widget(ui, f.size());

    // Keep the imports honest: `Spacer` and `FlexDirection` are part of the
    // toolkit even when a particular frame does not need them directly.
    let _ = (Spacer::new(), FlexDirection::Row, Justify::Center);
}
