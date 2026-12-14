//! Benchmarks: times the renderer under different settings and saves the
//! results as CSV files.

use crate::camera::Camera;
use crate::desert::{self, Detail};
use crate::film::Film;
use crate::polymesh::PolyMesh;
use crate::render::{render, render_tiles};
use crate::scene::Scene;
use std::fmt;
use std::io::Write;
use std::time::Instant;

/// Rays per pixel side. One ray per pixel is enough to compare speeds.
const SAMPLES_PER_SIDE: u32 = 1;

/// A measurement is not repeated again once its runs add up to this many
/// seconds. The original renderer can take many minutes for a single image.
const TIME_LIMIT: f64 = 60.0;

/// Colors closer than this count as the same when checking that every
/// configuration gives the same image. It is 1/40 of one step in a PNG.
///
/// Some rays land exactly on an edge shared by two triangles and hit both at
/// the same distance. Which one is kept depends on the order they are tested
/// in, and the two give colors that differ in the last few digits.
const COLOR_TOLERANCE: f32 = 1e-4;

/// Which of the two speedups to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Most triangles per BVH leaf, or `None` to test every triangle.
    pub max_leaf: Option<usize>,
    /// Threads sharing the tiles, or `None` for the original loop, which uses
    /// one thread and no tiles.
    pub threads: Option<usize>,
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.max_leaf {
            Some(n) => write!(f, "BVH with leaf size {n}, ")?,
            None => write!(f, "no BVH, ")?,
        }
        match self.threads {
            Some(n) => write!(f, "tiles on {n} thread{}", if n == 1 { "" } else { "s" }),
            None => write!(f, "no tiles"),
        }
    }
}

impl Config {
    /// Builds a BVH for each mesh, if this configuration uses one.
    pub fn prepare(&self, meshes: Vec<PolyMesh>) -> Vec<PolyMesh> {
        match self.max_leaf {
            Some(max_leaf) => meshes.into_iter().map(|m| m.with_bvh(max_leaf)).collect(),
            None => meshes,
        }
    }

    /// Renders an image and returns how many seconds it took. Starting up the
    /// threads is not included.
    pub fn render_timed(
        &self,
        scene: &Scene,
        camera: &Camera,
        film: &mut Film,
        samples_per_side: u32,
    ) -> Result<f64, String> {
        let Some(threads) = self.threads else {
            let start = Instant::now();
            render(scene, camera, film, samples_per_side);
            return Ok(start.elapsed().as_secs_f64());
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|e| format!("could not start {threads} threads: {e}"))?;
        let start = Instant::now();
        render_tiles(scene, camera, film, samples_per_side, &pool);
        Ok(start.elapsed().as_secs_f64())
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Sweep {
    /// BVH leaf size, on one thread.
    Leaf,
    /// Thread count, with the BVH.
    Threads,
    /// Each speedup off and on.
    Combos,
}

impl Sweep {
    fn name(self) -> &'static str {
        match self {
            Self::Leaf => "leaf",
            Self::Threads => "threads",
            Self::Combos => "combos",
        }
    }

    pub fn default_width(self) -> u32 {
        match self {
            Self::Leaf | Self::Threads => 1024,
            // Small, because without a BVH the 1m scene is extremely slow.
            Self::Combos => 256,
        }
    }

    fn configs(self, leaf: usize, threads: usize) -> Vec<Config> {
        let config = |max_leaf, threads| Config { max_leaf, threads };
        const STEPS: [usize; 6] = [1, 2, 4, 8, 16, 32];
        match self {
            Self::Leaf => STEPS.map(|n| config(Some(n), None)).to_vec(),
            Self::Threads => STEPS.map(|n| config(Some(leaf), Some(n))).to_vec(),
            // The fastest is first, so a mistake shows up before the long wait.
            Self::Combos => vec![
                config(Some(leaf), Some(threads)),
                config(Some(leaf), None),
                config(None, Some(threads)),
                config(None, None),
            ],
        }
    }
}

pub struct Settings {
    pub sweep: Sweep,
    pub sizes: Vec<Detail>,
    /// Names of scenes to skip the configurations without a BVH for.
    pub skip_linear: Vec<&'static str>,
    /// Leaf size and thread count for the parts not being swept.
    pub leaf: usize,
    pub threads: usize,
    pub width: u32,
    pub runs: usize,
    /// Folder for the CSV file.
    pub out: String,
}

/// Middle value, or the average of the middle two. Unlike the average of all
/// of them, it is not thrown off by one slow run.
fn median(times: &[f64]) -> f64 {
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    }
}

/// Runs a sweep and writes `<out>/<sweep>.csv`, one line per measurement.
pub fn run(settings: &Settings) -> Result<(), String> {
    let name = settings.sweep.name();
    let path = format!("{}/{name}.csv", settings.out);
    let write_error = |e: std::io::Error| format!("{path}: {e}");
    std::fs::create_dir_all(&settings.out).map_err(write_error)?;
    let mut file = std::fs::File::create(&path).map_err(write_error)?;
    writeln!(
        file,
        "scene,triangles,bvh,max_leaf,tiles,threads,width,height,samples_per_pixel,\
         bvh_nodes,build_ms,render_ms,fastest_ms,slowest_ms,runs,different_pixels,\
         computer_threads"
    )
    .map_err(write_error)?;

    let (width, height) = (settings.width, settings.width * 3 / 4);
    println!(
        "{name}: {width}x{height}, up to {} runs each",
        settings.runs
    );
    for detail in &settings.sizes {
        let meshes = desert::meshes(detail);
        let triangles: usize = meshes.iter().map(|m| m.triangles.len()).sum();
        // Every configuration has to produce the same image as the first one.
        let mut expected: Option<Film> = None;

        for config in settings.sweep.configs(settings.leaf, settings.threads) {
            if config.max_leaf.is_none() && settings.skip_linear.contains(&detail.name) {
                println!("  {:>4}  {config}: skipped", detail.name);
                continue;
            }
            // Build the BVH as many times as the image is rendered.
            let mut build_times = Vec::new();
            let mut prepared = Vec::new();
            for _ in 0..settings.runs {
                let copy = meshes.clone();
                let start = Instant::now();
                prepared = config.prepare(copy);
                build_times.push(start.elapsed().as_secs_f64());
            }
            let nodes: usize = prepared
                .iter()
                .filter_map(|m| m.bvh())
                .map(|bvh| bvh.node_count())
                .sum();
            let scene = desert::scene(prepared);

            let mut film = Film::new(width, height);
            let camera = desert::camera(film.aspect());
            let mut times = Vec::new();
            while times.len() < settings.runs && times.iter().sum::<f64>() < TIME_LIMIT {
                times.push(config.render_timed(&scene, &camera, &mut film, SAMPLES_PER_SIDE)?);
            }
            let different = match &expected {
                Some(expected) => film.different_pixels(expected, COLOR_TOLERANCE),
                None => 0,
            };
            expected.get_or_insert(film);

            let ms = |seconds: f64| format!("{:.3}", seconds * 1000.0);
            let uses_bvh = config.max_leaf.is_some();
            println!(
                "  {:>4}  {config}: {} ms{}",
                detail.name,
                ms(median(&times)),
                if different == 0 {
                    String::new()
                } else {
                    format!("  WARNING: {different} pixels are different")
                }
            );
            writeln!(
                file,
                "{},{triangles},{uses_bvh},{},{},{},{width},{height},{},{nodes},{},{},{},{},{},{different},{}",
                detail.name,
                config.max_leaf.map_or(String::new(), |n| n.to_string()),
                config.threads.is_some(),
                config.threads.unwrap_or(1),
                SAMPLES_PER_SIDE * SAMPLES_PER_SIDE,
                if uses_bvh { ms(median(&build_times)) } else { String::new() },
                ms(median(&times)),
                ms(times.iter().copied().fold(f64::INFINITY, f64::min)),
                ms(times.iter().copied().fold(0.0, f64::max)),
                times.len(),
                crate::all_threads(),
            )
            // Written line by line, so stopping early keeps what is done.
            .and_then(|()| file.flush())
            .map_err(write_error)?;
        }
    }
    println!("wrote {path}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_ignores_one_slow_run() {
        assert_eq!(median(&[2.0]), 2.0);
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[1.0, 100.0, 2.0, 3.0]), 2.5);
    }

    #[test]
    fn combos_cover_each_speedup_on_and_off() {
        let configs = Sweep::Combos.configs(4, 8);
        for bvh in [false, true] {
            for tiles in [false, true] {
                let matches =
                    |c: &&Config| c.max_leaf.is_some() == bvh && c.threads.is_some() == tiles;
                assert_eq!(configs.iter().filter(matches).count(), 1);
            }
        }
    }
}
