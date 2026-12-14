mod bench;
mod bvh;
mod camera;
mod desert;
mod film;
mod heatmap;
mod light;
mod material;
mod models;
mod noise;
mod polymesh;
mod ray;
mod render;
mod scene;
mod shape;
mod transform;

// Parts of the course ray tracer that the desert scene does not use.
#[allow(dead_code)]
mod plane;
#[allow(dead_code)]
mod sphere;
#[allow(dead_code)]
mod texture;

use bench::{Config, Sweep};
use desert::Detail;
use film::Film;
use heatmap::Heatmap;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "\
Render an image:
  cargo run --release -- <1k|100k|1m> [options]
    --linear        test every triangle instead of using a BVH
    --single        one thread and no tiles
                    (both together are the original renderer)
    --leaf <n>      most triangles in a BVH leaf (default 4)
    --threads <n>   number of threads (default: all)
    --width <n>     image width in pixels, height is 3/4 of it (default 1024)
    --samples <n>   n x n rays per pixel, for smooth edges (default 1)

Make the images for the write-up:
  cargo run --release -- hero      1m triangles, 2048x1536, 4x4 rays per pixel
  cargo run --release -- heatmap   tests per pixel with and without the BVH
  cargo run --release -- cracks    a bug and its fix: gaps between triangles
    heatmap also takes --sizes, --leaf, --width and --out

Run benchmarks, saved as CSV files in the results folder:
  cargo run --release -- bench <leaf|threads|combos|all> [options]
    leaf            BVH leaf sizes 1 to 32, on one thread
    threads         1 to 32 threads, with the BVH
    combos          original, BVH only, threads only, and both
    --sizes <list>  scenes to use (default 1k,100k,1m)
    --skip-linear <list>
                    scenes to leave the versions without a BVH out for
    --runs <n>      times to repeat each measurement (default 5)
    --out <folder>  where to save the CSV files (default results)
    --leaf, --threads and --width as above, but the default width for combos
    is 256, because it includes the slow original renderer";

/// Settings from the command line. `None` means the default.
#[derive(Default)]
struct Options {
    linear: bool,
    single: bool,
    leaf: Option<usize>,
    threads: Option<usize>,
    width: Option<u32>,
    sizes: Option<Vec<Detail>>,
    skip_linear: Vec<Detail>,
    runs: Option<usize>,
    samples: Option<u32>,
    out: Option<String>,
}

fn find_size(name: &str) -> Result<Detail, String> {
    desert::LEVELS
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(name))
        .copied()
        .ok_or(format!("unknown scene size '{name}'"))
}

/// Finds several sizes separated by commas.
fn find_sizes(names: &str) -> Result<Vec<Detail>, String> {
    names.split(',').map(find_size).collect()
}

fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        let number = |text: String| match text.parse::<usize>() {
            Ok(n) if (1..=100_000).contains(&n) => Ok(n),
            _ => Err(format!("{arg} cannot be '{text}'")),
        };
        match arg.as_str() {
            "--linear" => options.linear = true,
            "--single" => options.single = true,
            "--leaf" => options.leaf = Some(number(value()?)?),
            "--threads" => options.threads = Some(number(value()?)?),
            // At least 2, so the height is not 0.
            "--width" => options.width = Some(number(value()?)?.max(2) as u32),
            "--runs" => options.runs = Some(number(value()?)?),
            "--samples" => options.samples = Some(number(value()?)?.min(64) as u32),
            "--out" => options.out = Some(value()?),
            "--sizes" => options.sizes = Some(find_sizes(&value()?)?),
            "--skip-linear" => options.skip_linear = find_sizes(&value()?)?,
            _ => return Err(format!("unknown option '{arg}'")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None | Some("help" | "--help" | "-h") => {
            println!("{USAGE}");
            Ok(())
        }
        Some("bench") => {
            let sweeps = match args.next().as_deref() {
                Some("leaf") => vec![Sweep::Leaf],
                Some("threads") => vec![Sweep::Threads],
                Some("combos") => vec![Sweep::Combos],
                Some("all") => vec![Sweep::Leaf, Sweep::Threads, Sweep::Combos],
                _ => return Err(format!("choose a benchmark\n\n{USAGE}")),
            };
            run_benchmarks(&sweeps, parse_options(args)?)
        }
        Some("hero") => hero(),
        Some("heatmap") => heatmaps(parse_options(args)?),
        Some("cracks") => cracks(),
        Some(size) => render_image(find_size(size)?, parse_options(args)?),
    }
}

/// Number of threads the computer can run at once.
fn all_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

const DEFAULT_LEAF: usize = 4;

fn render_image(detail: Detail, options: Options) -> Result<(), String> {
    let config = Config {
        max_leaf: (!options.linear).then_some(options.leaf.unwrap_or(DEFAULT_LEAF)),
        threads: (!options.single).then_some(options.threads.unwrap_or_else(all_threads)),
    };
    let meshes = desert::meshes(&detail);
    let triangles: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    println!("{triangles} triangles, {config}");

    let start = Instant::now();
    let scene = desert::scene(config.prepare(meshes));
    if config.max_leaf.is_some() {
        println!("built BVH in {:.4}s", start.elapsed().as_secs_f64());
    }
    let width = options.width.unwrap_or(1024);
    let mut film = Film::new(width, width * 3 / 4);
    let camera = desert::camera(film.aspect());
    let seconds = config.render_timed(&scene, &camera, &mut film, options.samples.unwrap_or(1))?;
    println!("rendered {}x{} in {seconds:.3}s", film.width, film.height);

    let method = if options.linear { "linear" } else { "bvh" };
    save_image(&film, &format!("desert_{}_{method}", detail.name))
}

/// Saves `images/<name>.png`.
fn save_image(film: &Film, name: &str) -> Result<(), String> {
    let file = format!("images/{name}.png");
    std::fs::create_dir_all("images").map_err(|e| format!("images: {e}"))?;
    film.save(&file)
        .map_err(|e| format!("failed to write {file}: {e}"))?;
    println!("wrote {file}");
    Ok(())
}

/// Both speedups, at their default settings.
fn fast_config() -> Config {
    Config {
        max_leaf: Some(DEFAULT_LEAF),
        threads: Some(all_threads()),
    }
}

/// The best picture: the most triangles, extra pixels and smooth edges.
fn hero() -> Result<(), String> {
    let config = fast_config();
    let scene = desert::scene(config.prepare(desert::meshes(&find_size("1m")?)));
    let mut film = Film::new(2048, 1536);
    let camera = desert::camera(film.aspect());
    let seconds = config.render_timed(&scene, &camera, &mut film, 4)?;
    println!("rendered 2048x1536 with 16 rays per pixel in {seconds:.2}s, {config}");
    save_image(&film, "hero")
}

/// Before and after the BVH: how many tests each pixel's camera ray needs.
fn heatmaps(options: Options) -> Result<(), String> {
    let max_leaf = options.leaf.unwrap_or(DEFAULT_LEAF);
    let width = options.width.unwrap_or(1024);
    let height = width * 3 / 4;
    let camera = desert::camera(width as f32 / height as f32);
    let mut csv = "scene,triangles,max_leaf,width,height,bvh_box_tests_average,\
                   bvh_triangle_tests_average,bvh_tests_highest\n"
        .to_string();
    for detail in options.sizes.unwrap_or(desert::LEVELS.to_vec()) {
        let meshes = desert::meshes(&detail);
        let total: usize = meshes.iter().map(|m| m.triangles.len()).sum();
        let meshes: Vec<_> = meshes.into_iter().map(|m| m.with_bvh(max_leaf)).collect();
        let before = Heatmap::without_bvh(total, width, height);
        let after = Heatmap::measure(&meshes, &camera, width, height);

        let name = detail.name;
        let (boxes, triangles) = after.average();
        let highest = after.highest();
        println!(
            "{name}: {total} triangle tests per ray without the BVH; with it, {boxes:.1} box \
             tests and {triangles:.1} triangle tests on average, {highest} in total at most"
        );
        csv += &format!(
            "{name},{total},{max_leaf},{width},{height},{boxes:.3},{triangles:.3},{highest}\n"
        );
        // The first two share one color scale so they can be compared.
        save_image(
            &before.log_film(total as u32),
            &format!("heatmap_{name}_linear"),
        )?;
        save_image(
            &after.log_film(total as u32),
            &format!("heatmap_{name}_bvh"),
        )?;
        save_image(
            &after.linear_film(highest),
            &format!("heatmap_{name}_bvh_detail"),
        )?;
    }
    let folder = options.out.unwrap_or("results".to_string());
    let path = format!("{folder}/heatmap.csv");
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&path, csv))
        .map_err(|e| format!("{path}: {e}"))?;
    println!("wrote {path}");
    Ok(())
}

/// Renders the 100k scene with and without the fix for rays slipping between
/// triangles, and lists the pixels that change.
fn cracks() -> Result<(), String> {
    let config = fast_config();
    let meshes = desert::meshes(&find_size("100k")?);
    let mut films = Vec::new();
    for (name, broken) in [("cracks_before", true), ("cracks_after", false)] {
        let mut meshes = meshes.clone();
        if broken {
            meshes = meshes.into_iter().map(|m| m.with_cracks()).collect();
        }
        let scene = desert::scene(config.prepare(meshes));
        let mut film = Film::new(1024, 768);
        let camera = desert::camera(film.aspect());
        config.render_timed(&scene, &camera, &mut film, 1)?;
        save_image(&film, name)?;
        films.push(film);
    }
    for y in 0..768 {
        for x in 0..1024 {
            let (before, after) = (films[0].get_pixel(x, y), films[1].get_pixel(x, y));
            if !before.abs_diff_eq(after, 0.02) {
                println!("pixel ({x}, {y}) was wrong");
            }
        }
    }
    Ok(())
}

fn run_benchmarks(sweeps: &[Sweep], options: Options) -> Result<(), String> {
    if options.linear || options.single {
        return Err("--linear and --single are only for rendering an image".to_string());
    }
    for sweep in sweeps {
        bench::run(&bench::Settings {
            sweep: *sweep,
            sizes: options.sizes.clone().unwrap_or(desert::LEVELS.to_vec()),
            skip_linear: options.skip_linear.iter().map(|d| d.name).collect(),
            leaf: options.leaf.unwrap_or(DEFAULT_LEAF),
            threads: options.threads.unwrap_or_else(all_threads),
            width: options.width.unwrap_or(sweep.default_width()),
            runs: options.runs.unwrap_or(5),
            out: options.out.clone().unwrap_or("results".to_string()),
        })?;
    }
    Ok(())
}
