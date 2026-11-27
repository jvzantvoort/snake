use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, ClearType},
};

const MIN_WIDTH: u16 = 10;
const MIN_HEIGHT: u16 = 8;
const START_TICK_MS: u64 = 150;
const MIN_TICK_MS: u64 = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pos {
    x: u16,
    y: u16,
}

#[derive(PartialEq, Eq)]
enum State {
    Running,
    Paused,
    GameOver,
}

struct Game {
    width: u16,
    height: u16,
    snake: VecDeque<Pos>, // front = head
    dir: Dir,
    queued: VecDeque<Dir>, // buffered turns so quick key presses aren't lost
    food: Pos,
    score: u32,
    best: u32,
    record: u32, // high score when this round started
    state: State,
}

impl Game {
    fn new(width: u16, height: u16, best: u32) -> Game {
        let cx = width / 2;
        let cy = height / 2;
        let snake: VecDeque<Pos> = (0..3).map(|i| Pos { x: cx - i, y: cy }).collect();
        let mut g = Game {
            width,
            height,
            snake,
            dir: Dir::Right,
            queued: VecDeque::new(),
            food: Pos { x: 0, y: 0 },
            score: 0,
            best,
            record: best,
            state: State::Running,
        };
        g.place_food();
        g
    }

    fn place_food(&mut self) {
        let free: Vec<Pos> = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| Pos { x, y }))
            .filter(|p| !self.snake.contains(p))
            .collect();
        if free.is_empty() {
            // Board is full: you win.
            self.state = State::GameOver;
            return;
        }
        self.food = free[rand::random_range(0..free.len())];
    }

    fn turn(&mut self, d: Dir) {
        let last = *self.queued.back().unwrap_or(&self.dir);
        if d != last && d != last.opposite() && self.queued.len() < 3 {
            self.queued.push_back(d);
        }
    }

    fn tick_ms(&self) -> u64 {
        START_TICK_MS
            .saturating_sub(self.score as u64 * 3)
            .max(MIN_TICK_MS)
    }

    fn step(&mut self) {
        if self.state != State::Running {
            return;
        }
        if let Some(d) = self.queued.pop_front() {
            self.dir = d;
        }
        let head = self.snake[0];
        let next = match self.dir {
            Dir::Up if head.y > 0 => Pos {
                x: head.x,
                y: head.y - 1,
            },
            Dir::Down if head.y + 1 < self.height => Pos {
                x: head.x,
                y: head.y + 1,
            },
            Dir::Left if head.x > 0 => Pos {
                x: head.x - 1,
                y: head.y,
            },
            Dir::Right if head.x + 1 < self.width => Pos {
                x: head.x + 1,
                y: head.y,
            },
            _ => return self.die(),
        };

        let eating = next == self.food;
        // The tail moves out of the way this tick unless we're growing.
        let body_len = if eating {
            self.snake.len()
        } else {
            self.snake.len() - 1
        };
        if self.snake.iter().take(body_len).any(|&p| p == next) {
            return self.die();
        }

        self.snake.push_front(next);
        if eating {
            self.score += 1;
            self.best = self.best.max(self.score);
            self.place_food();
        } else {
            self.snake.pop_back();
        }
    }

    /// Adapts the board to a new terminal size. Keeps the current game if the
    /// snake still fits, otherwise starts a fresh one.
    fn resize(&mut self, width: u16, height: u16) {
        let width = width.max(MIN_WIDTH);
        let height = height.max(MIN_HEIGHT);
        if self.snake.iter().any(|p| p.x >= width || p.y >= height) {
            *self = Game::new(width, height, self.best);
            return;
        }
        self.width = width;
        self.height = height;
        if self.food.x >= width || self.food.y >= height {
            self.place_food();
        }
        // Give the player a moment to see the new layout before moving on.
        if self.state == State::Running {
            self.state = State::Paused;
        }
    }

    fn die(&mut self) {
        self.state = State::GameOver;
    }
}

/// Where the high score is kept: `$SNAKE_HIGHSCORE_FILE` if set, otherwise
/// `snake/highscore` in the platform's data directory.
fn highscore_path() -> Option<PathBuf> {
    match std::env::var_os("SNAKE_HIGHSCORE_FILE") {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => dirs::data_dir().map(|d| d.join("snake").join("highscore")),
    }
}

/// Reads the saved high score; a missing or unreadable file counts as 0.
fn load_highscore(path: &Path) -> u32 {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Saves the high score, writing to a temporary file first so a crash can't
/// leave a half-written file behind.
fn save_highscore(path: &Path, score: u32) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format!("{score}\n"))?;
    fs::rename(&tmp, path)
}

/// Restores the terminal even if the game panics.
struct TerminalGuard;

impl TerminalGuard {
    fn new() -> io::Result<TerminalGuard> {
        terminal::enable_raw_mode()?;
        execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(TerminalGuard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            ResetColor,
            cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

fn board_size() -> io::Result<(u16, u16)> {
    let (cols, rows) = terminal::size()?;
    // Each cell is 2 columns wide; leave room for the border and status lines.
    let w = cols.saturating_sub(2) / 2;
    let h = rows.saturating_sub(4);
    Ok((w, h))
}

fn draw(out: &mut impl Write, g: &Game) -> io::Result<()> {
    queue!(out, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0))?;

    let inner = (g.width * 2) as usize;
    queue!(
        out,
        SetForegroundColor(Color::White),
        Print(format!("Score: {:<6} Best: {}", g.score, g.best)),
        cursor::MoveTo(0, 1),
        SetForegroundColor(Color::DarkGrey),
        Print(format!("┌{}┐", "─".repeat(inner))),
    )?;
    for y in 0..g.height {
        queue!(
            out,
            cursor::MoveTo(0, y + 2),
            Print("│"),
            cursor::MoveTo(g.width * 2 + 1, y + 2),
            Print("│"),
        )?;
    }
    queue!(
        out,
        cursor::MoveTo(0, g.height + 2),
        Print(format!("└{}┘", "─".repeat(inner))),
    )?;

    let cell = |p: Pos| cursor::MoveTo(p.x * 2 + 1, p.y + 2);

    queue!(
        out,
        cell(g.food),
        SetForegroundColor(Color::Red),
        Print("██")
    )?;
    for (i, &p) in g.snake.iter().enumerate() {
        let (color, glyph) = if i == 0 {
            (Color::Yellow, "██")
        } else {
            (Color::Green, "██")
        };
        queue!(out, cell(p), SetForegroundColor(color), Print(glyph))?;
    }

    let new_record = g.score > g.record;
    let (msg, color) = match g.state {
        State::Running => ("arrows/WASD: move  p: pause  q: quit", Color::Grey),
        State::Paused => ("PAUSED - press p to resume", Color::Grey),
        State::GameOver if new_record => ("NEW HIGH SCORE! - r: restart  q: quit", Color::Yellow),
        State::GameOver => ("GAME OVER - r: restart  q: quit", Color::Red),
    };
    queue!(
        out,
        cursor::MoveTo(0, g.height + 3),
        SetForegroundColor(color),
        Print(msg),
        ResetColor,
    )?;
    out.flush()
}

fn main() -> io::Result<()> {
    let (w, h) = board_size()?;
    if w < MIN_WIDTH || h < MIN_HEIGHT {
        eprintln!(
            "Terminal too small: need at least {}x{} characters.",
            MIN_WIDTH * 2 + 2,
            MIN_HEIGHT + 4
        );
        std::process::exit(1);
    }

    let path = highscore_path();
    let mut saved = path.as_deref().map(load_highscore).unwrap_or(0);
    let mut save_error = None;
    let mut game = Game::new(w, h, saved);
    let mut save = |best: u32| {
        if best > saved
            && let Some(path) = &path
        {
            match save_highscore(path, best) {
                Ok(()) => saved = best,
                Err(e) => save_error = Some(format!("{}: {e}", path.display())),
            }
        }
    };

    let guard = TerminalGuard::new()?;
    let mut out = io::stdout();
    let mut last_tick = Instant::now();

    loop {
        draw(&mut out, &game)?;

        let tick = Duration::from_millis(game.tick_ms());
        let timeout = tick.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            match event::read()? {
                Event::Resize(..) => {
                    let (w, h) = board_size()?;
                    game.resize(w, h);
                }
                Event::Key(KeyEvent {
                    code,
                    modifiers,
                    kind,
                    ..
                }) => {
                    if kind == KeyEventKind::Release {
                        continue;
                    }
                    match code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => break,
                        KeyCode::Up | KeyCode::Char('w') | KeyCode::Char('k') => game.turn(Dir::Up),
                        KeyCode::Down | KeyCode::Char('s') | KeyCode::Char('j') => {
                            game.turn(Dir::Down)
                        }
                        KeyCode::Left | KeyCode::Char('a') | KeyCode::Char('h') => {
                            game.turn(Dir::Left)
                        }
                        KeyCode::Right | KeyCode::Char('d') | KeyCode::Char('l') => {
                            game.turn(Dir::Right)
                        }
                        KeyCode::Char('p') | KeyCode::Char(' ') => {
                            game.state = match game.state {
                                State::Running => State::Paused,
                                State::Paused => State::Running,
                                State::GameOver => State::GameOver,
                            };
                        }
                        KeyCode::Char('r') if game.state == State::GameOver => {
                            let (w, h) = board_size()?;
                            let (w, h) = (w.max(MIN_WIDTH), h.max(MIN_HEIGHT));
                            game = Game::new(w, h, game.best);
                            last_tick = Instant::now();
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        if last_tick.elapsed() >= tick {
            game.step();
            last_tick = Instant::now();
            if game.state == State::GameOver {
                save(game.best);
            }
        }
    }
    // Also keep a record set in a round that was quit before it ended.
    save(game.best);
    drop(guard);
    if let Some(err) = save_error {
        eprintln!("warning: could not save high score to {err}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_and_grows() {
        let mut g = Game::new(20, 10, 0);
        let head = g.snake[0];
        g.food = Pos {
            x: head.x + 1,
            y: head.y,
        };
        g.step();
        assert_eq!(g.snake.len(), 4);
        assert_eq!(g.score, 1);
        g.step();
        assert_eq!(g.snake.len(), 4);
    }

    #[test]
    fn hits_wall() {
        let mut g = Game::new(10, 8, 0);
        g.food = Pos { x: 0, y: 0 };
        for _ in 0..10 {
            g.step();
        }
        assert!(g.state == State::GameOver);
    }

    #[test]
    fn cannot_reverse() {
        let mut g = Game::new(20, 10, 0);
        g.turn(Dir::Left);
        assert!(g.queued.is_empty());
    }

    #[test]
    fn can_follow_tail() {
        // A 4-long snake in a tight loop may move into the cell its tail is leaving.
        let mut g = Game::new(20, 10, 0);
        g.snake = VecDeque::from(vec![
            Pos { x: 5, y: 5 },
            Pos { x: 5, y: 6 },
            Pos { x: 6, y: 6 },
            Pos { x: 6, y: 5 },
        ]);
        g.dir = Dir::Up;
        g.food = Pos { x: 0, y: 0 };
        g.turn(Dir::Right);
        g.step();
        assert!(g.state == State::Running);
    }

    #[test]
    fn resize_keeps_or_restarts() {
        let mut g = Game::new(40, 20, 7);
        g.resize(60, 30);
        assert_eq!((g.width, g.height), (60, 30));
        assert_eq!(g.snake.len(), 3);
        // Shrinking below the snake's position starts a new game, keeping the best score.
        g.resize(10, 8);
        assert_eq!((g.width, g.height), (10, 8));
        assert!(g.snake.iter().all(|p| p.x < 10 && p.y < 8));
        assert_eq!(g.best, 7);
    }

    #[test]
    fn highscore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("snake-test-{}", std::process::id()));
        let path = dir.join("nested").join("highscore");
        assert_eq!(load_highscore(&path), 0);
        save_highscore(&path, 42).unwrap();
        assert_eq!(load_highscore(&path), 42);
        fs::write(&path, "garbage").unwrap();
        assert_eq!(load_highscore(&path), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
