use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use bethutil_tex::{
    compute_texture_steps,
    dimension::Dimension,
    format::dxgi_format_to_raw,
    formats::format_is_compressed,
    optimize::{OptimizationSteps, ResizeSpec, Settings},
    optimize_texture, Game, Texture, TextureError, TextureInfo,
};

#[derive(Clone, Copy)]
struct Sample {
    wall: f64,
    load: f64,
    optimize: f64,
    save: f64,
    steps: OptimizationSteps,
    input: TextureInfo,
    output: TextureInfo,
    decompression: bool,
    compression: bool,
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    }
}

fn sample_values(samples: &[Sample], field: fn(&Sample) -> f64) -> Vec<f64> {
    samples.iter().map(field).collect()
}

fn json_array(values: &[f64]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn run_once(input: &Path, output: &Path, settings: &Settings) -> Result<Sample, TextureError> {
    let wall_started = Instant::now();
    let started = Instant::now();
    let mut texture = Texture::load(input)?;
    let load = started.elapsed().as_secs_f64();
    let input_info = texture.info();

    let started = Instant::now();
    let path_bytes = input.to_string_lossy();
    let steps = compute_texture_steps(&texture, path_bytes.as_bytes(), settings)?;
    let has_transform = steps.resize.is_some() || steps.add_transparent_alpha || steps.mipmaps;
    let will_process = has_transform || input_info.format != steps.best_format;
    let decompression = will_process && format_is_compressed(input_info.format);
    optimize_texture(&mut texture, steps)?;
    let optimize = started.elapsed().as_secs_f64();
    let output_info = texture.info();
    let compression = will_process && format_is_compressed(output_info.format);

    let started = Instant::now();
    texture.save(output)?;
    let save = started.elapsed().as_secs_f64();

    Ok(Sample {
        wall: wall_started.elapsed().as_secs_f64(),
        load,
        optimize,
        save,
        steps,
        input: input_info,
        output: output_info,
        decompression,
        compression,
    })
}

fn bool_json(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn info_json(info: TextureInfo) -> String {
    format!(
        "{{\"width\":{},\"height\":{},\"mip_levels\":{},\"format\":{}}}",
        info.width,
        info.height,
        info.mip_levels,
        dxgi_format_to_raw(info.format)
    )
}

fn run() -> Result<(), String> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 4 && args.len() != 6 {
        return Err("usage: texture_optimize_bench <input.dds> <output.dds> <runs> <warmups> [resize_width resize_height]".to_owned());
    }
    let input = PathBuf::from(&args[0]);
    let output = PathBuf::from(&args[1]);
    let runs = args[2]
        .to_str()
        .ok_or_else(|| "run count is not valid UTF-8".to_owned())?
        .parse::<usize>()
        .map_err(|error| error.to_string())?;
    let warmups = args[3]
        .to_str()
        .ok_or_else(|| "warmup count is not valid UTF-8".to_owned())?
        .parse::<usize>()
        .map_err(|error| error.to_string())?;
    if runs == 0 {
        return Err("runs must be greater than zero".to_owned());
    }

    let mut settings = Settings::for_game(Game::Sse);
    if args.len() == 6 {
        let width = args[4]
            .to_str()
            .ok_or_else(|| "resize width is not valid UTF-8".to_owned())?
            .parse::<usize>()
            .map_err(|error| error.to_string())?;
        let height = args[5]
            .to_str()
            .ok_or_else(|| "resize height is not valid UTF-8".to_owned())?
            .parse::<usize>()
            .map_err(|error| error.to_string())?;
        if width == 0 || height == 0 {
            return Err("resize dimensions must be greater than zero".to_owned());
        }
        settings.resize = ResizeSpec::Target(Dimension {
            w: width,
            h: height,
        });
    }

    if let Some(parent) = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut samples = Vec::with_capacity(runs);
    let mut last = None;
    for iteration in 0..warmups + runs {
        let sample = run_once(&input, &output, &settings).map_err(|error| error.to_string())?;
        if iteration >= warmups {
            samples.push(sample);
        }
        last = Some(sample);
    }
    let last = last.expect("runs are nonzero");
    let wall = sample_values(&samples, |sample| sample.wall);
    let load = sample_values(&samples, |sample| sample.load);
    let optimize = sample_values(&samples, |sample| sample.optimize);
    let save = sample_values(&samples, |sample| sample.save);
    let resize = last.steps.resize.map_or_else(
        || "null".to_owned(),
        |dimension| format!("{{\"width\":{},\"height\":{}}}", dimension.w, dimension.h),
    );
    let output_bytes = fs::metadata(&output)
        .map_err(|error| error.to_string())?
        .len();

    println!(
        "{{\"backend\":\"rust-fast\",\"pipeline\":\"optimize-sse\",\"runs\":{runs},\"warmups\":{warmups},\"median_wall_seconds\":{},\"median_phase_seconds\":{{\"load\":{},\"compute_steps_and_optimize\":{},\"save\":{}}},\"input\":{},\"output\":{},\"effective_operations\":{{\"decompression\":{},\"resize\":{},\"mipmaps\":{},\"compression\":{}}},\"wall_samples_seconds\":{},\"phase_samples_seconds\":{{\"load\":{},\"compute_steps_and_optimize\":{},\"save\":{}}},\"optimization_steps\":{{\"resize\":{},\"add_transparent_alpha\":{},\"filter_alpha\":{},\"mipmaps\":{},\"best_format\":{},\"convert\":{}}},\"output_bytes\":{}}}",
        median(&wall),
        median(&load),
        median(&optimize),
        median(&save),
        info_json(last.input),
        info_json(last.output),
        bool_json(last.decompression),
        bool_json(last.steps.resize.is_some()),
        bool_json(last.steps.mipmaps),
        bool_json(last.compression),
        json_array(&wall),
        json_array(&load),
        json_array(&optimize),
        json_array(&save),
        resize,
        bool_json(last.steps.add_transparent_alpha),
        bool_json(last.steps.filter_alpha),
        bool_json(last.steps.mipmaps),
        dxgi_format_to_raw(last.steps.best_format),
        bool_json(last.steps.convert),
        output_bytes
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
