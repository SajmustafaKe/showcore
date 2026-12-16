//! Audience questions and polls: phones on the local network send questions and votes through the
//! remote server's `/ask` page; the operator picks what goes on the screen. In memory only, so a
//! restart starts clean.

use serde::Serialize;
use showcore_protocol::PollView;
use std::{collections::HashSet, sync::Mutex};

const MAX_QUESTIONS: usize = 200;
const MAX_PENDING_PER_PHONE: usize = 3;
const MAX_TEXT: usize = 300;

#[derive(Clone, Serialize)]
pub struct Question {
    pub id: u64,
    pub text: String,
    #[serde(skip)]
    phone: String,
}

struct Poll {
    question: String,
    options: Vec<(String, u32)>,
    open: bool,
    voted: HashSet<String>,
}

/// What the audience output is showing from here, on top of the service.
#[derive(Clone, Default, PartialEq)]
pub enum Shown {
    #[default]
    Nothing,
    Question(String),
    Poll,
}

#[derive(Default)]
struct Data {
    questions: Vec<Question>,
    next_id: u64,
    poll: Option<Poll>,
    shown: Shown,
}

#[derive(Default)]
pub struct Audience(Mutex<Data>);

#[derive(Serialize)]
pub struct Overview {
    pub questions: Vec<Question>,
    pub poll: Option<PollOverview>,
    pub showing: &'static str,
}

#[derive(Serialize)]
pub struct PollOverview {
    pub question: String,
    pub options: Vec<(String, u32)>,
    pub open: bool,
}

impl Audience {
    /// Files a question from `phone` (any stable id the page makes up).
    pub fn ask(&self, phone: &str, text: &str) -> Result<(), &'static str> {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err("empty");
        }
        let text: String = text.chars().take(MAX_TEXT).collect();
        let mut d = self.0.lock().unwrap();
        let mine = d.questions.iter().filter(|q| q.phone == phone).count();
        if mine >= MAX_PENDING_PER_PHONE || d.questions.len() >= MAX_QUESTIONS {
            return Err("too many");
        }
        d.next_id += 1;
        let id = d.next_id;
        d.questions.push(Question {
            id,
            text,
            phone: phone.to_string(),
        });
        Ok(())
    }

    pub fn remove(&self, id: u64) {
        let mut d = self.0.lock().unwrap();
        d.questions.retain(|q| q.id != id);
    }

    /// Puts a question on the screen; false when it is gone.
    pub fn show_question(&self, id: u64) -> bool {
        let mut d = self.0.lock().unwrap();
        let Some(q) = d.questions.iter().find(|q| q.id == id) else {
            return false;
        };
        d.shown = Shown::Question(q.text.clone());
        true
    }

    pub fn start_poll(&self, question: &str, options: Vec<String>) -> Result<(), &'static str> {
        let options: Vec<(String, u32)> = options
            .into_iter()
            .map(|o| o.trim().chars().take(80).collect::<String>())
            .filter(|o| !o.is_empty())
            .map(|o| (o, 0))
            .collect();
        let question: String = question.trim().chars().take(200).collect();
        if question.is_empty() || !(2..=8).contains(&options.len()) {
            return Err("a poll needs a question and 2 to 8 options");
        }
        self.0.lock().unwrap().poll = Some(Poll {
            question,
            options,
            open: true,
            voted: HashSet::new(),
        });
        Ok(())
    }

    pub fn close_poll(&self) {
        if let Some(p) = self.0.lock().unwrap().poll.as_mut() {
            p.open = false;
        }
    }

    pub fn end_poll(&self) {
        let mut d = self.0.lock().unwrap();
        d.poll = None;
        if d.shown == Shown::Poll {
            d.shown = Shown::Nothing;
        }
    }

    /// One vote per phone while the poll is open. Returns whether it counted.
    pub fn vote(&self, phone: &str, option: usize) -> bool {
        let mut d = self.0.lock().unwrap();
        let Some(p) = d.poll.as_mut().filter(|p| p.open) else {
            return false;
        };
        if option >= p.options.len() || !p.voted.insert(phone.to_string()) {
            return false;
        }
        p.options[option].1 += 1;
        true
    }

    /// Puts the poll and its live tally on the screen; false when there is none.
    pub fn show_poll(&self) -> bool {
        let mut d = self.0.lock().unwrap();
        if d.poll.is_none() {
            return false;
        }
        d.shown = Shown::Poll;
        true
    }

    pub fn hide(&self) {
        self.0.lock().unwrap().shown = Shown::Nothing;
    }

    pub fn shown(&self) -> Shown {
        self.0.lock().unwrap().shown.clone()
    }

    pub fn poll_view(&self) -> Option<PollView> {
        let d = self.0.lock().unwrap();
        d.poll.as_ref().map(|p| PollView {
            question: p.question.clone(),
            options: p.options.clone(),
        })
    }

    /// What the audience page offers: the question text and options while the poll is open.
    pub fn public_poll(&self) -> Option<(String, Vec<String>)> {
        let d = self.0.lock().unwrap();
        d.poll.as_ref().filter(|p| p.open).map(|p| {
            (
                p.question.clone(),
                p.options.iter().map(|o| o.0.clone()).collect(),
            )
        })
    }

    pub fn overview(&self) -> Overview {
        let d = self.0.lock().unwrap();
        Overview {
            questions: d.questions.clone(),
            poll: d.poll.as_ref().map(|p| PollOverview {
                question: p.question.clone(),
                options: p.options.clone(),
                open: p.open,
            }),
            showing: match d.shown {
                Shown::Nothing => "nothing",
                Shown::Question(_) => "question",
                Shown::Poll => "poll",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_gets_a_few_questions_and_blank_ones_are_refused() {
        let a = Audience::default();
        assert_eq!(a.ask("p1", "   "), Err("empty"));
        for i in 0..3 {
            assert!(a.ask("p1", &format!("why {i}?")).is_ok());
        }
        assert_eq!(a.ask("p1", "one more"), Err("too many"));
        assert!(a.ask("p2", "  spaced   out  ").is_ok());
        assert_eq!(a.overview().questions.last().unwrap().text, "spaced out");
    }

    #[test]
    fn a_phone_votes_once_and_only_while_the_poll_is_open() {
        let a = Audience::default();
        assert!(!a.vote("p1", 0));
        assert!(a.start_poll("Pick", vec!["A".into(), "B".into()]).is_ok());
        assert!(a.vote("p1", 1));
        assert!(!a.vote("p1", 0));
        assert!(!a.vote("p2", 9));
        assert!(a.vote("p2", 0));
        a.close_poll();
        assert!(!a.vote("p3", 0));
        let tally = a.poll_view().unwrap().options;
        assert_eq!(tally, vec![("A".into(), 1), ("B".into(), 1)]);
        assert!(a.public_poll().is_none());
    }

    #[test]
    fn polls_need_a_question_and_two_to_eight_options() {
        let a = Audience::default();
        assert!(a.start_poll("", vec!["A".into(), "B".into()]).is_err());
        assert!(a.start_poll("Q", vec!["A".into(), " ".into()]).is_err());
        assert!(
            a.start_poll("Q", (0..9).map(|i| i.to_string()).collect())
                .is_err()
        );
    }

    #[test]
    fn ending_the_poll_takes_it_off_the_screen() {
        let a = Audience::default();
        a.start_poll("Q", vec!["A".into(), "B".into()]).unwrap();
        assert!(a.show_poll());
        a.end_poll();
        assert!(a.shown() == Shown::Nothing);
        assert!(!a.show_poll());
    }
}
