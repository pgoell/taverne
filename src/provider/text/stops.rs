use std::collections::VecDeque;
use std::pin::Pin;

use futures_util::{Stream, StreamExt};

use crate::provider::backend::{Event, Finish};
use crate::provider::error::ProviderError;

type Inner = Pin<Box<dyn Stream<Item = Result<Event, ProviderError>> + Send>>;

/// Ends the completion at the first stop string, as SillyTavern's
/// `cleanUpMessage` does. A server given `stop` should stop on its own, and
/// several keep writing anyway: a stop string the model uses for the next
/// speaker's turn would otherwise reach the chat.
///
/// Text that could still grow into a stop string is held back until the next
/// chunk decides it, so a stop string split across chunks is caught too.
pub(crate) fn cut(
    events: impl Stream<Item = Result<Event, ProviderError>> + Send + 'static,
    stops: Vec<String>,
) -> impl Stream<Item = Result<Event, ProviderError>> + Send {
    let mut cut = Cut {
        events: Box::pin(events),
        stops,
        held: String::new(),
        ready: VecDeque::new(),
        done: false,
    };
    cut.stops.retain(|stop| !stop.is_empty());
    futures_util::stream::unfold(cut, |mut cut| async move {
        let event = cut.pop().await?;
        Some((event, cut))
    })
}

struct Cut {
    events: Inner,
    stops: Vec<String>,
    held: String,
    ready: VecDeque<Result<Event, ProviderError>>,
    done: bool,
}

impl Cut {
    async fn pop(&mut self) -> Option<Result<Event, ProviderError>> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Some(event);
            }
            if self.done {
                return None;
            }
            self.step().await;
        }
    }

    async fn step(&mut self) {
        let Some(event) = self.events.next().await else {
            self.flush();
            self.done = true;
            return;
        };
        match event {
            Ok(Event::Text(text)) => self.text(&text),
            Ok(event) => {
                self.flush();
                self.done = matches!(event, Event::Finish(_));
                self.ready.push_back(Ok(event));
            }
            Err(error) => {
                self.flush();
                self.ready.push_back(Err(error));
                self.done = true;
            }
        }
    }

    fn text(&mut self, text: &str) {
        self.held.push_str(text);
        if let Some(at) = self.hit() {
            let said: String = self.held.drain(..at).collect();
            self.held.clear();
            self.say(said);
            self.ready.push_back(Ok(Event::Finish(Finish::Stop)));
            self.done = true;
            return;
        }
        let keep = self.held.len() - partial(&self.held, &self.stops);
        let said: String = self.held.drain(..keep).collect();
        self.say(said);
    }

    /// Where the earliest stop string starts.
    fn hit(&self) -> Option<usize> {
        self.stops
            .iter()
            .filter_map(|stop| self.held.find(stop.as_str()))
            .min()
    }

    fn flush(&mut self) {
        let held = std::mem::take(&mut self.held);
        self.say(held);
    }

    fn say(&mut self, text: String) {
        if !text.is_empty() {
            self.ready.push_back(Ok(Event::Text(text)));
        }
    }
}

/// How many bytes at the end of `held` begin a stop string, and so cannot be
/// handed out yet.
fn partial(held: &str, stops: &[String]) -> usize {
    held.char_indices()
        .map(|(at, _)| &held[at..])
        .find(|tail| stops.iter().any(|stop| stop.starts_with(*tail)))
        .map_or(0, str::len)
}
