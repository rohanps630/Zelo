//! Drive the real worker independently of the virtual paint clock.
use std::time::{Duration, Instant};

use super::harness::{at_page, missing};
use zelo::app::Runtime;
use zelo::catalog::{Catalog, CatalogJob, PageId};
use zelo_core::Size;
use zelo_harness::{Agent, HarnessError, HarnessTarget};

type WorkerAgent = Agent<Runtime<Catalog>>;

/// A normal click waits for two clean frames immediately. The worker can
/// re-enable the hovered button midway through that wait and restart its
/// transition, or it can still be running when the first transition ends.
pub(super) fn start(agent: &mut WorkerAgent) -> Result<(), HarnessError> {
    let point = agent
        .label_center("Start worker")
        .ok_or_else(|| missing("Start worker"))?;
    agent.target_mut().pointer_move(point);
    agent.target_mut().pointer_down(point);
    agent.target_mut().pointer_up(point);
    Ok(())
}

pub(super) fn wait_for_completion(
    agent: &mut WorkerAgent,
    timeout: Duration,
) -> Result<(), HarnessError> {
    let deadline = Instant::now() + timeout;
    while !agent.target().app().worker_finished() {
        assert!(
            Instant::now() < deadline,
            "worker did not finish within {timeout:?}"
        );
        agent.frame();
        if let Some(error) = agent.target().terminal_frame_error() {
            return Err(HarnessError::RuntimeFailure(error));
        }
        if !agent.target().app().worker_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    // Only the final button state gets a paint-settlement budget.
    agent.wait_until_quiescent(8)?;
    Ok(())
}

#[test]
fn worker_start_does_not_spend_the_paint_budget() -> Result<(), HarnessError> {
    let mut agent = at_page(PageId::Worker, true, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let before = agent.frames();
    start(&mut agent)?;
    assert_eq!(agent.frames(), before);
    wait_for_completion(&mut agent, Duration::from_secs(10))?;
    assert_eq!(agent.target().app().worker_done(), 5);
    assert!(!agent.frame());
    Ok(())
}

#[test]
fn late_worker_completion_settles_the_reenabled_button() -> Result<(), HarnessError> {
    let mut agent = at_page(PageId::Worker, true, Size::new(1280.0, 900.0), 1.0);
    agent.wait_until_quiescent(8)?;
    let point = agent
        .label_center("Start worker")
        .ok_or_else(|| missing("Start worker"))?;
    agent.target_mut().pointer_move(point);
    // Replay real messages without a thread. Finish on frame 5, after the
    // disabled button has already painted four transition frames.
    let sender = agent.target().wakeup_sender();
    sender.send(CatalogJob::Progress { done: 4, total: 5 });
    for _ in 0..4 {
        assert!(agent.frame());
    }
    assert_eq!(agent.target().app().worker_done(), 4);
    assert!(!agent.target().app().worker_finished());
    sender.send(CatalogJob::Finished { items: 5 });
    wait_for_completion(&mut agent, Duration::from_secs(10))?;
    assert!(agent.target().app().worker_finished());
    assert!(agent.is_quiescent());
    assert!(!agent.frame());
    Ok(())
}
