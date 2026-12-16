use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use image::{DynamicImage, GrayImage, Luma, RgbImage};
use predicates::prelude::*;
use zip::write::SimpleFileOptions;

fn page(w: u32, h: u32) -> Vec<u8> {
    let mut img = GrayImage::from_pixel(w, h, Luma([255]));
    for y in h / 10..h - h / 10 {
        for x in w / 10..w - w / 10 {
            img.put_pixel(x, y, Luma([((x * 7 + y * 3) % 200) as u8]));
        }
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    buf.into_inner()
}

fn color_page() -> Vec<u8> {
    let img = RgbImage::from_fn(300, 400, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 80])
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img)
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .unwrap();
    buf.into_inner()
}

/// Volume with 3 portrait pages, 1 spread, 1 color page and a ComicInfo.xml.
fn make_cbz(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let opts = SimpleFileOptions::default();
    zip.start_file("ComicInfo.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0"?><ComicInfo><Series>Test Series</Series><Volume>7</Volume><Custom>x</Custom></ComicInfo>"#,
    )
    .unwrap();
    for (name, data) in [
        ("p10.png", page(400, 600)),
        ("p2.png", page(400, 600)),
        ("p1.png", page(400, 600)),
        ("p3.png", page(800, 600)),
        ("p11.jpg", color_page()),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(&data).unwrap();
    }
    zip.start_file("__MACOSX/._p1.png", opts).unwrap();
    zip.write_all(b"junk").unwrap();
    zip.finish().unwrap();
}

fn komaink(home: &Path) -> Command {
    let appdata = home.join("AppData").join("Roaming");
    let local_appdata = home.join("AppData").join("Local");
    std::fs::create_dir_all(&appdata).unwrap();
    std::fs::create_dir_all(&local_appdata).unwrap();

    let mut cmd = Command::cargo_bin("komaink").unwrap();
    cmd.env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("APPDATA", appdata)
        .env("LOCALAPPDATA", local_appdata)
        .env_remove("KOMAINK_LOG");
    cmd
}

fn entries(cbz: &Path) -> Vec<String> {
    let zip = zip::ZipArchive::new(File::open(cbz).unwrap()).unwrap();
    zip.file_names().map(String::from).collect()
}

fn read_entry(cbz: &Path, name: &str) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(File::open(cbz).unwrap()).unwrap();
    let mut out = Vec::new();
    zip.by_name(name).unwrap().read_to_end(&mut out).unwrap();
    out
}

fn report_data(report: &str) -> serde_json::Value {
    let data = report
        .split("<script id=\"report-data\" type=\"application/json\">")
        .nth(1)
        .unwrap()
        .split("</script>")
        .next()
        .unwrap();
    serde_json::from_str(data).unwrap()
}

fn report_link_path(html: &Path, url: &str) -> PathBuf {
    let mut decoded = Vec::new();
    let mut bytes = url.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let hex = [bytes.next().unwrap(), bytes.next().unwrap()];
            decoded.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
        } else {
            decoded.push(byte);
        }
    }
    html.parent()
        .unwrap()
        .join(String::from_utf8(decoded).unwrap())
}

fn report_image_path(html: &Path, cell: &str) -> PathBuf {
    let url = cell
        .split("<img alt=\"Stage image\" src=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    report_link_path(html, url)
}

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }
    fn p(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }
}

#[test]
fn benchmark_compares_grid_and_saves_selected_profile() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let config = env.p("selected.toml");
    let answers = format!("3\nmanga-test\n{}\n", config.display());
    komaink(env.dir.path())
        .args([
            "benchmark",
            "-p",
            "kobo-sage",
            "--width",
            "400",
            "--height",
            "600",
            "--pipeline",
            "levels",
            "--set",
            "levels.auto=false",
            "--vary",
            "levels.gamma=1.0,2.0",
            "--vary",
            "levels.contrast=0.0,0.5",
            "--crop",
            "50,70,100,100",
            "--columns",
            "2",
            "-o",
        ])
        .arg(env.p("comparison.png"))
        .arg(env.p("vol.cbz"))
        .write_stdin(answers)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "#4 levels.gamma=2.0; levels.contrast=0.5",
        ));

    let image = image::open(env.p("comparison.png")).unwrap().to_rgb8();
    assert_eq!(image.width(), 768);
    let tile_height = image.height() / 3;
    let original = image::load_from_memory(&page(400, 600)).unwrap().to_rgb8();
    assert_eq!(
        image.get_pixel(10, tile_height - 90),
        original.get_pixel(60, 80)
    );
    assert_eq!(
        image.get_pixel(10, tile_height - 90),
        image.get_pixel(394, tile_height - 90)
    );
    assert_ne!(
        image.get_pixel(10, tile_height - 90),
        image.get_pixel(394, tile_height * 2 - 90)
    );

    let config_text = std::fs::read_to_string(&config).unwrap();
    let parsed: toml::Value = toml::from_str(&config_text).unwrap();
    assert_eq!(parsed["defaults"]["profile"].as_str(), Some("manga-test"));
    let step = &parsed["profiles"]["manga-test"]["pipeline"]["step"][0];
    assert_eq!(step["gamma"].as_float(), Some(2.0));
    assert_eq!(step["contrast"].as_float(), Some(0.0));
    komaink(env.dir.path())
        .arg("--config")
        .arg(config)
        .args(["preview", "--page", "1", "-o"])
        .arg(env.p("selected.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success();
}

#[test]
fn benchmark_rejects_bad_variants_and_crops_without_output() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    for (vary, crop, error) in [
        ("levels.gamma=1.0,0.0", "0,0,50,50", "invalid combination"),
        (
            "levels.gamma=1.0",
            "390,590,50,50",
            "crop is outside the resized original page",
        ),
        ("levels.gamma=1.0,", "0,0,50,50", "empty value"),
    ] {
        komaink(env.dir.path())
            .args([
                "benchmark",
                "-p",
                "kobo-sage",
                "--width",
                "400",
                "--height",
                "600",
                "--pipeline",
                "levels",
                "--vary",
                vary,
                "--crop",
                crop,
                "-o",
            ])
            .arg(env.p("comparison.png"))
            .arg(env.p("vol.cbz"))
            .assert()
            .failure()
            .stderr(predicate::str::contains(error));
        assert!(!env.p("comparison.png").exists());
    }
}

#[test]
fn benchmark_without_crop_shows_full_pages_and_saves_profile() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let config = env.p("selected.toml");
    let answers = format!("1\nfull-page\n{}\n", config.display());
    komaink(env.dir.path())
        .args([
            "benchmark",
            "-p",
            "kobo-sage",
            "--width",
            "200",
            "--height",
            "200",
            "--format",
            "png",
            "--pipeline",
            "resize",
            "--set",
            "resize.filter=nearest",
            "--vary",
            "resize.mode=stretch,fit",
            "--columns",
            "2",
            "-o",
        ])
        .arg(env.p("comparison.png"))
        .arg(env.p("vol.cbz"))
        .write_stdin(answers)
        .assert()
        .success();

    let sheet = image::open(env.p("comparison.png")).unwrap().to_rgb8();
    assert_eq!(sheet.width(), 768);
    let header = sheet.height() / 2 - 200;
    let expected = image::load_from_memory(&page(400, 600))
        .unwrap()
        .resize_exact(200, 200, image::imageops::FilterType::Nearest)
        .thumbnail(133, 200)
        .to_rgb8();
    assert_eq!(expected.dimensions(), (133, 133));
    assert_eq!(
        sheet.get_pixel(450, header + 66),
        expected.get_pixel(66, 66)
    );
    assert_eq!(sheet.get_pixel(450, header + 150), &image::Rgb([255; 3]));
    let selected: toml::Value = toml::from_str(&std::fs::read_to_string(config).unwrap()).unwrap();
    assert_eq!(
        selected["profiles"]["full-page"]["pipeline"]["step"][0]["mode"].as_str(),
        Some("stretch")
    );
}

#[test]
fn benchmark_stages_without_crop_keeps_full_resolution_images_and_differences() {
    let env = Env::new();
    let input = env.p("input");
    std::fs::create_dir(&input).unwrap();
    GrayImage::from_pixel(1201, 1201, Luma([128]))
        .save(input.join("page.png"))
        .unwrap();
    let html = env.p("stages.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--pipeline",
            "levels",
            "--set",
            "levels.auto=false",
            "--vary",
            "levels.gamma=2",
            "-o",
        ])
        .arg(&html)
        .arg(&input)
        .assert()
        .success();
    let report = std::fs::read_to_string(&html).unwrap();
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 6);
    assert!(cells[0].contains("full page"));
    assert_eq!(
        image::image_dimensions(report_image_path(&html, cells[0])).unwrap(),
        (1201, 1201)
    );
    assert_eq!(
        image::image_dimensions(report_image_path(&html, cells[5])).unwrap(),
        (1201, 1201)
    );
    let heatmap = cells[5]
        .split("<img alt=\"Difference heatmap\" src=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        image::image_dimensions(report_link_path(&html, heatmap)).unwrap(),
        (1201, 1201)
    );
    assert!(report.contains("id=\"zoom\" type=\"range\" min=\"25\" max=\"1600\""));
}

#[test]
fn benchmark_stages_without_crop_handles_split_and_different_sizes() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("split.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--page",
            "3",
            "--part",
            "2",
            "--width",
            "200",
            "--height",
            "300",
            "--pipeline",
            "split,resize",
            "--vary",
            "resize.filter=nearest,triangle",
            "-o",
        ])
        .arg(&html)
        .arg(env.p("vol.cbz"))
        .assert()
        .success();
    let report = std::fs::read_to_string(&html).unwrap();
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 12);
    assert_eq!(
        image::image_dimensions(report_image_path(&html, cells[3])).unwrap(),
        (400, 600)
    );
    assert_eq!(
        image::image_dimensions(report_image_path(&html, cells[7])).unwrap(),
        (200, 300)
    );
    assert!(cells[7].contains("image dimensions/regions differ"));

    let missing = env.p("missing.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--width",
            "200",
            "--height",
            "300",
            "--page",
            "3",
            "--part",
            "2",
            "--pipeline",
            "split,resize",
            "--vary",
            "split.ratio=1.0",
            "-o",
        ])
        .arg(&missing)
        .arg(env.p("vol.cbz"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "baseline: split disabled (unavailable: part 2 does not exist)",
        ));
}

#[test]
fn benchmark_stages_tracks_variants_and_split_parts() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let sheet = env.p("stages.png");
    let html = env.p("stages.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "--page",
            "3",
            "--part",
            "2",
            "-p",
            "kobo-sage",
            "--width",
            "400",
            "--height",
            "600",
            "--pipeline",
            "split,levels,resize,sharpen",
            "--set",
            "levels.auto=false",
            "--vary",
            "levels.gamma=1.0,2.0",
            "--crop",
            "100,100,60,60",
            "--html",
        ])
        .arg(&html)
        .arg("-o")
        .arg(&sheet)
        .arg(env.p("vol.cbz"))
        .assert()
        .success()
        .stdout(predicate::str::contains("Result number").not());
    assert!(!sheet.exists());
    let report = std::fs::read_to_string(&html).unwrap();
    assert!(report.contains("Diff vs variant #1"));
    assert!(report.contains("Diff vs previous stage"));
    assert!(report.contains("gamma=2.0*"));
    assert!(report.contains("Mean luma difference:"));
    assert!(report.contains("full page"));
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 18);
    assert!(!report.contains("data:image/"));
    let image_at = |cell: &str| {
        image::open(report_image_path(&html, cell))
            .unwrap()
            .to_rgb8()
    };
    assert!(image_at(cells[0]) == image_at(cells[6]));
    assert!(image_at(cells[1]) == image_at(cells[7]));
    assert!(image_at(cells[8]) != image_at(cells[14]));
    assert!(image_at(cells[11]) != image_at(cells[17]));
    let source = image_at(cells[0]);
    assert_eq!((source.width(), source.height()), (800, 600));
}

#[test]
fn benchmark_stages_adds_disabled_baseline_and_enables_varied_step() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("stages.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--width",
            "400",
            "--height",
            "600",
            "--format",
            "webp",
            "--direction",
            "ltr",
            "--pipeline",
            "denoise,resize",
            "--no-step",
            "denoise",
            "--vary",
            "denoise.radius=1,2,3",
            "--crop",
            "40,60,80,80",
            "--html",
        ])
        .arg(&html)
        .arg("-o")
        .arg(env.p("stages.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success()
        .stdout(predicate::str::contains("#1 baseline: denoise disabled"))
        .stdout(predicate::str::contains("#4 denoise.radius=3"));
    let report = std::fs::read_to_string(&html).unwrap();
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 16);
    assert!(cells[1].contains("denoise (disabled)"));
    assert!(cells[5].contains("enabled=true*"));
    let pixels = |cell: &str| {
        image::open(report_image_path(&html, cell))
            .unwrap()
            .to_rgb8()
    };
    assert!(pixels(cells[1]) != pixels(cells[5]));
    let data = report_data(&report);
    let text = data["profiles"][0]
        .as_str()
        .unwrap()
        .replace(data["marker"].as_str().unwrap(), "baseline-profile");
    let config: toml::Value = toml::from_str(&text).unwrap();
    assert_eq!(
        config["profiles"]["baseline-profile"]["pipeline"]["step"][0]["enabled"].as_bool(),
        Some(false)
    );
    let selected = data["profiles"][2]
        .as_str()
        .unwrap()
        .replace(data["marker"].as_str().unwrap(), "selected-profile");
    let selected_config: toml::Value = toml::from_str(&selected).unwrap();
    assert_eq!(selected_config["defaults"]["format"].as_str(), Some("webp"));
    assert_eq!(
        selected_config["defaults"]["direction"].as_str(),
        Some("ltr")
    );
    assert_eq!(
        selected_config["profiles"]["selected-profile"]["pipeline"]["step"][0]["radius"]
            .as_integer(),
        Some(2)
    );
    let path = env.p("selected.toml");
    std::fs::write(&path, selected).unwrap();
    komaink(env.dir.path())
        .arg("--config")
        .arg(path)
        .args(["preview", "-o"])
        .arg(env.p("selected.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success();
    assert!(env.p("selected.webp").exists());
    assert!(!env.p("stages.png").exists());
}

#[test]
fn benchmark_stages_allows_missing_baseline_part() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("split.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--page",
            "3",
            "--part",
            "2",
            "--pipeline",
            "split,resize",
            "--vary",
            "split.ratio=1.0,1.1",
            "--crop",
            "0,0,40,40",
            "--html",
        ])
        .arg(&html)
        .arg("-o")
        .arg(env.p("split.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "baseline: split disabled (unavailable: part 2 does not exist)",
        ));
    let report = std::fs::read_to_string(html).unwrap();
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 12);
    assert!(cells[0].contains("baseline unavailable: part 2 does not exist"));
    assert!(!cells[0].contains("<img alt=\"Stage image\""));
    assert!(cells[4].contains("<img alt=\"Stage image\""));
}

#[test]
fn benchmark_stages_allows_baseline_crop_outside_unresized_image() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("resize.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--width",
            "800",
            "--height",
            "1200",
            "--pipeline",
            "resize",
            "--vary",
            "resize.filter=nearest,triangle",
            "--crop",
            "500,650,40,40",
            "--html",
        ])
        .arg(&html)
        .arg("-o")
        .arg(env.p("resize.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "baseline: resize disabled (unavailable: crop is outside the baseline output)",
        ));
    let report = std::fs::read_to_string(html).unwrap();
    let cells: Vec<&str> = report.split("<template id=").skip(1).collect();
    assert_eq!(cells.len(), 9);
    assert!(cells[0].contains("baseline unavailable: crop is outside the baseline output"));
    assert!(cells[3].contains("<img alt=\"Stage image\""));
}

#[test]
fn benchmark_stages_aligns_disabled_steps_and_checks_arguments() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("stages.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--pipeline",
            "levels,sharpen",
            "--vary",
            "levels.enabled=true,false",
            "--crop",
            "0,0,40,40",
            "--html",
        ])
        .arg(&html)
        .arg("-o")
        .arg(env.p("stages.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .success();
    let report = std::fs::read_to_string(html).unwrap();
    assert!(report.contains("levels (disabled)"));
    assert!(report.contains("enabled=true*"));
    assert_eq!(report.matches("<template id=").count(), 12);

    komaink(env.dir.path())
        .args([
            "benchmark",
            "--pipeline",
            "levels",
            "--vary",
            "levels.gamma=1.0",
            "--crop",
            "0,0,40,40",
            "--html",
        ])
        .arg(env.p("unused.html"))
        .arg("-o")
        .arg(env.p("unused.png"))
        .arg(env.p("vol.cbz"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("--stages"));
    assert!(!env.p("unused.png").exists());
}

#[test]
fn benchmark_stages_rejects_missing_part_and_crop_without_output() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let temp_dir = env.p("temp");
    std::fs::create_dir(&temp_dir).unwrap();
    for (part, crop, message) in [
        ("2", "0,0,40,40", "part 2 does not exist"),
        ("1", "390,590,40,40", "crop is outside"),
    ] {
        komaink(env.dir.path())
            .env("TMPDIR", &temp_dir)
            .args([
                "benchmark",
                "--stages",
                "-p",
                "kobo-sage",
                "--pipeline",
                "levels",
                "--vary",
                "levels.gamma=1.0",
                "--part",
                part,
                "--crop",
                crop,
                "--html",
            ])
            .arg(env.p("bad.html"))
            .arg("-o")
            .arg(env.p("bad.png"))
            .arg(env.p("vol.cbz"))
            .assert()
            .failure()
            .stderr(predicate::str::contains(message));
        assert!(!env.p("bad.png").exists());
        assert!(!env.p("bad.html").exists());
        assert!(std::fs::read_dir(&temp_dir).unwrap().next().is_none());
    }
}

#[test]
fn benchmark_stages_handles_more_than_100_million_source_pixels() {
    let env = Env::new();
    let input = env.p("input");
    std::fs::create_dir(&input).unwrap();
    GrayImage::from_pixel(2600, 2600, Luma([128]))
        .save(input.join("page.png"))
        .unwrap();
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--width",
            "100",
            "--height",
            "100",
            "--pipeline",
            "grayscale,grayscale,grayscale,grayscale,resize",
            "--vary",
            "grayscale.tolerance=1,2,3",
            "--crop",
            "0,0,20,20",
            "--html",
        ])
        .arg(env.p("stages.html"))
        .arg(input)
        .assert()
        .success()
        .stdout(predicate::str::contains("#4 grayscale.tolerance=3"));
    let report = std::fs::read_to_string(env.p("stages.html")).unwrap();
    assert_eq!(report.matches("<template id=").count(), 28);
    assert!(report.contains("2600x2600"));
    assert!(!env.p("stages.png").exists());
}

#[test]
fn benchmark_stages_uses_html_output_without_overwriting_files() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let input = env.p("vol.cbz");
    let html = env.p("report.html");
    let run = |output: &Path| {
        let mut cmd = komaink(env.dir.path());
        cmd.args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--pipeline",
            "levels",
            "--vary",
            "levels.gamma=1,2",
            "--crop",
            "0,0,20,20",
            "-o",
        ])
        .arg(output)
        .arg(&input);
        cmd
    };
    run(&html)
        .assert()
        .success()
        .stdout(predicate::str::contains("Result number").not());
    let report = std::fs::read_to_string(&html).unwrap();
    assert!(report.contains("id=\"reference-view\""));
    assert!(report.contains("id=\"analysis-view\""));
    assert!(report.contains("id=\"save-profile\""));
    assert_eq!(
        report_data(&report)["profiles"].as_array().unwrap().len(),
        3
    );
    run(&html)
        .assert()
        .failure()
        .stderr(predicate::str::contains("already exists"));
    assert_eq!(std::fs::read_to_string(&html).unwrap(), report);
    run(&env.p("wrong.png"))
        .assert()
        .failure()
        .stderr(predicate::str::contains(".html extension"));
    let old_png = env.p("old.png");
    std::fs::write(&old_png, b"existing file").unwrap();
    let legacy_html = env.p("legacy.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--pipeline",
            "levels",
            "--vary",
            "levels.gamma=1",
            "--crop",
            "0,0,20,20",
            "--html",
        ])
        .arg(&legacy_html)
        .arg("-o")
        .arg(&old_png)
        .arg(&input)
        .assert()
        .success()
        .stderr(predicate::str::contains("--output is ignored"));
    assert_eq!(std::fs::read(&old_png).unwrap(), b"existing file");
    assert!(legacy_html.exists());
}

#[test]
fn benchmark_report_uses_relative_image_files_after_moving() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    let html = env.p("report é # 100%.html");
    komaink(env.dir.path())
        .args([
            "benchmark",
            "--stages",
            "-p",
            "kobo-sage",
            "--pipeline",
            "levels",
            "--vary",
            "levels.gamma=1,2",
            "--crop",
            "0,0,40,40",
            "-o",
        ])
        .arg(&html)
        .arg(env.p("vol.cbz"))
        .assert()
        .success();
    let report = std::fs::read_to_string(&html).unwrap();
    assert!(!report.contains("data:image/"));
    assert!(report.contains("report%20%C3%A9%20%23%20100%25_assets-"));
    let urls: Vec<_> = report
        .split(" src=\"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    assert!(urls.len() > 3);
    for url in &urls {
        assert!(url.ends_with(".png"));
        assert!(image::open(report_link_path(&html, url)).is_ok());
    }
    let assets = report_link_path(&html, urls[0])
        .parent()
        .unwrap()
        .to_path_buf();
    let moved = env.p("moved");
    std::fs::create_dir(&moved).unwrap();
    let moved_html = moved.join(html.file_name().unwrap());
    std::fs::rename(&html, &moved_html).unwrap();
    std::fs::rename(&assets, moved.join(assets.file_name().unwrap())).unwrap();
    for url in &urls {
        assert!(report_link_path(&moved_html, url).is_file());
    }
}

#[test]
fn benchmark_crops_original_after_resize() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    komaink(env.dir.path())
        .args([
            "benchmark",
            "-p",
            "kobo-sage",
            "--width",
            "800",
            "--height",
            "1200",
            "--pipeline",
            "resize,levels",
            "--set",
            "resize.filter=nearest",
            "--set",
            "levels.auto=false",
            "--vary",
            "levels.gamma=1.0",
            "--crop",
            "500,100,50,50",
            "-o",
        ])
        .arg(env.p("comparison.png"))
        .arg(env.p("vol.cbz"))
        .write_stdin("0\n")
        .assert()
        .success();
    let comparison = image::open(env.p("comparison.png")).unwrap().to_rgb8();
    let original = image::load_from_memory(&page(400, 600))
        .unwrap()
        .resize_exact(800, 1200, image::imageops::FilterType::Nearest)
        .to_rgb8();
    assert_eq!(
        comparison.get_pixel(10, comparison.height() - 40),
        original.get_pixel(510, 110)
    );
    assert_eq!(
        comparison.get_pixel(10, comparison.height() - 40),
        comparison.get_pixel(394, comparison.height() - 40)
    );
}

#[test]
fn benchmark_resizes_original_without_resize_step() {
    let env = Env::new();
    make_cbz(&env.p("vol.cbz"));
    komaink(env.dir.path())
        .args([
            "benchmark",
            "-p",
            "kobo-sage",
            "--width",
            "200",
            "--height",
            "300",
            "--pipeline",
            "levels",
            "--vary",
            "levels.gamma=1.0",
            "--crop",
            "50,50,50,50",
            "-o",
        ])
        .arg(env.p("comparison.png"))
        .arg(env.p("vol.cbz"))
        .write_stdin("0\n")
        .assert()
        .success();
    let comparison = image::open(env.p("comparison.png")).unwrap().to_rgb8();
    let original = image::load_from_memory(&page(400, 600))
        .unwrap()
        .resize_exact(200, 300, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    assert_eq!(
        comparison.get_pixel(10, comparison.height() - 40),
        original.get_pixel(60, 60)
    );
}

#[test]
fn converts_single_cbz_with_metadata_and_koreader() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    komaink(env.dir.path())
        .args(["convert", "-p", "kobo-clara-bw", "--koreader", "-o"])
        .arg(env.p("out"))
        .arg(env.p("in/vol.cbz"))
        .assert()
        .success()
        .stderr(predicate::str::contains("1 converted"));

    let out = env.p("out/vol.cbz");
    let names = entries(&out);
    // ComicInfo first, 5 pages + 1 extra from the split spread, junk dropped
    assert_eq!(
        names,
        vec![
            "ComicInfo.xml",
            "000.png",
            "001.png",
            "002.png",
            "003.png",
            "004.png",
            "005.png"
        ]
    );
    let xml = String::from_utf8(read_entry(&out, "ComicInfo.xml")).unwrap();
    assert!(xml.contains("<Custom>x</Custom>"));
    assert!(xml.contains("<PageCount>6</PageCount>"));
    assert!(xml.contains("<Manga>YesAndRightToLeft</Manga>"));
    assert!(xml.contains("Type=\"FrontCover\""));

    // B/W profile: every page is gray, fits the screen and uses 16 levels
    for name in &names[1..] {
        let img = image::load_from_memory(&read_entry(&out, name)).unwrap();
        assert!(
            matches!(img, DynamicImage::ImageLuma8(_)),
            "{name} not gray"
        );
        assert!(img.width() <= 1072 && img.height() <= 1448);
        assert!(
            img.width() == 1072 || img.height() == 1448,
            "{name} not fitted"
        );
        assert!(img.to_luma8().pixels().all(|p| p.0[0] % 17 == 0));
    }
    let lua = std::fs::read_to_string(env.p("out/vol.sdr/metadata.cbz.lua")).unwrap();
    assert!(lua.contains("\"Test Series v7\""));
}

#[test]
fn second_run_is_skipped_unless_forced_or_options_change() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    let run = |extra: &[&str]| {
        komaink(env.dir.path())
            .args(["convert", "-p", "kobo-sage", "-o"])
            .arg(env.p("out"))
            .arg(env.p("in"))
            .args(extra)
            .assert()
            .success()
    };
    run(&[]).stderr(predicate::str::contains("1 converted"));
    run(&[]).stderr(predicate::str::contains("1 skipped"));
    run(&["--force"]).stderr(predicate::str::contains("1 converted"));
    run(&["--set", "sharpen.amount=1.0"]).stderr(predicate::str::contains("1 converted"));
}

#[test]
fn folder_structure_is_mirrored_and_naming_template_applies() {
    let env = Env::new();
    make_cbz(&env.p("lib/Series/a.cbz"));
    make_cbz(&env.p("lib/Other/b.cbz"));
    komaink(env.dir.path())
        .args([
            "convert",
            "-p",
            "tablet",
            "--volume",
            "9",
            "--naming",
            "{series} v{volume:03}",
            "-o",
        ])
        .arg(env.p("out"))
        .arg(env.p("lib"))
        .assert()
        .success();
    assert!(env.p("out/Series/Test Series v009.cbz").is_file());
    assert!(env.p("out/Other/Test Series v009.cbz").is_file());

    // A template with folders replaces the mirrored structure, so both volumes
    // collide: nothing must be written.
    komaink(env.dir.path())
        .args(["convert", "-p", "tablet", "--volume", "9"])
        .args(["--naming", "{series}/{series}[ v{volume:02}]", "-o"])
        .arg(env.p("out2"))
        .arg(env.p("lib"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("same file"));
    assert!(!env.p("out2").exists());
}

#[test]
fn color_profile_keeps_color_pages_as_jpeg() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    komaink(env.dir.path())
        .args([
            "convert",
            "-p",
            "kobo-libra-colour",
            "--direction",
            "ltr",
            "-o",
        ])
        .arg(env.p("out"))
        .arg(env.p("in/vol.cbz"))
        .assert()
        .success();
    let names = entries(&env.p("out/vol.cbz"));
    assert_eq!(names.iter().filter(|n| n.ends_with(".jpg")).count(), 1);
    let xml = String::from_utf8(read_entry(&env.p("out/vol.cbz"), "ComicInfo.xml")).unwrap();
    assert!(!xml.contains("YesAndRightToLeft"));
}

#[test]
fn dry_run_writes_nothing() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    komaink(env.dir.path())
        .args([
            "convert",
            "-n",
            "-p",
            "kobo-sage",
            "--step",
            "denoise:radius=2",
            "-o",
        ])
        .arg(env.p("out"))
        .arg(env.p("in"))
        .assert()
        .success()
        .stdout(
            predicate::str::contains("convert")
                .and(predicate::str::contains("denoise > grayscale")),
        )
        .stdout(predicate::str::contains("radius = 2"));
    assert!(!env.p("out").exists());
}

#[test]
fn image_folder_input_and_report() {
    let env = Env::new();
    std::fs::create_dir_all(env.p("vol1")).unwrap();
    std::fs::write(env.p("vol1/001.png"), page(400, 600)).unwrap();
    std::fs::write(env.p("vol1/002.png"), page(400, 600)).unwrap();
    komaink(env.dir.path())
        .args(["convert", "-p", "kindle-scribe", "--report"])
        .arg(env.p("report.json"))
        .arg("-o")
        .arg(env.p("out"))
        .arg(env.p("vol1"))
        .assert()
        .success();
    assert_eq!(entries(&env.p("out/vol1.cbz")).len(), 3);
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(env.p("report.json")).unwrap()).unwrap();
    assert_eq!(report["volumes"][0]["status"], "converted");
    assert_eq!(report["volumes"][0]["pages_out"], 2);
}

#[test]
fn converts_webp_input_to_webp_output() {
    let env = Env::new();
    std::fs::create_dir_all(env.p("vol")).unwrap();
    let mut input = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_fn(32, 48, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 5) as u8, 80])
    }))
    .write_to(&mut input, image::ImageFormat::WebP)
    .unwrap();
    std::fs::write(env.p("vol/001.webp"), input.into_inner()).unwrap();

    komaink(env.dir.path())
        .args(["convert", "-p", "tablet", "--format", "webp", "-o"])
        .arg(env.p("out"))
        .arg(env.p("vol"))
        .assert()
        .success();

    let output = env.p("out/vol.cbz");
    assert_eq!(entries(&output), vec!["ComicInfo.xml", "000.webp"]);
    assert!(image::load_from_memory(&read_entry(&output, "000.webp")).is_ok());
}

#[test]
fn preview_writes_split_halves() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    komaink(env.dir.path())
        .args(["preview", "-p", "kobo-sage", "--page", "3", "-o"])
        .arg(env.p("prev/page.png"))
        .arg(env.p("in/vol.cbz"))
        .assert()
        .success();
    assert!(env.p("prev/page.png").is_file());
    assert!(env.p("prev/page-2.png").is_file());
}

#[test]
fn user_profile_from_config_file() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    std::fs::write(
        env.p("cfg.toml"),
        "[defaults]\nprofile = \"tiny\"\n[profiles.tiny]\ninherits = \"kobo-sage\"\nwidth = 200\nheight = 300\n",
    )
    .unwrap();
    komaink(env.dir.path())
        .arg("--config")
        .arg(env.p("cfg.toml"))
        .args(["convert", "-o"])
        .arg(env.p("out"))
        .arg(env.p("in/vol.cbz"))
        .assert()
        .success();
    let img = image::load_from_memory(&read_entry(&env.p("out/vol.cbz"), "001.png")).unwrap();
    assert!(img.width() <= 200 && img.height() <= 300);
}

#[test]
fn helpful_errors() {
    let env = Env::new();
    make_cbz(&env.p("in/vol.cbz"));
    komaink(env.dir.path())
        .args(["convert", "-o", "out"])
        .arg(env.p("in/vol.cbz"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("no device profile selected"));
    komaink(env.dir.path())
        .args([
            "convert",
            "-p",
            "kobo-sage",
            "--step",
            "sharpen:sigmaa=2",
            "-o",
            "out",
        ])
        .arg(env.p("in/vol.cbz"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown parameter(s): sigmaa"));
    komaink(env.dir.path())
        .args(["convert", "-p", "nope", "-o", "out"])
        .arg(env.p("in/vol.cbz"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown profile 'nope'"));
}

#[test]
fn listing_commands() {
    let env = Env::new();
    komaink(env.dir.path())
        .args(["profiles", "list"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("kobo-libra-colour")
                .and(predicate::str::contains("remarkable-2")),
        );
    let out = komaink(env.dir.path())
        .args(["profiles", "show", "kindle-paperwhite-5"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("[profiles.kindle-paperwhite-5]")
                .and(predicate::str::contains(
                    "[[profiles.kindle-paperwhite-5.pipeline.step]]",
                ))
                .and(predicate::str::contains("width = 1236"))
                .and(predicate::str::contains("name = \"levels\"\ngamma = 1.8\n")),
        )
        .get_output()
        .stdout
        .clone();
    // The output is a valid configuration file.
    std::fs::write(env.p("shown.toml"), &out).unwrap();
    komaink(env.dir.path())
        .arg("--config")
        .arg(env.p("shown.toml"))
        .args(["profiles", "show", "kindle-paperwhite-5"])
        .assert()
        .success();
    komaink(env.dir.path())
        .args(["steps", "show", "autocrop"])
        .assert()
        .success()
        .stdout(predicate::str::contains("padding"));
    komaink(env.dir.path())
        .args(["config", "init"])
        .assert()
        .success();
    let config_path = komaink(env.dir.path())
        .args(["config", "path"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let config_path = String::from_utf8(config_path).unwrap();
    assert!(Path::new(config_path.trim()).is_file());
    komaink(env.dir.path())
        .args(["config", "init"])
        .assert()
        .failure();
}
