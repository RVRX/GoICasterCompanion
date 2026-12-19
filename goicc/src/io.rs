//! One background thread that does all file and network I/O, in the order it was asked for (so
//! `Timer.txt` writes never land out of order), and hands results back to the UI thread.

use std::sync::mpsc;

use rune::{AppHandle, Tx};

use crate::state::State;

type Job = Box<dyn FnOnce(&Reply) + Send>;

/// Sends results from the worker back to the app's state.
pub struct Reply(Option<AppHandle<State>>);

impl Reply {
    pub fn send(&self, f: impl FnOnce(&mut State, &mut Tx) + Send + 'static) {
        if let Some(h) = &self.0 {
            h.update(f);
        }
    }
}

pub struct Io {
    jobs: Option<mpsc::Sender<Job>>,
}

impl Io {
    pub fn start(handle: AppHandle<State>) -> Io {
        let (send, recv) = mpsc::channel::<Job>();
        let reply = Reply(Some(handle));
        std::thread::Builder::new()
            .name("goicc io".into())
            .spawn(move || {
                for job in recv {
                    job(&reply);
                }
            })
            .expect("couldn't start the I/O thread");
        Io { jobs: Some(send) }
    }

    /// Runs jobs right away on the calling thread and drops their replies: for headless tests and
    /// snapshots, which have no app handle.
    pub fn inline() -> Io {
        Io { jobs: None }
    }

    pub fn run(&self, job: impl FnOnce(&Reply) + Send + 'static) {
        match &self.jobs {
            Some(jobs) => {
                let _ = jobs.send(Box::new(job));
            }
            None => job(&Reply(None)),
        }
    }
}
