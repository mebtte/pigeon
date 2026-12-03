use std::{
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(350);
const BAR_WIDTH: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Upload,
    Compression,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sample {
    Running,
    Complete,
    Interrupted,
}

pub(super) struct Progress {
    stage: Stage,
    total: u64,
    processed: u64,
    last_sample: Instant,
    last_sample_bytes: u64,
    terminal: bool,
    line_width: usize,
}

impl Progress {
    pub(super) fn upload(total: u64) -> Self {
        Self::start(Stage::Upload, total)
    }

    pub(super) fn compression(total: u64) -> Self {
        Self::start(Stage::Compression, total)
    }

    fn start(stage: Stage, total: u64) -> Self {
        let mut progress = Self {
            stage,
            total,
            processed: 0,
            last_sample: Instant::now(),
            last_sample_bytes: 0,
            terminal: io::stderr().is_terminal(),
            line_width: 0,
        };
        progress.write_sample(0.0, progress.byte_sample());
        progress
    }

    pub(super) fn advance(&mut self, count: usize) {
        if count == 0 || self.byte_sample() == Sample::Complete {
            return;
        }
        self.processed = self.processed.saturating_add(count as u64);
        if self.stage == Stage::Upload {
            self.processed = self.processed.min(self.total);
        }
        let now = Instant::now();
        let sample = self.byte_sample();
        if sample == Sample::Complete || now.duration_since(self.last_sample) >= SAMPLE_INTERVAL {
            self.sample(now, sample);
        }
    }

    pub(super) fn finish(mut self) {
        self.sample(Instant::now(), Sample::Complete);
    }

    fn byte_sample(&self) -> Sample {
        if self.stage == Stage::Upload && self.processed == self.total {
            Sample::Complete
        } else {
            Sample::Running
        }
    }

    fn sample(&mut self, now: Instant, sample: Sample) {
        // Estimate throughput from bytes processed since the last sample.
        let rate = bytes_per_second(
            self.processed - self.last_sample_bytes,
            now.duration_since(self.last_sample),
        );
        self.write_sample(rate, sample);
        self.last_sample = now;
        self.last_sample_bytes = self.processed;
    }

    fn write_sample(&mut self, rate: f64, sample: Sample) {
        let message = progress_message(
            self.stage,
            self.processed,
            self.total,
            rate,
            self.terminal,
            sample,
        );
        let mut output = io::stderr().lock();
        // Progress output is best effort so a closed stderr does not interrupt the share.
        if self.terminal {
            let pad = self.line_width.saturating_sub(message.len());
            let _ = write!(output, "\r{message}{:pad$}", "");
            self.line_width = message.len();
            if sample != Sample::Running {
                let _ = writeln!(output);
                self.line_width = 0;
            }
            let _ = output.flush();
        } else {
            let _ = writeln!(output, "{message}");
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if self.processed != self.last_sample_bytes {
            self.sample(Instant::now(), Sample::Interrupted);
        } else if self.line_width > 0 {
            let _ = writeln!(io::stderr().lock());
        }
    }
}

fn bytes_per_second(bytes: u64, elapsed: Duration) -> f64 {
    if elapsed.is_zero() {
        0.0
    } else {
        bytes as f64 / elapsed.as_secs_f64()
    }
}

fn progress_message(
    stage: Stage,
    processed: u64,
    total: u64,
    rate: f64,
    terminal: bool,
    sample: Sample,
) -> String {
    // Source size is an estimate. Completion follows a successful ZIP finish.
    let total = match (stage, sample) {
        (Stage::Compression, Sample::Complete) => processed,
        (Stage::Compression, _) => total.max(processed),
        (Stage::Upload, _) => total,
    };
    let percent = if sample == Sample::Complete {
        100
    } else {
        (u128::from(processed) * 100 / u128::from(total.max(1))).min(99)
    };
    let processed_size = format_size(processed as f64);
    let total_size = format_size(total as f64);
    let rate = format_size(rate);
    let mut message = if terminal {
        let filled = percent as usize * BAR_WIDTH / 100;
        let label = match stage {
            Stage::Upload => "",
            Stage::Compression => "Compressing ",
        };
        format!(
            "{label}[{}{}] {percent:>3}%  {processed_size} / {total_size}  {rate}/s",
            "#".repeat(filled),
            "-".repeat(BAR_WIDTH - filled)
        )
    } else {
        let label = match stage {
            Stage::Upload => "Upload",
            Stage::Compression => "Compression",
        };
        format!("{label} progress: {percent}% ({processed_size} / {total_size}, {rate}/s)")
    };
    if stage == Stage::Upload && sample == Sample::Complete {
        message.push_str(". Waiting for server confirmation...");
    }
    message
}

fn format_size(mut bytes: f64) -> String {
    const UNITS: [&str; 7] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024.0 {
        return format!("{bytes:.0} B");
    }
    let mut index = 0;
    while bytes >= 1024.0 && index + 1 < UNITS.len() {
        bytes /= 1024.0;
        index += 1;
    }
    format!("{bytes:.1} {}", UNITS[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload_message(sent: u64, total: u64, rate: f64, terminal: bool) -> String {
        let sample = if sent == total {
            Sample::Complete
        } else {
            Sample::Running
        };
        progress_message(Stage::Upload, sent, total, rate, terminal, sample)
    }

    #[test]
    fn reports_bytes_percent_and_recent_rate() {
        let rate = bytes_per_second(512, Duration::from_millis(500));
        assert_eq!(
            upload_message(512, 2048, rate, false),
            "Upload progress: 25% (512 B / 2.0 KiB, 1.0 KiB/s)"
        );
        assert_eq!(bytes_per_second(512, Duration::ZERO), 0.0);
    }

    #[test]
    fn terminal_draws_an_ascii_bar() {
        assert_eq!(
            upload_message(512, 2048, 1024.0, true),
            "[#####---------------]  25%  512 B / 2.0 KiB  1.0 KiB/s"
        );
        assert!(upload_message(0, 2048, 0.0, true).starts_with("[--------------------]"));
        assert!(upload_message(2048, 2048, 1024.0, true).starts_with("[####################]"));
    }

    #[test]
    fn waits_for_confirmation_only_after_all_file_bytes_are_sent() {
        let partial = upload_message(u64::MAX - 1, u64::MAX, 0.0, false);
        assert!(partial.starts_with("Upload progress: 99%"));
        assert!(!partial.contains("Waiting"));
        let empty = upload_message(0, 0, 0.0, false);
        assert_eq!(
            empty,
            "Upload progress: 100% (0 B / 0 B, 0 B/s). Waiting for server confirmation..."
        );
        let complete = upload_message(2048, 2048, 1024.0, false);
        assert!(complete.starts_with("Upload progress: 100%"));
        assert!(complete.ends_with("Waiting for server confirmation..."));
    }

    #[test]
    fn compression_labels_terminal_and_redirected_samples() {
        let terminal =
            progress_message(Stage::Compression, 512, 2048, 1024.0, true, Sample::Running);
        assert_eq!(
            terminal,
            "Compressing [#####---------------]  25%  512 B / 2.0 KiB  1.0 KiB/s"
        );
        let redirected = progress_message(
            Stage::Compression,
            512,
            2048,
            1024.0,
            false,
            Sample::Running,
        );
        assert_eq!(
            redirected,
            "Compression progress: 25% (512 B / 2.0 KiB, 1.0 KiB/s)"
        );
    }

    #[test]
    fn compression_uses_actual_bytes_only_on_success() {
        for sample in [Sample::Running, Sample::Interrupted] {
            assert_eq!(
                progress_message(Stage::Compression, 150, 100, 0.0, false, sample),
                "Compression progress: 99% (150 B / 150 B, 0 B/s)"
            );
        }
        for estimate in [100, 150, 200] {
            assert_eq!(
                progress_message(
                    Stage::Compression,
                    150,
                    estimate,
                    0.0,
                    false,
                    Sample::Complete
                ),
                "Compression progress: 100% (150 B / 150 B, 0 B/s)"
            );
        }
    }

    #[test]
    fn empty_compression_only_completes_after_finalization() {
        for sample in [Sample::Running, Sample::Interrupted] {
            assert_eq!(
                progress_message(Stage::Compression, 0, 0, 0.0, false, sample),
                "Compression progress: 0% (0 B / 0 B, 0 B/s)"
            );
        }
        assert_eq!(
            progress_message(Stage::Compression, 0, 0, 0.0, false, Sample::Complete),
            "Compression progress: 100% (0 B / 0 B, 0 B/s)"
        );
    }
}
