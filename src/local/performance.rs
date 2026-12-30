use super::*;
#[derive(Clone, Default, Debug)]
pub struct Sample {
    pub free: u64,
    pub total: u64,
    pub gpu: Option<u64>,
    pub used: Option<u64>,
    pub capacity: Option<u64>,
}
impl Sample {
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.total > 0 {
            parts.push(format!(
                "RAM {} / {}",
                size(self.total.saturating_sub(self.free)),
                size(self.total)
            ))
        }
        if let Some(gpu) = self.gpu {
            parts.push(format!("GPU {gpu}%"))
        }
        if let Some(used) = self.used {
            let mut text = format!("VRAM {}", size(used));
            if let Some(cap) = self.capacity {
                text += &format!(" / {}", size(cap))
            }
            parts.push(text)
        }
        if parts.is_empty() {
            "Hardware counters unavailable".into()
        } else {
            parts.join(" · ")
        }
    }
    pub fn tune(&self, cfg: &mut Config, bytes: u64) {
        let gpu = if cfg.cpu {
            0
        } else {
            self.capacity
                .unwrap_or(0)
                .saturating_sub(self.used.unwrap_or(0))
        };
        let spare = (gpu + self.free * 2 / 3).saturating_sub(bytes);
        cfg.context = match spare >> 30 {
            0 => 2048,
            1..=2 => 4096,
            3..=6 => 8192,
            _ => 16384,
        };
        cfg.layers = -1; // llama-server sizes the GPU offload against free device memory.
        cfg.threads = (std::thread::available_parallelism()
            .map_or(4, usize::from)
            .div_ceil(2) as u32)
            .clamp(1, 32);
    }
}
pub fn sample() -> Sample {
    let mut s = Sample::default();
    #[cfg(windows)]
    {
        let script = r#"
$os=Get-CimInstance Win32_OperatingSystem
$gpu=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory -ErrorAction SilentlyContinue | Sort-Object DedicatedUsage -Descending | Select-Object -First 1
$load=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction SilentlyContinue | Measure-Object UtilizationPercentage -Maximum
$mem=Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Video\*\0000' -ErrorAction SilentlyContinue | Where-Object DriverDesc | Sort-Object 'HardwareInformation.qwMemorySize' -Descending | Select-Object -First 1
"$($os.FreePhysicalMemory),$($os.TotalVisibleMemorySize),$($gpu.DedicatedUsage),$($load.Maximum),$($mem.'HardwareInformation.qwMemorySize')"
"#;
        if let Ok(out) = util::hidden(Command::new("powershell.exe").args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ]))
        .output()
        {
            let output = String::from_utf8_lossy(&out.stdout);
            let mut nums = output
                .trim()
                .split(',')
                .map(|v| v.trim().parse::<u64>().ok());
            s.free = nums.next().flatten().unwrap_or_default() * 1024;
            s.total = nums.next().flatten().unwrap_or_default() * 1024;
            s.used = nums.next().flatten();
            s.gpu = nums.next().flatten();
            s.capacity = nums.next().flatten();
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(mem) = fs::read_to_string("/proc/meminfo") {
            let get = |key: &str| {
                mem.lines()
                    .find(|l| l.starts_with(key))
                    .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
                    .unwrap_or_default()
                    * 1024
            };
            s.total = get("MemTotal:");
            s.free = get("MemAvailable:");
        }
        for card in fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
        {
            let read = |key: &str| {
                fs::read_to_string(card.path().join("device").join(key))
                    .ok()?
                    .trim()
                    .parse::<u64>()
                    .ok()
            };
            if let Some(total) = read("mem_info_vram_total")
                && total > s.capacity.unwrap_or(0)
            {
                s.capacity = Some(total);
                s.used = read("mem_info_vram_used");
                s.gpu = read("gpu_busy_percent");
            }
        }
        if s.capacity.is_none()
            && let Ok(out) = Command::new("nvidia-smi")
                .args([
                    "--query-gpu=memory.total,memory.used,utilization.gpu",
                    "--format=csv,noheader,nounits",
                ])
                .output()
        {
            let output = String::from_utf8_lossy(&out.stdout);
            let mut nums = output
                .lines()
                .next()
                .unwrap_or_default()
                .split(',')
                .map(|v| v.trim().parse::<u64>().ok());
            s.capacity = nums.next().flatten().map(|n| n << 20);
            s.used = nums.next().flatten().map(|n| n << 20);
            s.gpu = nums.next().flatten();
        }
    }
    s
}

pub async fn bench(spec: Spec) -> Result<String> {
    let name = spec.model.id.clone();
    let mut session = connect(spec).await?;
    session.completed = false;
    let client = http()?;
    let body = serde_json::json!({"messages":[{"role":"user","content":"Return the integers 1 through 20 in ascending order separated by single spaces. No other text."}],"max_tokens":96,"temperature":0});
    let started = Instant::now();
    let mut first = None;
    let mut text = String::new();
    let response = generate(&client, &session.url, &session.key, body, |piece| {
        first.get_or_insert_with(|| started.elapsed());
        text.push_str(piece);
    })
    .await?;
    let elapsed = started.elapsed();
    session.completed = true;
    let ttft = first.context("No text returned")?;
    let rate = response["rate"].as_f64().filter(|n| *n > 0.).map_or_else(
        || {
            format!(
                "{:.1} chars/s",
                text.chars().count() as f64 / elapsed.as_secs_f64()
            )
        },
        |n| format!("{n:.1} tokens/s"),
    );
    let passed = text.trim()
        == (1..=20)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ");
    let mem = tokio::task::spawn_blocking(sample).await?;
    Ok(format!(
        "{name} · first text {:.2}s · {rate} · {:.2}s total · sequence {}\n{}",
        ttft.as_secs_f64(),
        elapsed.as_secs_f64(),
        if passed { "correct" } else { "mismatch" },
        mem.label()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_cpu_and_headroom() {
        let s = Sample {
            free: 6 << 30,
            capacity: Some(12 << 30),
            ..Default::default()
        };
        let mut cfg = Config::default();
        s.tune(&mut cfg, 4 << 30);
        assert_eq!(cfg.context, 16384);
        cfg.cpu = true;
        s.tune(&mut cfg, 4 << 30);
        assert_eq!(cfg.context, 2048);
        assert!(cfg.threads > 0);
    }
}
