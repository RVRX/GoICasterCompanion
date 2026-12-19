use super::*;
use std::cmp::Ordering;

fn setup() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let p = Paths { input: dir.path().join("input"), output: dir.path().join("output") };
    verify_content(&p).unwrap();
    (dir, p)
}

/// A real 1x1 PNG, so conversion and copying see a valid image.
fn png_bytes() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(1, 1).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn verify_content_creates_folders_and_files() {
    let (_dir, p) = setup();
    for f in ["maps.txt", "teams.txt", "TimerLength.txt", "map_images", "team_logos"] {
        assert!(p.input.join(f).exists(), "{f}");
    }
    assert!(p.output.is_dir());
    // A second run leaves existing content alone.
    fs::write(p.input.join("teams.txt"), "X|Y").unwrap();
    verify_content(&p).unwrap();
    assert_eq!(fs::read_to_string(p.input.join("teams.txt")).unwrap(), "X|Y");
}

#[test]
fn reads_sorted_teams_with_logos_and_skips_bad_lines() {
    let (_dir, p) = setup();
    fs::write(p.input.join("teams.txt"), "The Pomelos|pom\r\n\nno separator\nCult of Phobos|COP\n").unwrap();
    fs::write(p.input.join("team_logos/cult of phobos.PNG"), png_bytes()).unwrap();
    let teams = read_teams(&p.input).unwrap();
    assert_eq!(teams.len(), 2);
    assert_eq!(teams[0].name, "Cult of Phobos");
    assert!(teams[0].logo.is_some());
    assert_eq!(teams[1].short, "POM");
    assert_eq!(teams[1].logo, None);
}

#[test]
fn reads_maps_with_spawn_variants() {
    let (_dir, p) = setup();
    fs::write(p.input.join("maps.txt"), "Water Hazard\n\nAshen Scuffle\n").unwrap();
    fs::write(p.input.join("map_images/Ashen Scuffle.png"), png_bytes()).unwrap();
    fs::write(p.input.join("map_images/Ashen Scuffle Spawn.png"), png_bytes()).unwrap();
    let maps = read_maps(&p.input).unwrap();
    assert_eq!(maps.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Ashen Scuffle", "Water Hazard"]);
    assert!(maps[0].image_for(true).unwrap().ends_with("Ashen Scuffle Spawn.png"));
    assert!(maps[0].image_for(false).unwrap().ends_with("Ashen Scuffle.png"));
    assert_eq!(maps[1].image_for(true), None);
}

#[test]
fn set_team_writes_all_three_files_and_clear_removes_them() {
    let (_dir, p) = setup();
    let logo = p.input.join("team_logos/Skyborne Rangers.png");
    fs::write(&logo, png_bytes()).unwrap();
    let team = Team { name: "Skyborne Rangers".into(), short: "SKBR".into(), logo: Some(logo) };
    set_team(&p.output, &team, 'B').unwrap();
    assert_eq!(fs::read_to_string(p.output.join("TeamB.txt")).unwrap(), "Skyborne Rangers");
    assert_eq!(fs::read_to_string(p.output.join("TeamShortB.txt")).unwrap(), "SKBR");
    assert!(p.output.join("TeamB.png").exists());
    assert_eq!(current_team(&p.output, 'B').as_deref(), Some("Skyborne Rangers"));

    clear_team(&p.output, 'B').unwrap();
    assert_eq!(fs::read_to_string(p.output.join("TeamB.txt")).unwrap(), "");
    assert!(!p.output.join("TeamB.png").exists());
    assert_eq!(current_team(&p.output, 'B'), None);
}

#[test]
fn set_team_without_logo_writes_text_and_drops_stale_logo() {
    let (_dir, p) = setup();
    fs::write(p.output.join("TeamA.png"), b"old").unwrap();
    let team = Team { name: "The Pomelos".into(), short: "POM".into(), logo: None };
    assert!(set_team(&p.output, &team, 'A').is_err());
    assert_eq!(fs::read_to_string(p.output.join("TeamA.txt")).unwrap(), "The Pomelos");
    assert!(!p.output.join("TeamA.png").exists());
}

#[test]
fn set_team_converts_other_formats_and_keeps_the_original() {
    let (_dir, p) = setup();
    let logo = p.input.join("team_logos/Moonshine Moth Mixup.bmp");
    image::RgbaImage::new(2, 2).save_with_format(&logo, image::ImageFormat::Bmp).unwrap();
    let team = Team { name: "Moonshine Moth Mixup".into(), short: "MMM".into(), logo: Some(logo.clone()) };
    set_team(&p.output, &team, 'C').unwrap();
    let out = image::open(p.output.join("TeamC.png")).unwrap();
    assert_eq!((out.width(), out.height()), (2, 2));
    assert!(logo.exists());
}

#[test]
fn set_team_refuses_file_name_characters() {
    let (_dir, p) = setup();
    let team = Team { name: "a/b".into(), short: "AB".into(), logo: None };
    assert!(set_team(&p.output, &team, 'A').is_err());
    assert!(!p.output.join("TeamA.txt").exists());
}

#[test]
fn map_files_round_trip() {
    let (_dir, p) = setup();
    let img = p.input.join("map_images/Duel at Dawn.png");
    fs::write(&img, png_bytes()).unwrap();
    let map = MapEntry { name: "Duel at Dawn".into(), image: Some(img), spawn_image: None };
    set_map(&p.output, &map, true).unwrap();
    assert_eq!(fs::read_to_string(p.output.join("Map.txt")).unwrap(), "Duel at Dawn");
    assert!(p.output.join("Map.png").exists());
    clear_map(&p.output).unwrap();
    assert!(!p.output.join("Map.png").exists());
    assert_eq!(fs::read_to_string(p.output.join("Map.txt")).unwrap(), "");
}

#[test]
fn tournament_round_trip() {
    let (_dir, p) = setup();
    assert_eq!(read_tournament(&p.output), (None, None));
    write_tournament(&p.output, "SCS", 42).unwrap();
    assert_eq!(read_tournament(&p.output), (Some("SCS".into()), Some(42)));
}

#[test]
fn minute_format_matches_the_java_app() {
    assert_eq!(format_mmss(200), "3:20");
    assert_eq!(format_mmss(59), "0:59");
    assert_eq!(format_mmss(60), "1:00");
    assert_eq!(format_mmss(2052), "34:12");
    assert_eq!(parse_mmss("01:00"), Some(60));
    assert_eq!(parse_mmss("3:20"), Some(200));
    assert_eq!(parse_mmss("GG"), None);
}

#[test]
fn versions_compare_numerically() {
    assert_eq!(compare_versions("1.10.0", "1.9.9"), Ordering::Greater);
    assert_eq!(compare_versions("1.1", "1.1.0"), Ordering::Equal);
    assert_eq!(compare_versions("1.0.9", "1.1.0"), Ordering::Less);
    assert_eq!(compare_versions("2.0.0\n", "1.1.0"), Ordering::Greater);
}
