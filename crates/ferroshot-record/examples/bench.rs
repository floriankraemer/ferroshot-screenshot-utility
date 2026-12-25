//! Command-line benchmark of the Windows recorder. It records the screen, so run it on purpose.
//!
//! `bench [--seconds N] [--fps 30|60] [--monitor ID] [--effects on|off] [--layered]
//! [--audio ID]... [--output FILE] [--list]`

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    return windows_bench::main();
    #[cfg(not(windows))]
    {
        eprintln!("The recorder benchmark runs on Windows only.");
        std::process::ExitCode::FAILURE
    }
}

#[cfg(windows)]
mod windows_bench {
    use ferroshot_core::settings::recording::{AudioSource, EffectsMode};
    use ferroshot_record::{
        RecorderBackend, RecorderEvent, RecordingRequest, RecordingSettings, Summary, Target,
        default_backend,
    };
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::sync::mpsc::{self, Receiver};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    struct Options {
        seconds: u64,
        monitor: Option<u32>,
        list: bool,
        request: RecordingRequest,
    }

    pub fn main() -> ExitCode {
        // SAFETY: no other thread exists yet.
        unsafe { std::env::set_var("FERROSHOT_RECORD_STATS", "1") };
        match run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        }
    }

    fn run() -> Result<(), String> {
        let mut options = parse(std::env::args().skip(1))?;
        let recorder = default_backend();
        if options.list {
            return list(recorder.as_ref());
        }
        options.request.target = Target::Monitor(match options.monitor {
            Some(id) => id,
            None => primary_monitor()?,
        });
        record(recorder.as_ref(), options)
    }

    fn record(recorder: &dyn RecorderBackend, options: Options) -> Result<(), String> {
        let (events, received) = mpsc::channel();
        let recording = recorder
            .start(options.request, events)
            .map_err(|e| e.to_string())?;
        let (cpu, wall) = (process_time(), Instant::now());
        std::thread::sleep(Duration::from_secs(options.seconds));
        let (cpu, wall) = (process_time().saturating_sub(cpu), wall.elapsed());
        let summary = recording.stop().map_err(|e| e.to_string())?;
        report(&summary, &received, cpu, wall);
        Ok(())
    }

    fn report(summary: &Summary, events: &Receiver<RecorderEvent>, cpu: Duration, wall: Duration) {
        for event in events.try_iter() {
            println!("event: {event:?}");
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let percent = cpu.as_secs_f64() / wall.as_secs_f64() / cores as f64 * 100.0;
        println!("file: {}", summary.path.display());
        println!("length: {:.2} s", summary.duration.as_secs_f64());
        println!("frames: {}, dropped: {}", summary.frames, summary.dropped);
        println!("process CPU: {percent:.2} % of {cores} logical processors");
    }

    fn list(recorder: &dyn RecorderBackend) -> Result<(), String> {
        println!("{:?}", recorder.capabilities());
        for monitor in monitors()? {
            println!(
                "monitor {}: {} {:?}",
                monitor.id, monitor.name, monitor.rect
            );
        }
        for device in recorder.audio_devices().map_err(|e| e.to_string())? {
            println!("audio {:?} {}: {}", device.kind, device.id, device.name);
        }
        Ok(())
    }

    fn monitors() -> Result<Vec<ferroshot_core::geometry::Monitor>, String> {
        ferroshot_core::capture::default_backend()
            .monitors()
            .map_err(|e| e.to_string())
    }

    fn primary_monitor() -> Result<u32, String> {
        let monitors = monitors()?;
        let primary = monitors.iter().find(|m| m.primary).or(monitors.first());
        primary.map(|m| m.id).ok_or_else(|| "no monitor".into())
    }

    fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut options = Options {
            seconds: 10,
            monitor: None,
            list: false,
            request: RecordingRequest {
                target: Target::ActiveWindow,
                output: PathBuf::from("ferroshot-bench.mp4"),
                settings: RecordingSettings::default(),
                include_pointer: true,
            },
        };
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--list" => options.list = true,
                "--layered" => {
                    options.request.settings.effects_mode = EffectsMode::SeparateLayer;
                }
                _ => {
                    let value = args.next().ok_or(format!("{flag} needs a value"))?;
                    apply(&mut options, &flag, value)?;
                }
            }
        }
        Ok(options)
    }

    fn apply(options: &mut Options, flag: &str, value: String) -> Result<(), String> {
        let number = || value.parse::<u64>().map_err(|e| format!("{flag}: {e}"));
        let settings = &mut options.request.settings;
        match flag {
            "--seconds" => options.seconds = number()?,
            "--fps" => settings.fps = number()? as u32,
            "--monitor" => options.monitor = Some(number()? as u32),
            "--effects" => set_effects(settings, value == "on"),
            "--audio" => settings.audio.devices.push(AudioSource {
                id: value,
                volume: 100,
            }),
            "--output" => options.request.output = value.into(),
            _ => return Err(format!("unknown option {flag}")),
        }
        Ok(())
    }

    fn set_effects(settings: &mut RecordingSettings, on: bool) {
        settings.cursor.highlight = on;
        settings.cursor.click_animation = on;
        settings.cursor.click_sound = on;
        settings.keys.show = on;
    }

    /// Kernel plus user time of this process.
    fn process_time() -> Duration {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: the pseudo handle and four out values are valid.
        let read = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        if read.is_err() {
            return Duration::ZERO;
        }
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }
}
