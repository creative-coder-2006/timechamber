//! The time control of machines, as the worker passes it on: each machine's vmm listens for it at a socket beside that of
//! its orders, and takes one line for each order and answers it with one. The first machine's leads the others'.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc::error::TrySendError;
use tokio_stream::{Stream, StreamExt};
use tonic::Status;
use virtax_machine::proto::{
    SkipAnswer, SkipOrder, SkipRequest, SkipStart, skip_order, skip_request,
};

/// How long a vmm that controls nobody's time takes to say so, at most.
const HERE: Duration = Duration::from_millis(500);

pub struct Time {
    said: Lines<BufReader<OwnedReadHalf>>,
    orders: OwnedWriteHalf,
}

fn gone() -> Status {
    Status::unavailable(
        "the machine's time control is gone: the machine has stopped, or its vmm has",
    )
}

impl Time {
    /// The control of the time that the machines share whose vmms listen for orders at `sockets`.
    pub async fn of(start: &SkipStart, sockets: &[PathBuf]) -> Result<Self, Status> {
        let at: Vec<PathBuf> = sockets
            .iter()
            .map(|socket| socket.with_extension("time"))
            .collect();
        let first = at
            .first()
            .ok_or_else(|| Status::invalid_argument("no machine is named"))?;
        let machine = start.machines.first().map_or("", String::as_str);
        let stream = UnixStream::connect(first).await.map_err(|_| {
            Status::failed_precondition(format!(
                "the time of machine {machine} cannot be controlled: it was started by a vmm that does not know how"
            ))
        })?;
        let (said, orders) = stream.into_split();
        let mut time = Self {
            said: BufReader::new(said).lines(),
            orders,
        };
        tokio::time::timeout(HERE, time.ask("here"))
            .await
            .map_err(|_| {
                Status::failed_precondition(format!(
                    "somebody else controls the time of machine {machine} right now"
                ))
            })??;
        let whole = if start.whole_calls { " whole" } else { "" };
        time.ask(&format!("patience {}{whole}", start.patience.unwrap_or(0)))
            .await?;
        let others: Vec<_> = at
            .iter()
            .skip(1)
            .map(|at| at.display().to_string())
            .collect();
        if !others.is_empty() {
            time.ask(&format!("with {}", others.join(" "))).await?;
        }
        Ok(time)
    }

    async fn ask(&mut self, order: &str) -> Result<SkipAnswer, Status> {
        say(&mut self.orders, order).await?;
        heard(&mut self.said).await
    }

    /// Does the orders of `asked`, and answers each once in turn. The machines go on by themselves as soon as whoever
    /// asked is gone, since that drops this.
    pub fn answers(
        self,
        mut asked: impl Stream<Item = Result<SkipRequest, Status>> + Send + Unpin + 'static,
    ) -> impl Stream<Item = Result<SkipAnswer, Status>> + Send + 'static {
        let Self {
            mut said,
            mut orders,
        } = self;
        let (send, answers) = tokio::sync::mpsc::channel(4);
        tokio::spawn(async move {
            // Orders that were passed on and not answered yet; and whether more may come.
            let (mut open, mut more) = (0u32, true);
            while more || open > 0 {
                let answer = tokio::select! {
                    asked = asked.next(), if more => match asked {
                        Some(Ok(SkipRequest { request: Some(skip_request::Request::Order(order)) })) => {
                            open += 1;
                            match line(&order) {
                                Some(line) => match say(&mut orders, &line).await {
                                    Ok(()) => continue,
                                    Err(status) => Err(status),
                                },
                                None => Err(Status::invalid_argument("an order says nothing")),
                            }
                        }
                        Some(Ok(_)) => Err(Status::invalid_argument("the machines are named once, first")),
                        Some(Err(_)) => return,
                        None => {
                            more = false;
                            continue;
                        }
                    },
                    answer = heard(&mut said), if open > 0 => {
                        open -= u32::from(answer.as_ref().is_ok_and(|answer| answer.done));
                        answer
                    }
                    () = send.closed() => return,
                };
                let over = match answer {
                    // How far they are is for whoever listens. One that does not just now, such as a program that was
                    // stopped with ctrl-z, misses it: if the vmm had to wait until it is heard, so had the machines.
                    Ok(far) if !far.done => {
                        matches!(send.try_send(Ok(far)), Err(TrySendError::Closed(_)))
                    }
                    last => {
                        let failed = last.is_err();
                        send.send(last).await.is_err() || failed
                    }
                };
                if over {
                    return;
                }
            }
        });
        tokio_stream::wrappers::ReceiverStream::new(answers)
    }
}

fn line(order: &SkipOrder) -> Option<String> {
    Some(match order.order.as_ref()? {
        skip_order::Order::Live(span) => format!("live {span} tell"),
        skip_order::Order::Wait(span) => format!("real {span} tell"),
        skip_order::Order::StandStill(_) => "hold".into(),
        skip_order::Order::GoOn(_) => "free".into(),
    })
}

async fn say(orders: &mut OwnedWriteHalf, line: &str) -> Result<(), Status> {
    orders
        .write_all(format!("{line}\n").as_bytes())
        .await
        .map_err(|_| gone())
}

/// What the vmm says next. Can be left and begun again: what was read of a line is kept.
async fn heard(said: &mut Lines<BufReader<OwnedReadHalf>>) -> Result<SkipAnswer, Status> {
    let line = said
        .next_line()
        .await
        .map_err(|_| gone())?
        .ok_or_else(gone)?;
    match line.split_once(' ').unwrap_or((line.as_str(), "")) {
        // "so" is how far it is, and "ok" that it is done.
        (word @ ("so" | "ok"), numbers) => {
            let mut numbers = numbers.split(' ').map(|word| word.parse().unwrap_or(0));
            let mut next = || numbers.next().unwrap_or(0);
            Ok(SkipAnswer {
                lived: next(),
                took: next(),
                leaps: next(),
                waited: next(),
                done: word == "ok",
            })
        }
        (_, why) => Err(Status::failed_precondition(why.to_owned())),
    }
}

#[cfg(test)]
#[path = "skip_tests.rs"]
mod tests;
