//! `vx machine skip`: machines that live without their waits.

use std::time::Duration;

use clap::Args;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use virtax_machine::proto::{
    GoOn, SkipAnswer, SkipOrder, SkipRequest, SkipStart, skip_order, skip_request,
};

use crate::Ran;
use crate::completion::{self, Thing};
use crate::cx::Cx;
use crate::failure::Failure;
use crate::inside::INTERRUPTED;
use crate::json;
use crate::out::{Status, View};
use crate::words;

#[derive(Args)]
pub struct Skip {
    #[arg(
        required = true,
        help = "the machines; more than one share one time, and are only taken on when none of them has anything to do",
        add = completion::thing(Thing::Machine)
    )]
    pub machines: Vec<String>,
    #[arg(
        long = "for",
        value_name = "SPAN",
        value_parser = words::span,
        help = "how long they live by their own clocks, such as 90m or 4d; until ctrl-c, unless given"
    )]
    pub length: Option<u64>,
    #[arg(
        long,
        value_name = "SPAN",
        value_parser = words::span,
        help = "how long an answer from outside is waited for, in ordinary time; 8s unless given"
    )]
    pub patience: Option<u64>,
    #[arg(
        long,
        help = "count a connection as one question until somebody hangs up, as for a machine that asks a language model"
    )]
    pub whole_calls: bool,
    #[arg(
        last = true,
        value_name = "COMMAND",
        help = "a command to run inside the first machine: they live without their waits until it has ended, and what it ends with is what this ends with"
    )]
    pub command: Vec<String>,
}

const SECOND: u64 = 1_000_000_000;
/// Longer than anybody waits: a span that is ended by the next order.
const FOR_EVER: u64 = 100 * 365 * 86_400 * SECOND;

fn order(order: skip_order::Order) -> SkipRequest {
    SkipRequest {
        request: Some(skip_request::Request::Order(SkipOrder {
            order: Some(order),
        })),
    }
}

/// Runs `command` inside `machine` by this very program, so that everything of it is as with `vx machine exec`.
async fn run(machine: String, command: Vec<String>) -> Result<u8, Failure> {
    let ran = tokio::task::spawn_blocking(move || {
        std::process::Command::new(std::env::current_exe()?)
            .args(["machine", "exec", &machine, "--"])
            .args(command)
            .status()
    })
    .await;
    match ran {
        Ok(Ok(status)) => Ok(status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1)),
        Ok(Err(error)) => Err(Failure::unavailable(format!(
            "the command cannot be started: {error}"
        ))),
        Err(_) => Err(Failure::unavailable("the command cannot be waited for")),
    }
}

/// A span that somebody can take in at a glance.
fn about(nanos: u64) -> String {
    let seconds = nanos as f64 / SECOND as f64;
    for (unit, name) in [(86_400.0, "days"), (3600.0, "hours"), (60.0, "minutes")] {
        if seconds >= 2.0 * unit {
            return format!("{:.1} {name}", seconds / unit);
        }
    }
    format!("{seconds:.1} seconds")
}

fn report(machines: usize, lived: &SkipAnswer) -> String {
    let who = if machines == 1 {
        "The machine".to_owned()
    } else {
        format!("The {machines} machines")
    };
    let times = lived.lived as f64 / lived.took.max(1) as f64;
    let mut said = format!(
        "{who} lived {} in {}: {times:.1} times as fast",
        about(lived.lived),
        about(lived.took)
    );
    if lived.waited > SECOND / 20 {
        said += &format!(
            "; for {} of them an answer from outside was waited for",
            about(lived.waited)
        );
    }
    said
}

impl Skip {
    pub async fn run(self, cx: &mut Cx) -> Ran {
        let gone = || Failure::unavailable("the machines' time control cannot be reached");
        let (orders, receiver) = mpsc::channel(4);
        let start = SkipStart {
            machines: self.machines.clone(),
            patience: self.patience.map(|seconds| seconds.saturating_mul(SECOND)),
            whole_calls: self.whole_calls,
        };
        let start = SkipRequest {
            request: Some(skip_request::Request::Start(start)),
        };
        orders.send(start).await.map_err(|_| gone())?;
        let mut answers = cx
            .control()
            .await?
            .machine
            .skip(ReceiverStream::new(receiver))
            .await?
            .into_inner();
        let span = self
            .length
            .map_or(FOR_EVER, |seconds| seconds.saturating_mul(SECOND));
        let live = order(skip_order::Order::Live(span));
        orders.send(live).await.map_err(|_| gone())?;
        if self.length.is_none() && self.command.is_empty() {
            cx.out.status(
                Status::Doing,
                "The machines live without their waits; press ctrl-c to end it",
            );
        }
        let mut interrupt = crate::system::Interrupt::listen()?;
        let first = self.machines.first().cloned().unwrap_or_default();
        let runs = !self.command.is_empty();
        let command = async {
            match runs {
                true => run(first, self.command.clone()).await,
                false => std::future::pending().await,
            }
        };
        let mut command = std::pin::pin!(command);
        let mut code = 0;
        let mut ended = false;
        let mut progress = cx.out.progress();
        let lived = loop {
            tokio::select! {
                answer = answers.message() => {
                    let answer = answer?.ok_or_else(gone)?;
                    if answer.done {
                        break answer;
                    }
                    // What the command writes is not written over.
                    if !runs {
                        progress.says(&report(self.machines.len(), &answer));
                    }
                }
                ran = &mut command, if !ended => {
                    (code, ended) = (ran?, true);
                    // Any order ends the span; this one has them go on by themselves.
                    let _ = orders.send(order(skip_order::Order::GoOn(GoOn {}))).await;
                }
                _ = interrupt.recv(), if !ended => {
                    (code, ended) = (INTERRUPTED, true);
                    let _ = orders.send(order(skip_order::Order::GoOn(GoOn {}))).await;
                }
            }
        };
        progress.done();
        if cx.out.json {
            cx.out
                .item(json::of(&lived, "virtax.machine.SkipAnswer"), View::Nothing);
        }
        cx.out
            .status(Status::Done, &report(self.machines.len(), &lived));
        // A command that lives longer than the span it was given goes on in ordinary time.
        if runs && !ended {
            drop(orders);
            let _ = tokio::time::timeout(Duration::from_secs(1), answers.message()).await;
            code = command.await?;
        }
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_life_is_told_in_a_sentence() {
        let lived = SkipAnswer {
            lived: 4 * 86_400 * SECOND,
            took: 28 * SECOND,
            leaps: 5,
            waited: 0,
            done: true,
        };
        assert_eq!(
            report(1, &lived),
            "The machine lived 4.0 days in 28.0 seconds: 12342.9 times as fast"
        );
        let lived = SkipAnswer {
            waited: 3 * SECOND,
            ..lived
        };
        assert_eq!(
            report(3, &lived),
            "The 3 machines lived 4.0 days in 28.0 seconds: 12342.9 times as fast; for 3.0 seconds of them an answer from outside was waited for"
        );
    }
}
