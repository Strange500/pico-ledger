use alloc::{format, string::String};
use bip39::Language;
use zeroize::Zeroize;

use crate::signals::Message;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Letter(u8),
    Word(u16),
    Undo,
    Previous,
    Cancel,
}

#[cfg(test)]
pub(crate) fn enter_word(word: &str, previous: bool) -> alloc::vec::Vec<Message> {
    let mut picker = WordPicker::default();
    let mut events = alloc::vec::Vec::new();
    let index = Language::English.find_word(word).unwrap();
    loop {
        let (choices, len) = picker.choices(previous);
        let target = Choice::Word(index);
        let choice = choices[..len]
            .iter()
            .position(|choice| *choice == target)
            .or_else(|| {
                let letter = Choice::Letter(word.as_bytes()[picker.length]);
                choices[..len].iter().position(|choice| *choice == letter)
            })
            .unwrap();
        for _ in 0..choice {
            events.push(Message::Next);
            assert!(picker.update(Message::Next, previous).is_none());
        }
        events.push(Message::Select);
        if let Some(WordInput::Picked(result)) = picker.update(Message::Select, previous) {
            assert_eq!(result, index);
            return events;
        }
    }
}

#[test]
fn enter_each_english_word_with_at_most_four_letters() {
    for word in Language::English.word_list() {
        let events = enter_word(word, true);
        assert!(
            events
                .iter()
                .filter(|event| **event == Message::Select)
                .count()
                <= 5
        );
    }
}

pub(super) enum WordInput {
    Picked(u16),
    Previous,
    Cancel,
}

#[derive(Default)]
pub(super) struct WordPicker {
    prefix: [u8; 4],
    length: usize,
    selected: usize,
}

impl Drop for WordPicker {
    fn drop(&mut self) {
        self.prefix.zeroize();
    }
}

pub(super) fn english_word(index: u16) -> &'static str {
    Language::English.word_list()[usize::from(index)]
}

impl WordPicker {
    fn prefix(&self) -> &str {
        core::str::from_utf8(&self.prefix[..self.length]).unwrap_or_default()
    }

    fn choices(&self, previous: bool) -> ([Choice; 30], usize) {
        let wordlist = Language::English.word_list();
        let prefix = self.prefix();
        let first = wordlist.partition_point(|word| *word < prefix);
        let tail = &wordlist[first..];
        let mut choices = [Choice::Cancel; 30];
        let mut len = 0;
        if tail.first().is_some_and(|word| word.starts_with(prefix)) {
            if !tail.get(1).is_some_and(|next| next.starts_with(prefix)) {
                choices[len] = Choice::Word(first as u16);
                len += 1;
            } else {
                let mut last_letter = None;
                for (offset, candidate) in tail.iter().enumerate() {
                    if !candidate.starts_with(prefix) {
                        break;
                    }
                    match candidate.as_bytes().get(self.length).copied() {
                        None => {
                            choices[len] = Choice::Word((first + offset) as u16);
                            len += 1;
                        }
                        Some(letter)
                            if Some(letter) != last_letter && self.length < self.prefix.len() =>
                        {
                            last_letter = Some(letter);
                            choices[len] = Choice::Letter(letter);
                            len += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        if self.length > 0 {
            choices[len] = Choice::Undo;
            len += 1;
        }
        if previous {
            choices[len] = Choice::Previous;
            len += 1;
        }
        choices[len] = Choice::Cancel;
        (choices, len + 1)
    }

    pub(super) fn selection(&self, previous: bool) -> (String, &'static str) {
        let (choices, _) = self.choices(previous);
        match choices[self.selected] {
            Choice::Letter(letter) => (
                format!("{}{}_", self.prefix(), char::from(letter)),
                "Pick next letter",
            ),
            Choice::Word(index) => (String::from(english_word(index)), "Confirm full word"),
            Choice::Undo => (String::from("Undo letter"), "Remove last letter"),
            Choice::Previous => (String::from("Prev word"), "Re-enter prev word"),
            Choice::Cancel => (String::from("Cancel"), "Leave word entry"),
        }
    }

    pub(super) fn update(&mut self, message: Message, previous: bool) -> Option<WordInput> {
        let (choices, len) = self.choices(previous);
        match message {
            Message::Next => self.selected = (self.selected + 1) % len,
            Message::Back => self.selected = (self.selected + len - 1) % len,
            Message::Select => match choices[self.selected] {
                Choice::Letter(letter) => {
                    self.prefix[self.length] = letter;
                    self.length += 1;
                    self.selected = 0;
                }
                Choice::Undo => {
                    self.length -= 1;
                    self.prefix[self.length] = 0;
                    self.selected = 0;
                }
                Choice::Word(index) => return Some(WordInput::Picked(index)),
                Choice::Previous => return Some(WordInput::Previous),
                Choice::Cancel => return Some(WordInput::Cancel),
            },
            _ => {}
        }
        None
    }
}
