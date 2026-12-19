//! Everything the app reads from the input folder and writes to the output folder.
//!
//! The output file names (`TeamA.txt`, `Map.png`, `Timer.txt`, ...) are the contract with users'
//! OBS scenes: keep them byte-for-byte as the Java app wrote them. Nothing here touches the UI;
//! the app calls these functions from its I/O worker thread.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The four team slots the overlay files are named after.
pub const SLOTS: [char; 4] = ['A', 'B', 'C', 'D'];

/// Where the app reads its data and writes its overlay files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    pub input: PathBuf,
    pub output: PathBuf,
}

impl Paths {
    /// `~/Documents/GoICasterCompanion/{input,output}`, the Java app's defaults.
    pub fn defaults() -> Paths {
        let root = default_root();
        Paths { input: root.join("input"), output: root.join("output") }
    }
}

fn default_root() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Documents").join("GoICasterCompanion")
}

/// A team listed in `teams.txt`, with its logo from `team_logos/` if there is one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Team {
    pub name: String,
    pub short: String,
    pub logo: Option<PathBuf>,
}

/// A map listed in `maps.txt`, with whichever of its images exist in `map_images/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapEntry {
    pub name: String,
    pub image: Option<PathBuf>,
    pub spawn_image: Option<PathBuf>,
}

impl MapEntry {
    /// The image to show and copy: the spawn variant when asked for and present, else the plain one.
    pub fn image_for(&self, spawns: bool) -> Option<&Path> {
        if spawns && let Some(p) = &self.spawn_image {
            return Some(p);
        }
        self.image.as_deref()
    }
}

/// Creates the input and output folders, `map_images/`, `team_logos/`, and empty `maps.txt`,
/// `teams.txt` and `TimerLength.txt` when they are missing.
pub fn verify_content(p: &Paths) -> io::Result<()> {
    fs::create_dir_all(&p.output)?;
    fs::create_dir_all(p.input.join("map_images"))?;
    fs::create_dir_all(p.input.join("team_logos"))?;
    for name in ["maps.txt", "teams.txt", "TimerLength.txt"] {
        let path = p.input.join(name);
        if !path.exists() {
            fs::write(path, "")?;
        }
    }
    Ok(())
}

/// Parses `teams.txt` (`Full Name|ABBR` per line), sorted by name. Lines without a `|` are skipped.
pub fn read_teams(input: &Path) -> io::Result<Vec<Team>> {
    let text = fs::read_to_string(input.join("teams.txt"))?;
    let logos = list_files(&input.join("team_logos"));
    let mut teams: Vec<Team> = text
        .lines()
        .filter_map(|line| {
            let (name, short) = line.trim_end_matches('\r').split_once('|')?;
            if name.is_empty() {
                return None;
            }
            Some(Team { name: name.to_owned(), short: short.to_uppercase(), logo: find_by_stem(&logos, name) })
        })
        .collect();
    teams.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(teams)
}

/// Parses `maps.txt` (one name per line), sorted, with each map's images looked up.
pub fn read_maps(input: &Path) -> io::Result<Vec<MapEntry>> {
    let text = fs::read_to_string(input.join("maps.txt"))?;
    let dir = input.join("map_images");
    let existing = |name: String| {
        let path = dir.join(name);
        path.is_file().then_some(path)
    };
    let mut maps: Vec<MapEntry> = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .map(|name| MapEntry {
            name: name.to_owned(),
            image: existing(format!("{name}.png")),
            spawn_image: existing(format!("{name} Spawn.png")),
        })
        .collect();
    maps.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(maps)
}

fn list_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> =
        entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.path()).collect();
    files.sort();
    files
}

/// The file whose name before its first `.` matches `name`, ignoring case (as the Java app matched logos).
fn find_by_stem(files: &[PathBuf], name: &str) -> Option<PathBuf> {
    files
        .iter()
        .find(|p| {
            let file = p.file_name().and_then(|f| f.to_str()).unwrap_or("");
            file.split_once('.').is_some_and(|(stem, _)| stem.eq_ignore_ascii_case(name))
        })
        .cloned()
}

/// Characters the Java app refused in team names and slot letters, since they end up in file names.
fn is_legal(s: &str) -> bool {
    const ILLEGAL: [char; 16] = ['/', '\n', '\r', '\t', '\0', '\x0c', '`', '?', '*', '\\', '<', '>', '|', '"', ':', '.'];
    !s.contains(ILLEGAL)
}

/// The team name currently written to `Team<slot>.txt`, if any.
pub fn current_team(output: &Path, slot: char) -> Option<String> {
    let text = fs::read_to_string(output.join(format!("Team{slot}.txt"))).ok()?;
    text.lines().next().filter(|l| !l.is_empty()).map(str::to_owned)
}

/// Writes `Team<slot>.txt`, `TeamShort<slot>.txt` and `Team<slot>.png` for `team`.
///
/// Without a logo the old `Team<slot>.png` is deleted (the right name with no logo beats the right
/// name with the wrong logo) and an error is returned after the text files are written. Non-PNG
/// logos are converted to PNG on the way out; unlike the Java app, the original file is kept.
pub fn set_team(output: &Path, team: &Team, slot: char) -> Result<(), String> {
    if !is_legal(&team.name) || !is_legal(&team.short) {
        return Err(format!("'{}' has a character that can't be used in a file name", team.name));
    }
    let write = |name: String, text: &str| fs::write(output.join(&name), text).map_err(|e| format!("{name}: {e}"));
    write(format!("TeamShort{slot}.txt"), &team.short)?;
    write(format!("Team{slot}.txt"), &team.name)?;

    let png = output.join(format!("Team{slot}.png"));
    let Some(logo) = &team.logo else {
        remove_if_present(&png).map_err(|e| e.to_string())?;
        return Err(format!("No logo found for {}", team.name));
    };
    let is_png = logo.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let result = if is_png { copy_touched(logo, &png).map_err(|e| e.to_string()) } else { convert_to_png(logo, &png) };
    result.map_err(|e| {
        let _ = remove_if_present(&png);
        format!("Couldn't write the logo for {}: {e}", team.name)
    })
}

/// Empties `Team<slot>.txt` and `TeamShort<slot>.txt` and deletes `Team<slot>.png`.
pub fn clear_team(output: &Path, slot: char) -> io::Result<()> {
    fs::write(output.join(format!("TeamShort{slot}.txt")), "")?;
    fs::write(output.join(format!("Team{slot}.txt")), "")?;
    remove_if_present(&output.join(format!("Team{slot}.png")))
}

/// Copies the map's image to `Map.png` and writes its name to `Map.txt`.
pub fn set_map(output: &Path, map: &MapEntry, spawns: bool) -> Result<(), String> {
    let image = map.image_for(spawns).ok_or_else(|| format!("No image found for {}", map.name))?;
    copy_touched(image, &output.join("Map.png")).map_err(|e| format!("Map.png: {e}"))?;
    fs::write(output.join("Map.txt"), &map.name).map_err(|e| format!("Map.txt: {e}"))
}

/// Deletes `Map.png` and empties `Map.txt`.
pub fn clear_map(output: &Path) -> io::Result<()> {
    remove_if_present(&output.join("Map.png"))?;
    fs::write(output.join("Map.txt"), "")
}

pub fn write_tournament(output: &Path, name: &str, number: i64) -> io::Result<()> {
    fs::write(output.join("TournamentNumber.txt"), number.to_string())?;
    fs::write(output.join("TournamentName.txt"), name)
}

/// The tournament name and number last written, each `None` when missing or unreadable.
pub fn read_tournament(output: &Path) -> (Option<String>, Option<i64>) {
    let first_line = |name: &str| {
        fs::read_to_string(output.join(name)).ok().and_then(|t| t.lines().next().map(str::to_owned))
    };
    let name = first_line("TournamentName.txt");
    let number = first_line("TournamentNumber.txt").and_then(|n| n.trim().parse().ok());
    (name, number)
}

pub fn write_timer(output: &Path, text: &str) -> io::Result<()> {
    fs::write(output.join("Timer.txt"), text)
}

/// `M:SS` under ten minutes, `MM:SS` from there, as `Timer.txt` has always shown it.
pub fn format_mmss(total_secs: u32) -> String {
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    if minutes < 10 { format!("{minutes}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

/// Parses `M:SS` or `MM:SS` back to seconds.
pub fn parse_mmss(value: &str) -> Option<u32> {
    let (m, s) = value.trim().split_once(':')?;
    Some(m.parse::<u32>().ok()? * 60 + s.parse::<u32>().ok()?)
}

/// Compares dotted version numbers numerically (`1.10.0` > `1.9`); a missing part counts as 0.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| v.trim().split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (a, b) = (parts(a), parts(b));
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Copies `from` to `to` and stamps it with the current time, so OBS sees the change.
fn copy_touched(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    fs::File::options().write(true).open(to)?.set_modified(SystemTime::now())
}

fn convert_to_png(from: &Path, to: &Path) -> Result<(), String> {
    let img = image::open(from).map_err(|e| e.to_string())?;
    img.save_with_format(to, image::ImageFormat::Png).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
