use std::io::{self, BufRead, stdout};
use std::fs::File;
use std::path::Path;
use std::error::Error;
use crossterm::{
    execute,
    terminal,
    terminal::{
        enable_raw_mode, disable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
        Clear, ClearType
    },
    event::{
        self,
        Event,
        KeyCode,
        EnableMouseCapture,
        DisableMouseCapture,
    },
};
use ratatui::{
    backend::CrosstermBackend,
    Terminal,

};
use ratatui::{
    Frame,
    layout::{Layout, Constraint, Direction},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    style::{Style, Color},
};

use std::time::{Duration, SystemTime};


use std::process::Command;
use std::collections::HashSet;

use uuid::Uuid;
use std::env;
use std::fs;


struct Profile {
    name: String,
    ip: String,
    user: String,
    password: String,
    port: String,
}


struct Sessions {
    name: String
}


struct App {
    profiles: Vec<Profile>,
    state: ListState,
    socket: String,
}

fn list_profile(file_path: &str,) -> Result<Vec<Profile>, io::Error> {
    let path = Path::new(file_path);
    let file = File::open(path)?;
    let reader = io::BufReader::new(file);

    let mut list = Vec::new();

    for line in reader.lines() {
        let line = line?;
        let parts: Vec<&str> = line.split(',').collect();

        if parts.len() >= 3 {
            list.push(Profile {
                name: parts[0].to_string(),
                ip: parts[1].to_string(),
                user: parts[2].to_string(),
                password: parts[3].to_string(),
                port: parts[4].to_string(),
            })
        }
    }
    Ok(list)
}


fn suspend_tui() -> io::Result<()> {
    disable_raw_mode()?;

    execute!(
        stdout(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;

    Ok(())
}

fn setup_terminal() -> io::Result<
    Terminal<CrosstermBackend<std::io::Stdout>>
> {

    enable_raw_mode()?;

    execute!(
        stdout(),
        EnterAlternateScreen,
        EnableMouseCapture
    )?;

    let backend = CrosstermBackend::new(stdout());

    Terminal::new(backend)
}


fn handle_input(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    file_path: &str,
) -> Result<bool, io::Error> {
    let socket = &app.socket;
    if let Event::Key(key) = event::read()? {
        match key.code {
            KeyCode::Enter => {
                let selected = app.state.selected().unwrap_or(0);
                let p = &app.profiles[selected];

                if let Err(e) = run_expect(p, &socket, file_path) {
                    eprintln!("Error: {}", e);
                }
                terminal.clear()?;
                terminal.draw(|f| ui(f, app))?;
            }

            KeyCode::Char('r') => {
                let selected = app.state.selected().unwrap_or(0);
                let p = &app.profiles[selected];

                suspend_tui();
                dtach_reattach(p, &socket)?;
                *terminal = setup_terminal()?;
            }

            KeyCode::Char('q') => return Ok(true),

            KeyCode::Down => {
                let i = match app.state.selected() {
                    Some(i) => (i + 1) % app.profiles.len(),
                    None => 0,
                };
                app.state.select(Some(i));
            }

            KeyCode::Up => {
                let i = match app.state.selected() {
                    Some(i) => {
                        if i == 0 { app.profiles.len() - 1 } else { i - 1 }
                    }
                    None => 0,
                };
                app.state.select(Some(i));
            }
            _ => {}
        }
    }

    Ok(false)
}


fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(30),
            Constraint::Percentage(70)
        ])
        .split(f.size());


    // let items: Vec<ListItem> = app
    //     .profiles
    //     .iter()
    //     .map(|p| ListItem::new(p.name.clone()))
    //     .collect();


    // let active_sessions: HashSet<String> = tmux_status(socket)
    let active_sessions: HashSet<String> = dtach_status(&app.socket)
        .unwrap_or_default() // If error, assume no sessions
        .into_iter()
        .map(|s| s.name)
        .collect();
    
    // 2. Map profiles to ListItems with status indicator
    let items: Vec<ListItem> = app
        .profiles
        .iter()
        .map(|p| {
            let is_active = active_sessions.contains(&p.name);
            
            // Create a label like "Name [Active]" or just "Name"
            let label = if is_active {
                format!("● {}", p.name) // Dot indicates running
            } else {
                format!("○ {}", p.name) // Hollow circle indicates inactive
            };
            
            ListItem::new(label)
        })
        .collect();

    let list = List::new(items)
        .block(Block::default().title("Hosts").borders(Borders::ALL))
        .highlight_style(Style::default().bg(Color::Blue))
        .highlight_symbol(">>");





    // RIGHT Panel
    let selected = app.state.selected().unwrap_or(0);
    let p = &app.profiles[selected];
    let is_active = active_sessions.contains(&p.name);

    let detail = Paragraph::new(format!(
            "Name: {}\nIP: {}\nusername: {}\nPort: {}\nStatus: {}",
            p.name, p.ip, p.user, p.port, is_active
        ))
        .block(Block::default().title("Details").borders(Borders::ALL));

    f.render_stateful_widget(list, chunks[0], &mut app.state);
    f.render_widget(detail, chunks[1]);
}



fn tmux_status(socket: &str) -> Result<Vec<Sessions>, io::Error> {
    let output = Command::new("tmux")
        .arg("-S")
        .arg(socket)
        .arg("-L")
        .arg("mysession")
        .arg("list-sessions")
        .arg("-F")              // The format flag
        .arg("#{session_name}") // The specific variable for the name
        .output()?;             // .output() captures it so it doesn't print automatically

    let mut sessionsList = Vec::new();
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);

        for line in stdout.lines() {
            sessionsList.push(Sessions {
                name: line.to_string(),
            });
        }
    }

    Ok(sessionsList)
}


fn dtach_status(socket: &str) -> Result<Vec<Sessions>, io::Error> {
    let socket_dir = format!("/home/johansa/.dtach/{}", socket);
    let output = Command::new("ls")
        .arg(&socket_dir)
        .output()?;             // .output() captures it so it doesn't print automatically

    let mut sessionsList = Vec::new();
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);

        for line in stdout.lines() {
            sessionsList.push(Sessions {
                name: line.to_string(),
            });
        }
    }

    Ok(sessionsList)
}


fn dtach_reattach(profile: &Profile, socket: &str) -> io::Result<()> {
    let socket_path = format!("/home/johansa/.dtach/{}/{}", &socket, &profile.name);
    disable_raw_mode()?;
    execute!(stdout(), LeaveAlternateScreen)?;

    Command::new("dtach")
        .args([
            "-a", &socket_path
        ])
        .status()?;

    execute!(stdout(), EnterAlternateScreen)?;
    enable_raw_mode()?;

    Ok(())
}

fn run_expect(profile: &Profile, socket: &str, file_path: &str) -> io::Result<()> {
    let session = &profile.name;

    let ssh_cmd = format!(
        "source /home/johansa/Documents/ssh_script/py/.env/bin/activate && python /home/johansa/Documents/ssh_script/py/zmodem-ssh.py {} {} {}@{}",
        file_path,
        profile.port,
        profile.user,
        profile.ip
    );

    let socket_dir = format!("/home/johansa/.dtach/{}", socket);
    fs::create_dir_all(&socket_dir)?;

    let socket_path = format!("/home/johansa/.dtach/{}/{}", socket, profile.name);
    Command::new("dtach")
        .arg("-A")
        .arg(&socket_path)
        .arg("-z")
        .arg("bash")
        .arg("-lc")
        .arg(ssh_cmd)
        .status()?;

    if Path::new(&socket_dir).exists() {
        if fs::read_dir(&socket_dir)?.next().is_none() {
            fs::remove_dir(&socket_dir)?;
        }
    }
    Ok(())
}


fn cleanup_dtach(timeout_secs: u64) -> io::Result<()> {
    let base = "/home/johansa/.dtach";

    if !Path::new(base).exists() {
        return Ok(());
    }

    for entry in fs::read_dir(base)? {
        let dir = entry?.path();

        if !dir.is_dir() {
            continue;
        }

        for sock in fs::read_dir(&dir)? {
            let sock_path = sock?.path();

            if !sock_path.is_file() {
                continue;
            }

            let metadata = fs::metadata(&sock_path)?;
            let modified = metadata.modified()?;

            let age = SystemTime::now()
                .duration_since(modified)
                .unwrap_or(Duration::ZERO);

            // skip if session still fresh
            if age.as_secs() < timeout_secs {
                continue;
            }

            let sock_str = sock_path.to_string_lossy();

            // check active attachment
            let output = Command::new("lsof")
                .arg(&*sock_str)
                .output()?;

            // no attached clients
            if output.stdout.is_empty() {

                // kill dtach process
                let _ = Command::new("pkill")
                    .arg("-f")
                    .arg(&*sock_str)
                    .status();

                // remove stale socket
                let _ = fs::remove_file(&sock_path);
            }
        }

        // remove empty UUID directory
        if fs::read_dir(&dir)?.next().is_none() {
            let _ = fs::remove_dir(&dir);
        }
    }

    Ok(())
}

fn main() -> Result<(), io::Error> {

    let args: Vec<String> = env::args().collect();
    let file_path = args.get(1).map(|s| s.as_str()).unwrap_or("null");
    let profiles = list_profile(file_path)?;


    let socket = Uuid::new_v4().to_string();
    let mut app = App {
        profiles,
        state: ListState::default(),
        socket,
    };
    app.state.select(Some(0));

    println!("{}", &app.socket);
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;



    loop {
        cleanup_dtach(3600)?;
        terminal.draw(|f| ui(f, &mut app))?;

        if handle_input(&mut terminal, &mut app, file_path)? {
            break;
        }
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    Ok(())
}
