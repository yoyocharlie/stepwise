use crate::model::{CommandResult, Step};
use crate::platform::run_shell_command_cancellable;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

pub type RunId = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunKind {
    Block { block_idx: usize, label: String },
    Verify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTarget {
    pub step_id: String,
    pub kind: RunKind,
    pub command: String,
}

#[derive(Debug, Clone)]
pub struct ActiveRun {
    pub id: RunId,
    pub target: RunTarget,
    #[allow(dead_code)]
    pub started_at: Instant,
}

#[derive(Debug, Clone)]
pub struct RunCompleted {
    pub id: RunId,
    pub target: RunTarget,
    pub result: CommandResult,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub enum RunEvent {
    Completed(RunCompleted),
}

pub type ExecFn =
    Arc<dyn Fn(&str, Option<&str>, u64, &AtomicBool) -> (CommandResult, bool) + Send + Sync>;

pub struct CommandRunner {
    next_id: RunId,
    active: Option<(ActiveRun, Arc<AtomicBool>)>,
    tx: mpsc::Sender<RunEvent>,
    rx: mpsc::Receiver<RunEvent>,
    exec: ExecFn,
}

impl CommandRunner {
    pub fn new() -> Self {
        Self::with_executor(Arc::new(|cmd, cwd, timeout, cancel| {
            run_shell_command_cancellable(cmd, cwd, timeout, Some(cancel))
        }))
    }

    pub fn with_executor(exec: ExecFn) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            next_id: 1,
            active: None,
            tx,
            rx,
            exec,
        }
    }

    pub fn is_running(&self) -> bool {
        self.active.is_some()
    }

    pub fn active(&self) -> Option<&ActiveRun> {
        self.active.as_ref().map(|(run, _)| run)
    }

    pub fn start(
        &mut self,
        target: RunTarget,
        cwd: Option<String>,
        timeout_secs: u64,
    ) -> Option<RunId> {
        if self.active.is_some() {
            return None;
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let run = ActiveRun {
            id,
            target: target.clone(),
            started_at: Instant::now(),
        };
        self.active = Some((run, Arc::clone(&cancel)));

        let tx = self.tx.clone();
        let exec = Arc::clone(&self.exec);
        std::thread::spawn(move || {
            let (result, cancelled) =
                (exec)(&target.command, cwd.as_deref(), timeout_secs, &cancel);
            let _ = tx.send(RunEvent::Completed(RunCompleted {
                id,
                target,
                result,
                cancelled,
            }));
        });
        Some(id)
    }

    pub fn cancel_active(&mut self) -> bool {
        if let Some((_, ref flag)) = self.active {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn drain(&mut self) -> Vec<RunEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            let RunEvent::Completed(ref completed) = ev;
            if self
                .active
                .as_ref()
                .is_some_and(|(run, _)| run.id == completed.id)
            {
                self.active = None;
            }
            events.push(ev);
        }
        events
    }
}

impl Default for CommandRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for CommandRunner {
    fn drop(&mut self) {
        self.cancel_active();
    }
}

#[derive(Debug, Clone, Default)]
pub struct StepRuntimeOutputs {
    pub block_outputs: HashMap<usize, CommandResult>,
    pub verify_output: Option<CommandResult>,
    pub latest_run: Option<CommandResult>,
    pub latest_is_verify: bool,
}

impl StepRuntimeOutputs {
    pub fn record_block(&mut self, block_idx: usize, res: CommandResult) {
        self.block_outputs.insert(block_idx, res.clone());
        self.latest_run = Some(res);
        self.latest_is_verify = false;
    }

    pub fn record_verify(&mut self, res: CommandResult) {
        self.verify_output = Some(res.clone());
        self.latest_run = Some(res);
        self.latest_is_verify = true;
    }

    pub fn clear_verify(&mut self) {
        self.verify_output = None;
        if self.latest_is_verify {
            self.latest_run = None;
            self.latest_is_verify = false;
        }
    }
}

/// Returns the latest failing `CommandResult` representing a live fault on this step, if any.
/// Finished steps (`Done` or `Skipped`) never report an active fault.
/// When runtime runs exist, a failing latest run always wins, so a later failing command is
/// never masked by an older passing verify. A failing verify keeps the fault LED lit through
/// later passing commands until the verify itself passes.
pub fn latest_failed_output<'a>(
    step: &'a Step,
    runtime: Option<&'a StepRuntimeOutputs>,
) -> Option<&'a CommandResult> {
    if step.status.is_finished() {
        return None;
    }
    if let Some(rt) = runtime {
        if let Some(ref latest) = rt.latest_run {
            if latest.exit_code != 0 {
                return Some(latest);
            }
            // A failing verify keeps the fault LED lit until the verify itself passes.
            return rt.verify_output.as_ref().filter(|vo| vo.exit_code != 0);
        }
        if let Some(ref vo) = rt.verify_output {
            return (vo.exit_code != 0).then_some(vo);
        }
    }
    if let Some(ref out) = step.last_output {
        if out.exit_code != 0 {
            return Some(out);
        }
    }
    None
}

/// Hardware-style fault code for an exit status (`1` → `E01`).
pub fn fault_code(exit: i32) -> String {
    if (0..100).contains(&exit) {
        format!("E{exit:02}")
    } else {
        format!("E{exit}")
    }
}

/// Returns the non-zero exit code representing a live fault on this step, if any.
pub fn step_fault_code(step: &Step, runtime: Option<&StepRuntimeOutputs>) -> Option<i32> {
    latest_failed_output(step, runtime).map(|res| res.exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait_for_completion(runner: &mut CommandRunner, max_wait: Duration) -> Option<RunCompleted> {
        let start = Instant::now();
        while start.elapsed() < max_wait {
            if let Some(RunEvent::Completed(ev)) = runner.drain().into_iter().next() {
                return Some(ev);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn async_command_completes_cleanly() {
        let mut runner = CommandRunner::new();
        let id = runner.start(
            RunTarget {
                step_id: "verify-db-schema".to_string(),
                kind: RunKind::Verify,
                command: "echo hello-stepwise".to_string(),
            },
            None,
            5,
        );
        assert!(id.is_some());
        assert!(runner.is_running());

        let completed = wait_for_completion(&mut runner, Duration::from_secs(3))
            .expect("expected async command completion");
        assert!(!completed.cancelled);
        assert_eq!(completed.result.exit_code, 0);
        assert_eq!(completed.result.stdout, "hello-stepwise");
        assert!(!runner.is_running());
    }

    #[test]
    fn mid_flight_cancel_aborts_quickly() {
        let mut runner = CommandRunner::new();
        runner
            .start(
                RunTarget {
                    step_id: "s1".to_string(),
                    kind: RunKind::Block {
                        block_idx: 0,
                        label: "Slow".to_string(),
                    },
                    command: "sleep 10".to_string(),
                },
                None,
                10,
            )
            .unwrap();

        std::thread::sleep(Duration::from_millis(40));
        let t0 = Instant::now();
        assert!(runner.cancel_active());

        let completed = wait_for_completion(&mut runner, Duration::from_millis(500))
            .expect("expected prompt cancellation");
        assert!(
            t0.elapsed() < Duration::from_millis(250),
            "cancel took {:?}",
            t0.elapsed()
        );
        assert!(completed.cancelled);
        assert_eq!(completed.result.exit_code, 130);
        assert_eq!(completed.result.stderr, "Aborted by user");
    }

    #[test]
    fn timeout_returns_124_without_pipe_hang_on_grandchild() {
        let mut runner = CommandRunner::new();
        let t0 = Instant::now();
        // Spawns a background subshell holding stdout/stderr open while parent sleeps past timeout
        runner
            .start(
                RunTarget {
                    step_id: "s1".to_string(),
                    kind: RunKind::Verify,
                    command: "(sleep 10 &); sleep 5".to_string(),
                },
                None,
                1,
            )
            .unwrap();

        let completed = wait_for_completion(&mut runner, Duration::from_secs(3))
            .expect("timeout should complete without hanging on grandchild pipe");
        assert!(!completed.cancelled);
        assert_eq!(completed.result.exit_code, 124);
        assert!(completed.result.stderr.contains("timed out"));
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "timeout took {:?}",
            t0.elapsed()
        );
    }

    fn result(exit_code: i32) -> CommandResult {
        CommandResult {
            command: "check".to_string(),
            exit_code,
            stdout: String::new(),
            stderr: if exit_code == 0 {
                String::new()
            } else {
                "boom".to_string()
            },
            duration_ms: 1,
            ran_at: String::new(),
        }
    }

    #[test]
    fn failing_verify_stays_lit_until_verify_passes() {
        let step = Step {
            id: "verify-db-schema".to_string(),
            ..Step::default()
        };
        let mut rt = StepRuntimeOutputs::default();
        rt.record_verify(result(1));
        assert_eq!(step_fault_code(&step, Some(&rt)), Some(1));

        // A passing EXEC (the "patch") does not clear a failing verify...
        rt.record_block(0, result(0));
        assert_eq!(step_fault_code(&step, Some(&rt)), Some(1));

        // ...a failing EXEC takes over the LED...
        rt.record_block(0, result(2));
        assert_eq!(step_fault_code(&step, Some(&rt)), Some(2));

        // ...and only a passing verify clears it.
        rt.record_verify(result(0));
        assert_eq!(step_fault_code(&step, Some(&rt)), None);
        assert_eq!(fault_code(1), "E01");
        assert_eq!(fault_code(127), "E127");
    }
}
