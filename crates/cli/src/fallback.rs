// SPDX-License-Identifier: GPL-3.0-only
use crate::bench::cancellation::ConsoleGuard;
use serde_json::{Value, json};
use std::{
    error::Error,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// Only the documented, signed iCUE desktop executable in this Windows session is
// considered. Windows services and other controller processes are left alone.
const ICUE: &str = r#"
$ErrorActionPreference='Stop'
$path=Join-Path $env:ProgramFiles 'Corsair\Corsair iCUE5 Software\iCUE.exe'
$session=(Get-Process -Id $PID).SessionId
$controllers=@(Get-Process -Name iCUE -ErrorAction SilentlyContinue | Where-Object {$_.SessionId -eq $session -and $_.Path -eq $path})
$signature=Get-AuthenticodeSignature -LiteralPath $path
if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Corsair'){throw 'iCUE executable signature could not be verified'}
switch ($env:OP_FALLBACK_ACTION) {
  'verify' { if($controllers.Count -ne 1){throw ('Expected one signed iCUE process in this Windows session; found ' + $controllers.Count)} }
  'close'  { if($controllers.Count -ne 1 -or !$controllers[0].CloseMainWindow() -or !$controllers[0].WaitForExit(2500)){throw 'iCUE did not exit normally; no process was forced closed'} }
  'exited' { if($controllers.Count -ne 0){throw 'iCUE still running'} }
  'restore' { if(!$controllers.Count){Start-Process -FilePath $path -WindowStyle Hidden} }
  'running' { if($controllers.Count -ne 1){throw 'iCUE is not yet present in the original Windows session'} }
  default { throw 'Unsupported iCUE operation' }
}
"#;

const READ_CSV: &str = r#"
$ErrorActionPreference='Stop'
Add-Type -AssemblyName Microsoft.VisualBasic
$header=Get-Content -LiteralPath $env:OP_FALLBACK_CSV -TotalCount 1
$tail=@(Get-Content -LiteralPath $env:OP_FALLBACK_CSV -Tail 4 | Where-Object {$_ -and $_ -ne $header})
function Parse-Line($line, $delimiter) {
    $reader=[IO.StringReader]::new([string]$line)
    $parser=[Microsoft.VisualBasic.FileIO.TextFieldParser]::new($reader)
    try {$parser.SetDelimiters([string]$delimiter); ,$parser.ReadFields()} finally {$parser.Dispose()}
}
$delimiter=','
$names=Parse-Line $header $delimiter
if($names.Count -lt 3) {
    $delimiter=(Get-Culture).TextInfo.ListSeparator
    $names=Parse-Line $header $delimiter
}
$cpu=@(for($i=0;$i -lt $names.Count;$i++){if($names[$i] -match '^CPU \(Tctl/Tdie\)'){$i}})
$date=[Array]::IndexOf($names,'Date')
$clock=[Array]::IndexOf($names,'Time')
if($cpu.Count -ne 1 -or $date -lt 0 -or $clock -lt 0){throw 'CSV needs Date, Time and a unique CPU (Tctl/Tdie) column'}
$row=$null
for($i=$tail.Count-1;$i -ge 0;$i--){
    try {$candidate=Parse-Line $tail[$i] $delimiter} catch {continue}
    # HWiNFO may be appending the latest line while we read.
    if($candidate.Count -eq $names.Count){$row=$candidate;break}
}
$time=[DateTimeOffset]::MinValue
$value=[double]::NaN
if(!$row){throw 'No complete CPU sample could be read from the CSV'}
$stamp="$($row[$date]) $($row[$clock])"
$parsed=[DateTimeOffset]::TryParse($stamp,[ref]$time) -or [DateTimeOffset]::TryParseExact($stamp,[string[]]@('d.M.yyyy H:m:s.FFF','d.M.yyyy H:m:s'),[Globalization.CultureInfo]::InvariantCulture,[Globalization.DateTimeStyles]::AssumeLocal,[ref]$time)
if(!$parsed -or ![double]::TryParse([string]$row[$cpu[0]],[ref]$value)){throw 'No complete CPU sample could be read from the CSV'}
$age=([DateTimeOffset]::Now-$time).TotalMilliseconds
if($age -lt 0 -or $age -gt 5000 -or !($value -ge 0 -and $value -le 110)){throw 'Independent CSV sample is stale or invalid'}
$pump=@(for($i=0;$i -lt $names.Count;$i++){if($names[$i] -eq 'AIO Pump [RPM]'){$i}})
$rpm=0
$rpmValue=$null
if($pump.Count -eq 1 -and [int]::TryParse([string]$row[$pump[0]],[ref]$rpm) -and $rpm -ge 0){$rpmValue=$rpm}
@{source='HWiNFO CPU CSV'; celsius=$value; motherboard_aio_pump_rpm=$rpmValue; sample_tick_ms=$time.ToUnixTimeMilliseconds(); age_ms=[long]$age} | ConvertTo-Json -Compress
"#;

fn powershell(script: &str) -> io::Result<Command> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| io::Error::other("Windows directory missing"))?;
    let mut process =
        Command::new(PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    process
        .creation_flags(0x0800_0000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script]);
    Ok(process)
}

fn output(mut command: Command) -> io::Result<Vec<u8>> {
    let result = command.output()?;
    if !result.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        ));
    }
    Ok(result.stdout)
}

fn icue(action: &str) -> io::Result<()> {
    let mut command = powershell(ICUE)?;
    command.env("OP_FALLBACK_ACTION", action);
    output(command)?;
    Ok(())
}

fn sample(csv: Option<&Path>) -> Result<Value, Box<dyn Error>> {
    if let Some(csv) = csv {
        let mut command = powershell(READ_CSV)?;
        command.env("OP_FALLBACK_CSV", csv);
        return Ok(serde_json::from_slice(&output(command)?)?);
    }
    let reading = openperipheral_windows::sensors::cpu_temperature().map_err(|error| {
        io::Error::other(format!(
            "Independent OpenLinkHub Sensors feed unavailable: {error}"
        ))
    })?;
    Ok(
        json!({"source":"OpenLinkHub Sensors", "celsius":reading.celsius,
        "sample_tick_ms":reading.sample_tick_ms, "age_ms":reading.age_ms}),
    )
}

fn default_hwinfo_log() -> Option<PathBuf> {
    let command = powershell("[Environment]::GetFolderPath('MyDocuments')").ok()?;
    let output = String::from_utf8(output(command).ok()?).ok()?;
    let documents = output.trim();
    if documents.is_empty() {
        return None;
    }
    let path = PathBuf::from(documents).join("OpenPeripheral-HWiNFO.csv");
    path.is_file().then_some(path)
}

fn record(directory: &Path, stage: &str, data: Value) -> io::Result<()> {
    let mut log = OpenOptions::new()
        .append(true)
        .create(true)
        .open(directory.join("samples.jsonl"))?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    writeln!(
        log,
        "{}",
        json!({"unix_s":time, "stage":stage, "data":data})
    )
}

fn cached_profiles() -> Value {
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    let mut count = 0;
    let mut titan = false;
    let mut rx = false;
    if let Some(files) =
        base.and_then(|base| fs::read_dir(base.join(r"Corsair\CUE5\hw_profiles")).ok())
    {
        for entry in files.flatten() {
            if entry
                .path()
                .extension()
                .is_some_and(|ext| ext == "cueprofiledata")
                && let Ok(text) = fs::read_to_string(entry.path())
            {
                count += 1;
                titan |= text.contains("<type>LinkTitanRgb</type>") && text.contains("<pumpMode>");
                rx |= text.contains("<type>LinkRxRgb</type>") && text.contains("<fanMode>");
            }
        }
    }
    json!({"cache_profiles":count,"titan_cooling_fields":titan,"rx_cooling_fields":rx,
        "hardware_persistence_verified":false})
}

pub fn run(args: &[OsString]) -> Result<(), Box<dyn Error>> {
    if let [operation, directory] = args
        && operation == "watchdog"
    {
        let directory = Path::new(directory);
        fs::write(directory.join("watchdog.ready"), b"armed")?;
        let wait_until = Instant::now() + Duration::from_secs(80);
        loop {
            if directory.join("watchdog.done").is_file() {
                return Ok(());
            }
            if icue("exited").is_ok() {
                break;
            }
            if Instant::now() >= wait_until {
                return Ok(());
            }
            sleep(Duration::from_millis(250));
        }
        sleep(Duration::from_secs(15));
        if directory.join("watchdog.done").is_file() {
            return Ok(());
        }
        let outcome = icue("restore");
        record(
            directory,
            "watchdog",
            json!(outcome.as_ref().err().map(ToString::to_string)),
        )?;
        return Ok(outcome?);
    }
    let (csv, limits) = match args {
        [operation] if operation == "check" => (None, None),
        [operation, path] if operation == "check" => (Some(Path::new(path)), None),
        [operation, ceiling, rise, confirmation, rest @ ..]
            if matches!(
                operation.to_str(),
                Some(
                    "approved"
                        | "firmware-approved"
                        | "telemetry-approved"
                        | "mode-probe-approved"
                        | "mode-telemetry-approved"
                )
            ) && confirmation == "owner-approved-supervised-cooling-check"
                && rest.len() <= 1 =>
        {
            let ceiling: f64 = ceiling.to_string_lossy().parse()?;
            let rise: f64 = rise.to_string_lossy().parse()?;
            if !(0.0..=110.0).contains(&ceiling)
                || !(0.0..=110.0).contains(&rise)
                || ceiling == 0.0
                || rise == 0.0
            {
                return Err(io::Error::other("Supply agreed positive thermal limits").into());
            }
            let diagnostic = operation.to_str().filter(|&action| action != "approved");
            if std::env::var_os("GITHUB_ACTIONS").is_some()
                || (diagnostic.is_some() && !cfg!(feature = "link-diagnostic"))
            {
                return Err(io::Error::other(
                    "The supervised LINK diagnostic requires a native opt-in build",
                )
                .into());
            }
            (
                rest.first().map(Path::new),
                Some((ceiling, rise, diagnostic)),
            )
        }
        _ => return Err(io::Error::other("Use link fallback check [sensor.csv]").into()),
    };
    let directory = PathBuf::from(
        std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("Local AppData missing"))?,
    )
    .join("OpenPeripheral")
    .join("Diagnostics")
    .join(format!(
        "link-fallback-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis()
    ));
    fs::create_dir_all(&directory)?;
    println!("Local diagnostic: {}", directory.display());
    record(&directory, "icue_cache_advisory", cached_profiles())?;
    let discovered_csv = csv.is_none().then(default_hwinfo_log).flatten();
    let result = observe(&directory, csv.or(discovered_csv.as_deref()), limits);
    if let Err(error) = &result {
        record(&directory, "stopped", json!(error.to_string()))?;
    }
    result
}

fn observe(
    directory: &Path,
    csv: Option<&Path>,
    limits: Option<(f64, f64, Option<&str>)>,
) -> Result<(), Box<dyn Error>> {
    let first = sample(csv)?;
    record(directory, "baseline", first.clone())?;
    sleep(Duration::from_secs(3));
    let next = sample(csv)?;
    record(directory, "baseline", next.clone())?;
    if next["sample_tick_ms"].as_u64() <= first["sample_tick_ms"].as_u64() {
        return Err(io::Error::other("Independent readings are not updating").into());
    }
    let Some((ceiling, rise, diagnostic)) = limits else {
        println!("Independent CPU updates verified. iCUE was left running.");
        return Ok(());
    };
    icue("verify")?;
    let console = ConsoleGuard::install()?;
    let check_cancel = || {
        if console.signal().load(Ordering::Acquire) {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Owner cancelled the supervised run",
            ))
        } else {
            Ok(())
        }
    };
    {
        use std::os::windows::process::CommandExt;
        Command::new(std::env::current_exe()?)
            .creation_flags(0x0800_0000)
            .args(["link", "fallback", "watchdog"])
            .arg(directory)
            .spawn()?;
    }
    let ready = Instant::now() + Duration::from_secs(3);
    while !directory.join("watchdog.ready").is_file() {
        if Instant::now() >= ready {
            return Err(io::Error::other("Independent iCUE restore watchdog did not arm").into());
        }
        sleep(Duration::from_millis(100));
    }
    let before = sample(csv)?;
    let baseline = before["celsius"]
        .as_f64()
        .ok_or_else(|| io::Error::other("Missing CPU value"))?;
    if baseline >= ceiling {
        return Err(io::Error::other("Baseline already exceeds the agreed limit").into());
    }
    let pump_floor = if csv.is_some() {
        let baseline_pump = before["motherboard_aio_pump_rpm"]
            .as_u64()
            .filter(|&rpm| rpm > 0)
            .ok_or_else(|| io::Error::other("The independent AIO pump tach is unavailable"))?;
        let floor = baseline_pump * 80 / 100;
        record(directory, "pump_abort_floor_rpm", json!(floor))?;
        Some(floor)
    } else {
        None
    };
    let check_pump = |sample: &Value| {
        if let Some(floor) = pump_floor
            && sample["motherboard_aio_pump_rpm"]
                .as_u64()
                .is_none_or(|rpm| rpm <= floor)
        {
            return Err(io::Error::other(
                "Independent AIO pump tach fell 20% or became unavailable",
            ));
        }
        Ok(())
    };
    let observation = (|| -> Result<(), Box<dyn Error>> {
        check_cancel()?;
        {
            record(directory, "waiting_for_tray_exit", json!(null))?;
            println!(
                "Use Exit or Quit in the iCUE notification-area menu when ready. Check the hidden-icons arrow beside the clock. You have 60 seconds."
            );
            let exit_until = Instant::now() + Duration::from_secs(60);
            loop {
                check_cancel()?;
                if icue("exited").is_ok() {
                    break;
                }
                if Instant::now() >= exit_until {
                    return Err(io::Error::other(
                        "iCUE remained active; no process was forced closed",
                    )
                    .into());
                }
                sleep(Duration::from_millis(250));
            }
        }
        record(directory, "icue_process_exited", json!(true))?;
        #[cfg(feature = "link-diagnostic")]
        if let Some(scope) = diagnostic {
            let mut last_read: Option<Instant> = None;
            return crate::link_diagnostic::run_monitored(console.signal(), scope, || {
                check_cancel()?;
                if last_read.is_some_and(|read| read.elapsed() < Duration::from_secs(1)) {
                    return Ok(());
                }
                let current = sample(csv).map_err(|error| io::Error::other(error.to_string()))?;
                record(directory, "diagnostic_observation", current.clone())?;
                check_pump(&current)?;
                let temperature = current["celsius"]
                    .as_f64()
                    .ok_or_else(|| io::Error::other("Missing CPU value"))?;
                if temperature >= ceiling || temperature - baseline >= rise {
                    return Err(io::Error::other("Independent CPU limit crossed"));
                }
                last_read = Some(Instant::now());
                Ok(())
            });
        }
        let _ = diagnostic;
        let mut last_tick = before["sample_tick_ms"].as_u64();
        for _ in 0..4 {
            for _ in 0..20 {
                check_cancel()?;
                sleep(Duration::from_millis(100));
            }
            check_cancel()?;
            let current = sample(csv)?;
            record(directory, "observation", current.clone())?;
            check_pump(&current)?;
            let current_tick = current["sample_tick_ms"].as_u64();
            let temperature = current["celsius"]
                .as_f64()
                .ok_or_else(|| io::Error::other("Missing CPU value"))?;
            if current_tick <= last_tick || temperature >= ceiling || temperature - baseline >= rise
            {
                return Err(
                    io::Error::other("CPU limit crossed or independent updates stopped").into(),
                );
            }
            last_tick = current_tick;
        }
        Ok(())
    })();
    let restoration = icue("restore");
    record(
        directory,
        "restore_requested",
        json!(restoration.as_ref().err().map(ToString::to_string)),
    )?;
    restoration?;
    let verify_until = Instant::now() + Duration::from_secs(12);
    loop {
        match icue("running") {
            Ok(()) => {
                record(directory, "icue_process_restored", json!(true))?;
                fs::write(directory.join("watchdog.done"), b"verified")?;
                break;
            }
            Err(error) if Instant::now() >= verify_until => return Err(error.into()),
            Err(_) => sleep(Duration::from_millis(500)),
        }
    }
    observation?;
    println!(
        "iCUE process verified running. Verify the original profile and fan, pump and coolant readings."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_fresh_cpu_csv_and_rejects_stale_or_ambiguous_data() {
        let path =
            std::env::temp_dir().join(format!("openperipheral-cpu-{}.csv", std::process::id()));
        let text = String::from_utf8(
            output(powershell(r#"(Get-Date).ToString('yyyy-MM-dd,HH:mm:ss.fff')"#).unwrap())
                .unwrap(),
        )
        .unwrap();
        fs::write(
            &path,
            format!("Date,Time,CPU (Tctl/Tdie) [C]\n{},42.5\n", text.trim()),
        )
        .unwrap();
        assert_eq!(sample(Some(&path)).unwrap()["celsius"], 42.5);
        let localized = String::from_utf8(
            output(powershell(r#"(Get-Date).ToString('d.M.yyyy,H:m:s.fff')"#).unwrap()).unwrap(),
        )
        .unwrap();
        fs::write(&path, format!(
            "Date,Time,Chipset,Chipset,CPU (Tctl/Tdie) [C],AIO Pump [RPM]\n{},60,61,43.1,2276\n",
            localized.trim(),
        )).unwrap();
        let parsed = sample(Some(&path)).unwrap();
        assert_eq!(parsed["celsius"], 43.1);
        assert_eq!(parsed["motherboard_aio_pump_rpm"], 2276);
        fs::write(
            &path,
            "Date,Time,CPU (Tctl/Tdie) [C]\n2001-01-01,12:00:00,42.5\n",
        )
        .unwrap();
        assert!(sample(Some(&path)).is_err());
        fs::write(
            &path,
            format!(
                "Date,Time,CPU (Tctl/Tdie) [C],CPU (Tctl/Tdie) duplicate\n{},42.5,42.5\n",
                text.trim()
            ),
        )
        .unwrap();
        assert!(sample(Some(&path)).is_err());
        fs::remove_file(path).unwrap();
    }
}
