use std::{future::Future, pin::Pin};

use futures_util::future::{AbortHandle, Abortable};
use tokio::{runtime::Builder, sync::mpsc, task::LocalSet};

type Job = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()>>> + Send>;

pub struct Worker(mpsc::UnboundedSender<Job>);

impl Worker {
    pub fn new() -> std::io::Result<Self> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let (send, mut receive) = mpsc::unbounded_channel::<Job>();
        // Some yamu futures keep non-Send form encoders while awaiting the response.
        // Poll these futures on the same thread, away from the window.
        std::thread::Builder::new()
            .name("music-service".into())
            .spawn(move || {
                LocalSet::new().block_on(&runtime, async move {
                    while let Some(job) = receive.recv().await {
                        tokio::task::spawn_local(job());
                    }
                });
            })?;
        Ok(Self(send))
    }

    pub fn spawn<F>(&self, future: impl FnOnce() -> F + Send + 'static) -> AbortHandle
    where
        F: Future<Output = ()> + 'static,
    {
        let (abort, registration) = AbortHandle::new_pair();
        let job = move || -> Pin<Box<dyn Future<Output = ()>>> {
            Box::pin(async move {
                let _ = Abortable::new(future(), registration).await;
            })
        };
        let _ = self.0.send(Box::new(job));
        abort
    }
}
