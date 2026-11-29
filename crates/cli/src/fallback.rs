// SPDX-License-Identifier: GPL-3.0-only
use serde_json::{Value, json};
use std::{
    error::Error,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

// Only the documented, signed iCUE desktop executable in this Windows session is
// considered. Windows services and other controller processes are left alone.
const ICUE: &str = r#"
$ErrorActionPreference='Stop'
$path=Join-Path $env:ProgramFiles 'Corsair\Corsair iCUE5 Software\iCUE.exe'
$session=(Get-Process -Id $PID).SessionId
$matches=@(Get-Process -Name iCUE -ErrorAction SilentlyContinue | Where-Object {$_.SessionId -eq $session -and $_.Path -eq $path})
$signature=Get-AuthenticodeSignature -LiteralPath $path
if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Corsair'){throw 'iCUE executable signature could not be verified'}
switch ($env:OP_FALLBACK_ACTION) {
  'verify' { if($matches.Count -ne 1 -or $matches[0].MainWindowHandle -eq 0){throw 'Open the iCUE window for the normal-close rehearsal'} }
  'close'  { if($matches.Count -ne 1 -or !$matches[0].CloseMainWindow() -or !$matches[0].WaitForExit(2500)){throw 'iCUE did not exit normally; no process was forced closed'} }
  'restore' { if(!$matches.Count){Start-Process -FilePath $path -WindowStyle Hidden} }
  default { throw 'Unsupported iCUE operation' }
}
"#;

const READ_CSV: &str = r#"
$ErrorActionPreference='Stop'
$header=Get-Content -LiteralPath $env:OP_FALLBACK_CSV -TotalCount 1
$tail=@(Get-Content -LiteralPath $env:OP_FALLBACK_CSV -Tail 4 | Where-Object {$_ -and $_ -ne $header})
$row=@($header; $tail) | ConvertFrom-Csv | Select-Object -Last 1
if(!$row.Date -or !$row.Time){$row=@($header; $tail) | ConvertFrom-Csv -UseCulture | Select-Object -Last 1}
$fields=@($row.PSObject.Properties | Where-Object Name -match '^CPU \(Tctl/Tdie\)')
$time=[DateTimeOffset]::MinValue
$value=[double]::NaN
if($fields.Count -ne 1 -or ![DateTimeOffset]::TryParse("$($row.Date) $($row.Time)",[ref]$time) -or ![double]::TryParse([string]$fields[0].Value,[ref]$value)){throw 'CSV needs Date, Time and a unique CPU (Tctl/Tdie) column'}
$age=([DateTimeOffset]::Now-$time).TotalMilliseconds
if($age -lt 0 -or $age -gt 5000 -or !($value -ge 0 -and $value -le 110)){throw 'Independent CSV sample is stale or invalid'}
@{source='HWiNFO CPU CSV'; celsius=$value; sample_tick_ms=$time.ToUnixTimeMilliseconds(); age_ms=[long]$age} | ConvertTo-Json -Compress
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
        sleep(Duration::from_secs(25));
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
            if (operation == "approved" || operation == "diagnostic-approved")
                && confirmation == "saved-profiles-and-independent-cooling-confirmed"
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
            let diagnostic = operation == "diagnostic-approved";
            if std::env::var_os("GITHUB_ACTIONS").is_some()
                || (diagnostic && !cfg!(feature = "link-diagnostic"))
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
    limits: Option<(f64, f64, bool)>,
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
    let observation = (|| -> Result<(), Box<dyn Error>> {
        icue("close")?;
        #[cfg(feature = "link-diagnostic")]
        if diagnostic {
            let mut last_read: Option<Instant> = None;
            return crate::link_diagnostic::run_monitored(|| {
                if last_read.is_some_and(|read| read.elapsed() < Duration::from_secs(1)) {
                    return Ok(());
                }
                let current = sample(csv).map_err(|error| io::Error::other(error.to_string()))?;
                record(directory, "diagnostic_observation", current.clone())?;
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
            sleep(Duration::from_secs(2));
            let current = sample(csv)?;
            record(directory, "observation", current.clone())?;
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
    observation?;
    println!(
        "iCUE relaunch requested. Verify the original profile and fan, pump and coolant readings."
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
