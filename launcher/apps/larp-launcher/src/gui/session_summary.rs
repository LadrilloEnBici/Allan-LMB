use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug)]
pub(crate) struct ShaderEntry {
    pub name: String,
    pub ms: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct SessionSummary {
    pub source_label: String,
    pub duration_secs: f32,
    pub avg_native_fps: f32,
    pub avg_display_fps: Option<f32>,
    pub median_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub worst_ms: f32,
    pub avg_prep_ms: f32,
    pub avg_gpu_wait_ms: f32,
    pub stutters_50ms: u32,
    pub stutters_100ms: u32,
    pub peak_vram_mib: f32,
    pub vram_budget_mib: f32,
    pub peak_rt_mib: f32,
    pub vram_tier: String,
    pub stack_tag: String,
    pub top_shaders: Vec<ShaderEntry>,
    pub log_path: PathBuf,
}

impl SessionSummary {
    pub fn pill_text(&self) -> String {
        if let Some(disp) = self.avg_display_fps {
            format!(
                "Última sesión · {:.1} fps ({:.0} FG) · {:.1} GB VRAM",
                self.avg_native_fps,
                disp,
                self.peak_vram_mib / 1024.
            )
        } else {
            format!(
                "Última sesión · {:.1} fps · {:.1} ms p95 · {:.1} GB VRAM",
                self.avg_native_fps,
                self.p95_ms,
                self.peak_vram_mib / 1024.
            )
        }
    }
}

pub(crate) fn load_latest(root: &Path) -> Option<SessionSummary> {
    let logs = root.join("logs");
    let candidates: [(&str, &str); 4] = [
        ("play.log.err", "Última partida"),
        ("bench-city.log.err", "Benchmark Ciudad"),
        ("bench-city-rt.log.err", "Benchmark Ciudad RT"),
        ("larp.log.err", "Última sesión"),
    ];
    let mut ranked: Vec<(SystemTime, PathBuf, &'static str)> = candidates
        .iter()
        .filter_map(|(file, label)| {
            let p = logs.join(file);
            let meta = fs::metadata(&p).ok()?;
            if meta.len() < 256 {
                return None;
            }
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((mtime, p, *label))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    let top_shaders = load_top_shaders(&logs);
    for (_, path, label) in ranked {
        if let Some(mut summary) = parse_log(&path, label) {
            summary.top_shaders = top_shaders;
            return Some(summary);
        }
    }
    None
}

fn parse_log(path: &Path, label: &str) -> Option<SessionSummary> {
    let raw = fs::read_to_string(path).ok()?;
    let mut all_samples: Vec<(f32, f32, f32, f32, u32)> = Vec::new();
    let mut display_fps: Vec<f32> = Vec::new();
    let mut stutters_50: u32 = 0;
    let mut stutters_100: u32 = 0;
    let mut worst_present: f32 = 0.;
    let mut peak_vram: f32 = 0.;
    let mut vram_budget: f32 = 0.;
    let mut peak_rt: f32 = 0.;
    let mut vram_tier = String::from("ok");
    let mut dlss_preset = String::new();
    let mut fg_tag = String::new();
    let mut shader_count: Option<u32> = None;
    let mut op98_on: Option<bool> = None;
    let mut bench_duration: Option<f32> = None;
    let mut bench_worst: f32 = 0.;

    for line in raw.lines() {
        if line.contains("ms preparing:") && line.contains("ms/frame") {
            if let Some(sample) = parse_host_line(line) {
                all_samples.push(sample);
            }
        } else if line.contains("XeSS frame generation:") && line.contains("pictures shown;") {
            if let Some((shown, longest, o50, o100, without_inputs)) = parse_xefg_line(line) {
                if without_inputs == 0 && shown >= 15. {
                    display_fps.push(shown);
                    stutters_50 = stutters_50.saturating_add(o50);
                    stutters_100 = stutters_100.saturating_add(o100);
                    if longest > worst_present {
                        worst_present = longest;
                    }
                }
            }
        } else if line.contains("vram_minute_summary") {
            if let Some(v) = extract_f32_after(line, "local_usage_mib=") {
                if v > peak_vram {
                    peak_vram = v;
                }
            }
            if let Some(b) = extract_f32_after(line, "local_budget_mib=") {
                vram_budget = b;
            }
            if let Some(rt) = extract_f32_after(line, "rt_used_mib=") {
                if rt > peak_rt {
                    peak_rt = rt;
                }
            }
        } else if line.contains("vram trim: tier ") {
            if let Some(after) = line.split("vram trim: tier ").nth(1) {
                let tier = after
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if !tier.is_empty() && tier_rank(&tier) >= tier_rank(&vram_tier) {
                    vram_tier = tier;
                }
            }
        } else if line.contains("DLSS: feature made") {
            if let Some(p) = extract_quoted_after(line, "preset=") {
                dlss_preset = format!("DLSS {p}");
            }
        } else if line.contains("XeSS frame generation: its swap chain presents") {
            if let Some(m) = extract_u32_after(line, "multiplier=") {
                fg_tag = format!("XeSS FG {m}×");
            }
        } else if line.contains("shader replacements: folder read") {
            if let Some(u) = extract_u32_after(line, "usable=") {
                shader_count = Some(u);
            }
        } else if line.contains("binds the triangles' positions pool read=") {
            if line.contains("read=false") {
                op98_on = Some(true);
            } else if line.contains("read=true") {
                op98_on = Some(false);
            }
        } else if line.contains("bench_route: finished:") {
            if let Some(in_part) = line.split(" in ").nth(1) {
                if let Some(secs) = parse_leading_f32(in_part) {
                    bench_duration = Some(secs);
                }
            }
            if let Some(w_part) = line.split("worst ").nth(1) {
                if let Some(w) = parse_leading_f32(w_part) {
                    bench_worst = w;
                }
            }
        }
    }

    if all_samples.is_empty() {
        return None;
    }

    // Prefer gameplay samples (draws/frame >= 400) so loading/menu doesn't skew averages.
    let gameplay: Vec<_> = all_samples
        .iter()
        .copied()
        .filter(|s| s.4 >= 400)
        .collect();
    let samples = if gameplay.len() >= 3 {
        gameplay
    } else {
        all_samples
    };

    let n = samples.len() as f32;
    let avg_native_fps = samples.iter().map(|s| s.0).sum::<f32>() / n;
    let avg_prep_ms = samples.iter().map(|s| s.2).sum::<f32>() / n;
    let avg_gpu_wait_ms = samples.iter().map(|s| s.3).sum::<f32>() / n;

    let mut frame_ms: Vec<f32> = samples.iter().map(|s| s.1).collect();
    frame_ms.sort_by(|a, b| a.total_cmp(b));
    let median_ms = percentile(&frame_ms, 0.50);
    let p95_ms = percentile(&frame_ms, 0.95);
    let p99_ms = percentile(&frame_ms, 0.99);
    let worst_ms = frame_ms
        .last()
        .copied()
        .unwrap_or(0.)
        .max(worst_present)
        .max(bench_worst);

    let avg_display_fps = if !display_fps.is_empty() {
        Some(display_fps.iter().sum::<f32>() / display_fps.len() as f32)
    } else {
        None
    };

    let duration_secs = bench_duration.unwrap_or(n * 5.0);

    let mut stack_parts = Vec::new();
    if !dlss_preset.is_empty() {
        stack_parts.push(dlss_preset);
    }
    if !fg_tag.is_empty() {
        stack_parts.push(fg_tag);
    }
    if let Some(sc) = shader_count {
        stack_parts.push(format!("{sc} RT Shaders"));
    }
    if let Some(op) = op98_on {
        stack_parts.push(if op { "op98 ON" } else { "op98 OFF" }.to_string());
    }
    let stack_tag = if stack_parts.is_empty() {
        "Allan V3.6 · LMB 0.8.1".to_string()
    } else {
        stack_parts.join(" · ")
    };

    Some(SessionSummary {
        source_label: label.to_string(),
        duration_secs,
        avg_native_fps,
        avg_display_fps,
        median_ms,
        p95_ms,
        p99_ms,
        worst_ms,
        avg_prep_ms,
        avg_gpu_wait_ms,
        stutters_50ms: stutters_50,
        stutters_100ms: stutters_100,
        peak_vram_mib: peak_vram,
        vram_budget_mib: vram_budget,
        peak_rt_mib: peak_rt,
        vram_tier,
        stack_tag,
        top_shaders: Vec::new(),
        log_path: path.to_path_buf(),
    })
}

fn load_top_shaders(logs: &Path) -> Vec<ShaderEntry> {
    let candidates = [
        logs.join("gpu-timing-summary.txt"),
        logs.join("gpu-timing-rt-summary.txt"),
    ];
    let newest = candidates
        .into_iter()
        .filter_map(|p| {
            let m = fs::metadata(&p).ok()?.modified().ok()?;
            Some((m, p))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p);
    let Some(path) = newest else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("ms")
            || trimmed.starts_with("--")
            || trimmed.starts_with("gpu-timing")
            || trimmed.contains("(all commands)")
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else { continue };
        let Ok(ms) = first.parse::<f32>() else { continue };
        if ms <= 0.05 {
            continue;
        }
        let rest: Vec<&str> = parts.collect();
        if rest.is_empty() {
            continue;
        }
        let name = rest.join(" ");
        out.push(ShaderEntry { name, ms });
        if out.len() >= 5 {
            break;
        }
    }
    out
}

fn parse_host_line(line: &str) -> Option<(f32, f32, f32, f32, u32)> {
    let after_host = line.split("larp_gpu::host: ").nth(1)?;
    let fps = parse_leading_f32(after_host)?;
    let ms = parse_leading_f32(after_host.split("fps, ").nth(1)?)?;
    let prep = parse_leading_f32(after_host.split('(').nth(1)?)?;
    let gpu = after_host
        .split("; ")
        .find(|seg| seg.contains("on the GPU"))
        .and_then(parse_leading_f32)
        .unwrap_or(0.);
    let draws = after_host
        .split("), ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    Some((fps, ms, prep, gpu, draws))
}

fn parse_xefg_line(line: &str) -> Option<(f32, f32, u32, u32, u32)> {
    let after = line.split("XeSS frame generation: ").nth(1)?;
    let shown = parse_leading_f32(after.split("presents a second, ").nth(1)?)?;
    let longest = after
        .split("longest ")
        .nth(1)
        .and_then(parse_leading_f32)
        .unwrap_or(0.);
    let o50 = after
        .split("ms, ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let o100 = after
        .split("over 50 ms, ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let without = after
        .split("over 100 ms; ")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    Some((shown, longest, o50, o100, without))
}

fn parse_leading_f32(s: &str) -> Option<f32> {
    let tok = s.trim_start().split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).next()?;
    if tok.is_empty() {
        return None;
    }
    tok.parse::<f32>().ok()
}

fn extract_f32_after(line: &str, key: &str) -> Option<f32> {
    let after = line.split(key).nth(1)?;
    parse_leading_f32(after)
}

fn extract_u32_after(line: &str, key: &str) -> Option<u32> {
    let after = line.split(key).nth(1)?;
    let tok = after.split(|c: char| !c.is_ascii_digit()).next()?;
    tok.parse::<u32>().ok()
}

fn extract_quoted_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let after = line.split(key).nth(1)?.strip_prefix('"')?;
    after.split('"').next()
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.;
    }
    let idx = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn tier_rank(tier: &str) -> u8 {
    match tier {
        "critical" => 3,
        "hot" => 2,
        "warm" => 1,
        _ => 0,
    }
}
