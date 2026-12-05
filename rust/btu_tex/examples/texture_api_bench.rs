use std::{env, fs, path::PathBuf, process::ExitCode, time::Instant};

use bethutil_tex::{format::Format, Texture, TextureError};

#[derive(Default)]
struct Phases {
    load: f64,
    operation: f64,
    save: f64,
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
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

fn run_operation(operation: &str, input: &[u8]) -> Result<(Vec<u8>, Phases), TextureError> {
    let mut phases = Phases::default();
    let started = Instant::now();
    let mut texture = Texture::from_bytes(input)?;
    phases.load = started.elapsed().as_secs_f64();

    let started = Instant::now();
    match operation {
        "roundtrip" => {}
        "decompress" => texture.decompress()?,
        "resize" => texture.resize((texture.width / 2).max(1), (texture.height / 2).max(1))?,
        "mipmaps" => texture.generate_mipmaps()?,
        "bc1" => texture.convert(Format::Bc1Unorm)?,
        "bc2" => texture.convert(Format::Bc2Unorm)?,
        "bc3" => texture.convert(Format::Bc3Unorm)?,
        "bc4" => texture.convert(Format::Bc4Unorm)?,
        "bc5" => texture.convert(Format::Bc5Unorm)?,
        "bc6" => texture.convert(Format::Bc6hUf16)?,
        "bc7" => texture.convert(Format::Bc7Unorm)?,
        _ => return Err(TextureError::BadInput),
    }
    phases.operation = started.elapsed().as_secs_f64();

    let started = Instant::now();
    let output = texture.to_bytes()?;
    phases.save = started.elapsed().as_secs_f64();
    Ok((output, phases))
}

#[cfg(unix)]
fn process_cpu_seconds() -> f64 {
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    let status = unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, time.as_mut_ptr()) };
    if status != 0 {
        return 0.0;
    }
    let time = unsafe { time.assume_init() };
    time.tv_sec as f64 + time.tv_nsec as f64 / 1_000_000_000.0
}

#[cfg(not(unix))]
fn process_cpu_seconds() -> f64 {
    0.0
}

fn run() -> Result<(), String> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() < 4 || args.len() > 5 {
        return Err(
            "usage: texture_api_bench <roundtrip|decompress|resize|mipmaps|bc1|bc2|bc3|bc4|bc5|bc6|bc7> <input.dds> <runs> <warmups> [output.dds]".to_owned(),
        );
    }
    let operation = args[0]
        .to_str()
        .ok_or_else(|| "operation is not valid UTF-8".to_owned())?;
    let input_path = PathBuf::from(&args[1]);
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
    let output_path = args.get(4).map(PathBuf::from);
    if runs == 0 {
        return Err("runs must be greater than zero".to_owned());
    }
    let input = fs::read(&input_path).map_err(|error| error.to_string())?;

    let mut wall_samples = Vec::with_capacity(runs);
    let mut cpu_samples = Vec::with_capacity(runs);
    let mut load_samples = Vec::with_capacity(runs);
    let mut operation_samples = Vec::with_capacity(runs);
    let mut save_samples = Vec::with_capacity(runs);
    let mut last_output = Vec::new();

    for iteration in 0..warmups + runs {
        let cpu_started = process_cpu_seconds();
        let started = Instant::now();
        let (output, phases) =
            run_operation(operation, &input).map_err(|error| error.to_string())?;
        let wall = started.elapsed().as_secs_f64();
        let cpu = process_cpu_seconds() - cpu_started;
        if iteration >= warmups {
            wall_samples.push(wall);
            cpu_samples.push(cpu);
            load_samples.push(phases.load);
            operation_samples.push(phases.operation);
            save_samples.push(phases.save);
        }
        last_output = output;
    }

    if let Some(path) = &output_path {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, &last_output).map_err(|error| error.to_string())?;
    }

    println!(
        "{{\"backend\":\"rust-default\",\"operation\":\"{operation}\",\"runs\":{runs},\"warmups\":{warmups},\"median_wall_seconds\":{},\"median_process_cpu_seconds\":{},\"wall_samples_seconds\":{},\"process_cpu_samples_seconds\":{},\"phase_median_seconds\":{{\"load\":{},\"operation\":{},\"save\":{}}},\"phase_samples_seconds\":{{\"load\":{},\"operation\":{},\"save\":{}}},\"output_bytes\":{}}}",
        median(&wall_samples),
        median(&cpu_samples),
        json_array(&wall_samples),
        json_array(&cpu_samples),
        median(&load_samples),
        median(&operation_samples),
        median(&save_samples),
        json_array(&load_samples),
        json_array(&operation_samples),
        json_array(&save_samples),
        last_output.len()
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
