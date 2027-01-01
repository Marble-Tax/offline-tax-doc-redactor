//! Names the form a page belongs to, and the boxes on it that must hold
//! personal data, so that a box we failed to read is noticed and not skipped.
//!
//! Digital forms print their own name, so this needs no model. Pages that
//! match nothing still get the general label, pattern and model passes.

use crate::page::Page;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

pub struct Form {
    pub name: &'static str,
    /// Every pattern must appear on the page.
    all: Vec<Regex>,
    /// Box name and the printed label that identifies it.
    pub required: Vec<(&'static str, Regex)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Found,
    /// Nothing typed there.
    Empty,
    /// Something is there, but it does not look like what belongs there.
    Unread,
    /// The box's printed label is not on the page.
    NoLabel,
}

#[derive(Clone, Debug, Serialize)]
pub struct BoxCheck {
    pub name: &'static str,
    pub state: State,
}

#[derive(Clone, Debug, Serialize)]
pub struct Classified {
    pub form: &'static str,
    pub boxes: Vec<BoxCheck>,
}

/// A labelled space seen by the form rules.
pub struct Seen {
    pub label: String,
    pub words: usize,
    pub taken: bool,
}

static FORMS: LazyLock<Vec<Form>> = LazyLock::new(|| {
    type Row = (&'static str, &'static [&'static str], &'static [(&'static str, &'static str)]);
    // Most specific first.
    let table: &[Row] = &[
        ("W-2", &[r"\bw-2\b", r"wage and tax statement|wages, tips"], &[
            ("employee SSN", r"^employee's (?:social|ssn)"),
            ("employer EIN", r"^employer(?:'s)? (?:identification|id) number"),
            ("employer name and address", r"^employer's name"),
            ("employee name", r"^employee's (?:first )?name"),
        ]),
        ("Schedule K-1 (1065)", &[r"schedule k-1", r"form 1065"], &[
            ("partnership EIN", r"^partnership's employer"),
            ("partnership name and address", r"^partnership's name"),
            ("partner SSN or TIN", r"^partner's (?:ssn|identifying)"),
            ("partner name and address", r"^(?:partner's )?name, address"),
        ]),
        ("Schedule K-1 (1120-S)", &[r"schedule k-1", r"form 1120-?s"], &[
            ("corporation EIN", r"^corporation's employer"),
            ("corporation name and address", r"^corporation's name"),
            ("shareholder SSN or TIN", r"^shareholder's (?:ssn|identifying)"),
            ("shareholder name and address", r"^shareholder's name"),
        ]),
        ("Schedule K-1 (1041)", &[r"schedule k-1", r"form 1041"], &[
            ("estate or trust EIN", r"^estate's or trust's employer"),
            ("estate or trust name", r"^estate's or trust's name"),
            ("beneficiary SSN or TIN", r"^beneficiary's identifying"),
            ("beneficiary name and address", r"^beneficiary's name"),
        ]),
        ("1098", &[r"\b1098\b", r"mortgage interest", r"borrower's name"], &[
            ("lender name and address", r"^(?:recipient's/)?lender's name"),
            ("borrower TIN", r"borrower's (?:tin|identification)"),
            ("borrower name", r"borrower's name"),
        ]),
        ("1099", &[r"\b1099-?[a-z]*\b", r"recipient's name", r"payer's"], &[
            ("payer name and address", r"^payer's name"),
            ("payer TIN", r"^payer's (?:tin|federal)"),
            ("recipient TIN", r"^recipient's (?:tin|identification)"),
            ("recipient name", r"^recipient's name"),
        ]),
        ("8879", &[r"form 8879|\b8879\b", r"taxpayer's name", r"signature authorization"], &[
            ("taxpayer name", r"^taxpayer's name"),
        ]),
        ("T4", &[r"\bt4\b", r"statement of remuneration|rémunération payée"], &[
            ("employer name", r"^employer's name"),
            ("SIN", r"social insurance|assurance sociale"),
            ("employee name and address", r"^employee's name"),
        ]),
        ("T4A", &[r"\bt4a\b", r"recipient's name|nom et adresse du bénéficiaire"], &[
            ("payer name", r"^payer's name"),
            ("SIN", r"social insurance|assurance sociale"),
            ("recipient name and address", r"^recipient's name"),
        ]),
        ("T5013", &[r"\bt5013\b", r"partner"], &[
            ("partnership name", r"^(?:filer|partnership)'s name"),
            ("partner number", r"^partner(?:'s)? identification"),
            ("partner name and address", r"^partner's name"),
        ]),
        ("T5", &[r"\bt5\b", r"investment income|revenus de placement"], &[
            ("payer name and address", r"^payer's name"),
            ("recipient number", r"^recipient identification"),
            ("recipient name and address", r"^recipient's name"),
        ]),
        ("T3", &[r"\bt3\b", r"trust income|revenus de fiducie"], &[
            ("trust name and address", r"^trust's name"),
            ("recipient number", r"^recipient identification"),
            ("recipient name and address", r"^recipient's name"),
        ]),
        ("T2", &[r"\bt2\b", r"corporation income tax return"], &[
            ("business number", r"^business number"),
            ("corporation name", r"^corporation's name"),
        ]),
        ("T1", &[r"\bt1\b|t1 general", r"income tax and benefit return", r"first name"], &[
            ("first name", r"^first name"),
            ("SIN", r"social insurance"),
            ("date of birth", r"^date of birth"),
        ]),
        ("1040 Schedule C", &[r"schedule c\b", r"name of proprietor"], &[
            ("proprietor name", r"^name of proprietor"),
            ("SSN", r"^social security number"),
        ]),
        ("1120-S", &[r"1120-?s\b", r"income tax return for an s corporation"], &[
            ("EIN", r"^employer identification number"),
        ]),
        ("1040", &[r"\b1040\b", r"your first name and (?:middle )?initial"], &[
            ("your name", r"^your first name"),
            ("your SSN", r"^your social security"),
            ("home address", r"^home address"),
        ]),
    ];
    let re = |p: &str| Regex::new(&format!("(?i){}", p.replace(' ', " +"))).unwrap();
    table
        .iter()
        .map(|(name, all, req)| Form { name, all: all.iter().map(|p| re(p)).collect(), required: req.iter().map(|(n, p)| (*n, re(p))).collect() })
        .collect()
});

pub fn classify(p: &Page) -> Option<&'static Form> {
    FORMS.iter().find(|f| f.all.iter().all(|r| r.is_match(&p.hay)))
}

pub fn check(form: &Form, seen: &[Seen]) -> Classified {
    let boxes = form
        .required
        .iter()
        .map(|(name, re)| {
            let hits: Vec<&Seen> = seen.iter().filter(|s| re.is_match(&s.label)).collect();
            let state = if hits.is_empty() {
                State::NoLabel
            } else if hits.iter().any(|h| h.taken) {
                State::Found
            } else if hits.iter().any(|h| h.words > 0) {
                State::Unread
            } else {
                State::Empty
            };
            BoxCheck { name, state }
        })
        .collect();
    Classified { form: form.name, boxes }
}

impl Classified {
    /// A form with nothing filled in is just a blank copy. Once anything is
    /// filled, every required box has to be accounted for.
    pub fn incomplete(&self) -> bool {
        let found = self.boxes.iter().any(|b| b.state == State::Found);
        self.boxes.iter().any(|b| b.state == State::Unread) || found && self.boxes.iter().any(|b| b.state != State::Found)
    }
}
