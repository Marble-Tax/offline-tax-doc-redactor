//! Pattern rules: things recognisable from the text alone.

use crate::page::Page;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Person,
    Company,
    Ssn,
    Ein,
    /// Canadian social insurance number.
    Sin,
    /// Canadian business number, with or without its program account.
    Bn,
    Address,
    Email,
    Phone,
    Account,
    Birthdate,
    Id,
    Url,
    Secret,
    Date,
    Custom,
}

impl Category {
    pub const ALL: [Category; 16] = {
        use Category::*;
        [Person, Company, Ssn, Ein, Sin, Bn, Address, Email, Phone, Account, Birthdate, Id, Url, Secret, Date, Custom]
    };
    /// Government identifiers, which share one matching scheme.
    pub fn is_tin(self) -> bool {
        matches!(self, Category::Ssn | Category::Ein | Category::Sin | Category::Bn)
    }
    pub fn tag(self) -> &'static str {
        use Category::*;
        match self {
            Person => "PERSON",
            Company => "COMPANY",
            Ssn => "SSN",
            Ein => "EIN",
            Sin => "SIN",
            Bn => "BN",
            Address => "ADDRESS",
            Email => "EMAIL",
            Phone => "PHONE",
            Account => "ACCOUNT",
            Birthdate => "DOB",
            Id => "ID",
            Url => "URL",
            Secret => "SECRET",
            Date => "DATE",
            Custom => "REDACTED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    // Ascending priority when spans overlap.
    Model,
    Propagated,
    Pattern,
    Form,
    User,
}

#[derive(Clone, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub cat: Category,
    pub src: Source,
    /// The complete value when the span shows only part of it, e.g. the
    /// "first name" box of a person whose surname sits in another box.
    pub full: Option<String>,
}

impl Span {
    pub fn new(start: usize, end: usize, cat: Category, src: Source) -> Self {
        Span { start, end, cat, src, full: None }
    }
}

macro_rules! re {
    ($($name:ident = $pat:expr;)*) => { $(pub(crate) static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());)* };
}

const STATES: &str = "A[KLRZ]|C[AOT]|D[CE]|FL|GA|HI|I[ADLN]|K[SY]|LA|M[ADEINOST]|N[CDEHJMVY]|O[HKR]|P[AR]|RI|S[CD]|T[NX]|UT|V[AT]|W[AIVY]";

const PROVINCES: &str = "AB|BC|MB|N[BLSTU]|ON|PE|Q[CU]|PQ|SK|YT|Alberta|British Columbia|Manitoba|New Brunswick|Newfoundland(?: and Labrador)?|Nova Scotia|Nunavut|Ontario|Prince Edward Island|Quebec|Québec|Saskatchewan|Yukon|Northwest Territories";

re! {
    SIN = r"\b\d{3}([ -])\d{3}[ -]\d{3}\b";
    SIN_CONTEXT = r"(?i)\b(?:sin|nas|social insurance (?:number|no\.?|#)|assurance sociale)\b[^\n\d]{0,20}(\d{3}[ -]?\d{3}[ -]?\d{3})\b";
    SIN_MASKED = r"(?i)(?:[x*•#]{3}[ -]?){2}\d{3}\b";
    BN = r"\b\d{5} ?\d{4} ?R[CMPRTZ] ?\d{4}\b";
    BN_CONTEXT = r"(?i)\b(?:bn|business (?:number|no\.?|#)|(?:gst|hst|gst/hst|tps|tvh|tps/tvh|qst|tvq|pst)(?: registration)?(?: (?:number|no\.?|#))?|numéro d'entreprise|neq)(?: \(bn\))?[ :#.]{1,6}(\d{5} ?\d{4}(?: ?[RT][A-Z] ?\d{4})?|\d{10}(?: ?TQ ?\d{4})?)\b";
    TRUST_ACCOUNT = r"\bT-?\d{2}-?\d{4}-?\d{2}\b";
    POSTAL = r"(?i)\b[abceghj-nprstvxy]\d[abceghj-nprstv-z][ -]?\d[abceghj-nprstv-z]\d\b";
    CITY_POSTAL = &format!(r"\b(?:[A-ZÉÈÎ][\w.'-]* ){{0,3}}[A-ZÉÈÎ][\w.'-]*,? \(?(?:{PROVINCES})\)?\.?,? +[A-Za-z]\d[A-Za-z][ -]?\d[A-Za-z]\d\b");
    RUE = r"(?i)\b\d{1,6}[a-z]?,? (?:rue|boul\.?|boulevard|av\.?|avenue|ch\.?|chemin|montée|rang|côte|place|allée|terrasse)(?: (?:de|du|des|la|le|les|l'))* [A-ZÀ-Ü0-9][\w.'-]*(?:[ -][A-ZÀ-Ü][\w.'-]*){0,3}(?:,? *(?:app|apt|bureau|unité|suite)\.? *#?[a-z0-9-]+)?";
    RURAL = r"\b(?:R\.?R\.? ?#? ?\d{1,3}|C\.?P\.? \d{2,6}|case postale \d+)\b";
    TRANSIT = r"\b(\d{5}[- ]\d{3}[- ]\d{7,12})\b";
    SSN = r"\b\d{3}-\d{2}-\d{4}\b|\b\d{3} \d{2} \d{4}\b";
    SSN_MASKED = r"(?i)[x*•#]{3}[- ]?[x*•#]{2}[- ]?\d{4}\b";
    EIN = r"\b\d{2}-\d{7}\b";
    // Comb fields: one digit per box.
    COMB = r"(?m)(?:^ *|[^\d\s.,] +)((?:\d {1,3}){8}\d)(?: *$| +[^\d\s])";
    TIN_CONTEXT = r"(?i)\b(?:ssn|social security (?:no|number|#)|tin|itin|taxpayer id(?:entification)?(?: number| no\.?)?|ein|fein|employer id(?:entification)?(?: number| no\.?)?)\b[^\n\d]{0,20}(\d{2}-?\d{7}|\d{3}-?\d{2}-?\d{4}|\d{9})\b";
    LAST4_CONTEXT = r"(?i)\b(?:ssn|social security (?:number|no\.?)|tin)\b[^\n\d]{0,25}(\d{4})\b";
    PTIN = r"\bP\d{8}\b";
    EMAIL = r"(?i)\b[a-z0-9._%+'-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\b";
    PHONE = r"(?:\+?1[-. ])?(?:\(\d{3}\) ?|\b\d{3}[-. /])\d{3}[-. ]\d{4}\b(?:\s*(?:x|ext\.?)\s*\d{1,5})?";
    STREET = r"(?i)\b\d{1,6}(?:-\d{1,4})?[a-z]? (?:(?:[nsew]|[ns][ew]|north|south|east|west)\.? )?(?:[a-z0-9][a-z0-9.'-]* ){1,4}?(?:street|st|avenue|ave|road|rd|boulevard|blvd|lane|ln|drive|dr|court|ct|circle|cir|place|pl|parkway|pkwy|highway|hwy|terrace|ter|trail|trl|way|square|sq|loop|plaza|plz|pike|turnpike|tpke|alley|row|crossing|xing|crescent|cres|close|grove|gate|heights|concession|sideroad|common|mews|landing|bay|point)\b\.?(?: (?:[nsew]|[ns][ew])\b\.?)?(?:,? *(?:(?:apt|apartment|suite|ste|unit|floor|fl|rm|room|bldg)\b\.? *#? ?|# ?)[a-z0-9-]+)?";
    PO_BOX = r"(?i)\bP\.? ?O\.? ?Box \d+\b";
    CITY_ZIP = &format!(r"\b(?:(?:[A-Z][A-Za-z.'-]*) ){{0,3}}[A-Z][A-Za-z.'-]*,? (?:{STATES})\.?,? \d{{5}}(?:-\d{{4}})?\b");
    // Form boxes side by side: city, state, ZIP, each in its own column.
    CITY_COLUMNS = &format!(r"(?m)(?:^ *|   )([A-Z][A-Za-z.'-]*(?: [A-Z][A-Za-z.'-]*){{0,3}}) {{3}}(?i:{STATES}) {{3}}\d{{5}}(?:-\d{{4}})?\b");
    ROUTING = r"(?i)\b(?:routing|aba|rtn|transit)\b[^\n\d]{0,25}(\d{9})\b";
    BANK_ACCOUNT = r"(?i)\b(?:(?:bank |checking |savings |brokerage |loan )?(?:account|acct)\.?(?: ?(?:number|no\.?|num|#))?|loan (?:number|no\.?|#)|policy (?:number|no\.?|#)|iban)[ :#.]{1,6}([x*•]{2,}[- ]?\d{2,}|(?:\d[- ]?){6,20}\d|[A-Z]{2}\d[A-Z0-9]{6,30})\b";
    ENDING_IN = r"(?i)\b(?:ending(?: in)?|last (?:4|four)(?: digits)?|acct|a/c)[ :#.]*[x*•]*(\d{4})\b";
    BANK_LAST4 = r"(?i)\b(?:bank|checking|chking|chkg|ckg|savings|svgs|money market|mma|visa|mastercard|master card|m/c|amex|american express|discover|credit card|cc|chase|wells fargo|wells|citi|citibank|bofa|boa|schwab|fidelity|vanguard|merrill|pnc|truist|td|usaa|capital one|us bank|heloc|line of credit|loc|operating|payroll acct)\b[^\n\d$]{0,24}?([x*•#.]*\d{4,17})\b";
    MASKED_NUMBER = r"(?i)(?:x{2,}|\*{2,}|•{2,}|\.{3,})-?\d{3,6}\b";
    CARD = r"\b(?:\d{4}[- ]){3}\d{4}\b|\b3[47]\d{2}[- ]?\d{6}[- ]?\d{5}\b|\b\d{16}\b";
    DOB = r"(?i)\b(?:dob|d\.o\.b\.|date of birth|birth ?date|born(?: on)?)\b[ :#(]{0,6}(\d{1,2}[/.-]\d{1,2}[/.-]\d{2,4}|\d{4}-\d{2}-\d{2}|\b[a-z]{3,9}\.? \d{1,2},? \d{4})";
    LICENSE = r"(?i)\b(?:driver'?s? licen[sc]e|licen[sc]e|passport|d\.?l\.?)(?: (?:number|no\.?|#))?[ :#]{1,4}([A-Z]{0,3}\d[A-Z0-9-]{4,14})\b";
    SUFFIXED = r"\b((?:[A-Z0-9][\w&'.-]*,? |& |and |of |the ){0,6}[A-Z0-9][\w&'.-]*,? (?:L\.?L\.?C\.?|L\.?L\.?P\.?|P\.?L\.?L\.?C\.?|Inc\.?|INC\.?|L\.P\.|LP|LTD\.?|Ltd\.?|Limited|LIMITED|ULC|Ltée|LTÉE|Ltee|Enr\.|S\.E\.N\.C\.(?:R\.L\.)?|Corp\.?|CORP\.?|Corporation|CORPORATION|Co\.|CO\.|P\.C\.|PC|P\.A\.|PA|N\.A\.|NA|Company|COMPANY|Trust|TRUST|Foundation|FOUNDATION|Partners|PARTNERS|Partnership|Holdings|HOLDINGS|Associates|ASSOCIATES|Bank|BANK))(?:[\s,;:.)]|$)";
    STATEMENT = r"(?i)^(?:(?:adjusted |unadjusted |working |comparative |preliminary |consolidated )*trial balance|balance sheet|profit (?:and|&) loss|income statement|general ledger|statement of (?:operations|income|cash flows|financial position|assets)|p&l|chart of accounts|depreciation (?:schedule|expense report)|fixed asset|transaction (?:report|detail)|account (?:listing|reconciliation)|bank reconciliation|journal entr)";
    NOT_A_COMPANY_LINE = r"(?i)\d{1,2}/\d{1,2}/\d{2,4}|\b(?:as of|for the|period|year ended|year end|month|ended|through|basis|page|debit|credit|account|balance|total|beginning|ending|prepared|run date|january|february|march|april|may|june|july|august|september|october|november|december|assets|liabilities|income|revenue|ytd|printed|report|description|schedule|form|department|client copy|statement|confidential|draft)\b";
    INITIAL_NAME = r"(?:^|[\s:(/-])([A-Z]\. ?(?:[A-Z]\. ?)?(?:Mc|Mac|O'|De|Van )?[A-Z][a-z]{2,}(?:-[A-Z][a-z]+)?)\b";
    LEDGER_NAME = r"\b(?i:(?:loans?|due|advances?|payable|receivable|notes? payable|notes? receivable|n/p|n/r|a/r|a/p) ?(?:(?:to|from)\b|[-:])|(?:distributions?|draws?|capital|contributions?|officer|guaranteed payments?|equity) ?[-:]|(?:member|partner|shareholder|owner|officer) ?[-:]?)[ -]*((?:[A-Z][a-z]+|[A-Z]{3,})(?:-[A-Z][a-z]+)?(?: (?:[A-Z]\. )?(?:[A-Z][a-z]+|[A-Z]{3,}))?)\b";
    ACCOUNT_ROW = r"(?m)^ *(?:\d{3,7}(?:[-.]\d{1,5}){0,3}) +[A-Za-z]";
    AMOUNT = r"^[(\-$]*\$?\d{1,3}(?:,\d{3})*(?:\.\d{1,2})?\)?[-%]?$|^[(\-$]*\d+\.\d{2}\)?-?$";
    CANADIAN = r"(?i)canada revenue|canada\.ca|agence du revenu|social insurance";
    // Printed on Form 8879: the Treasury's payment-cancellation line.
    PUBLIC_PHONE = r"888-353-4537";
    OMB = r"(?i)\bOMB +No\.? *\d{4}-\d{4}";
    PUBLIC = r"(?i)canada revenue agency|agence du revenu|revenu québec|service canada|receiver general|canada\.ca|\bcpp/qpp\b|\bomb\b|internal revenue service|department of (?:the )?(?:treasury|labor|revenue)|irs\.gov|social security administration|united states|u\.s\.|^irs$|franchise tax board|taxpayer advocate|\bt\d\w* (?:corporation|trust)$|^xyz co|^(?:form|schedule|pub|publication)\b";
}

/// Words that only ever appear in printed form text or account names, never
/// at the heart of a real company name.
const GENERIC: &[&str] = &[
    "a", "an", "and", "the", "of", "or", "other", "s", "c", "form", "schedule", "general", "limited", "partner", "partners",
    "foreign", "domestic", "controlled", "parent", "corporation", "corp", "company", "co", "bank", "trust", "foundation", "private",
    "charitable", "estate", "qualified", "personal", "service", "holding", "holdings", "insurance", "investment", "real", "llc", "llp",
    "lp", "inc", "pc", "pa", "na", "operating", "publicly", "traded", "partnership", "member", "united", "states", "u.s", "us", "return",
    "income", "tax", "total", "due", "to", "from", "for", "in", "by", "name", "single", "disregarded", "entity", "subsidiary", "affiliated",
    "small", "business", "part", "interest", "dividends", "loan", "note", "payable", "receivable", "accounts", "account", "cash", "grantor",
    "mutual", "regulated", "no", "yes", "check", "if", "type", "associates", "national", "ownership", "distributions", "your", "fees",
    "preparer", "preparer's", "designee", "designee's", "taxpayer", "spouse", "spouse's", "employee", "employer", "payer", "recipient",
    "shareholder", "officer", "client", "owner", "signature", "phone", "date", "title", "dependent", "beneficiary", "prepared", "statement",
    "mm", "dd", "yyyy", "capital", "first", "american", "canadian", "montant", "case", "amount", "ligne", "over", "voir", "verso", "other", "information", "rpp", "canada", "province", "territory", "registered", "trustee", "nom", "prénom", "initiale", "initial", "limited", "ltd", "cpa", "cpas", "ea", "esq", "apt", "state", "city", "country", "zip", "address", "paid", "stock", "gain", "gains", "lease", "expense",
    "expenses", "equipment", "vehicle", "related", "loans", "notes", "party", "parties", "stockholder", "members", "officers", "employees", "current", "long",
    "term", "short", "ppp", "sba", "eidl", "line", "credit", "treasury", "common", "preferred", "retained", "earnings", "equity", "draws",
    "draw", "distribution", "contribution", "contributions", "payments", "guaranteed", "health", "retirement", "compensation", "wages",
    "charges", "merchant", "reconciliation", "statement", "see", "instructions", "1", "2", "3", "4", "box", "line",
];

pub fn is_generic(name: &str) -> bool {
    name.split_whitespace().all(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        w.is_empty() || GENERIC.contains(&w.as_str())
    })
}

/// Box references printed on the form: "f", "4c", "12b", "9".
pub fn box_number(s: &str) -> bool {
    let d = s.chars().take_while(char::is_ascii_digit).count();
    d <= 2 && matches!(s[d..].as_bytes(), [] | [b'a'..=b'z'])
}

/// Words a tax form prints in and around its boxes. Too ordinary to rule out
/// in general, but when the model offers nothing else it is reading the form.
const PRINTED: &[&str] = &[
    "ordinary", "barter", "exchange", "code", "codes", "année", "mois", "year", "month", "hoh", "mfs", "mfj", "qss", "qw", "january", "february", "march",
    "april", "may", "june", "july", "august", "september", "october", "november", "december", "you", "number", "currency", "ligne", "rev",
];

/// Nothing but box numbers and form wording, e.g. "5i September   5j October".
pub fn is_printed(s: &str) -> bool {
    s.split_whitespace().all(|w| {
        let k = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        box_number(&k) || looks_like_year(&k) || k.len() == 3 && k.bytes().all(|b| b.is_ascii_digit()) || PRINTED.contains(&k.as_str()) || is_generic(&k)
    })
}

/// Narrow a span past leading and trailing form words ("Preparer Ann Lee").
pub fn trim_generic(p: &Page, mut s: usize, mut e: usize) -> (usize, usize) {
    while let Some(w) = p.words.iter().find(|w| w.start >= s && w.end < e) {
        if w.start != s || !is_generic(&p.slice(w.start, w.end)) || w.end - w.start < 3 {
            break;
        }
        s = p.words.iter().find(|n| n.start >= w.end).map_or(e, |n| n.start.min(e));
    }
    while let Some(w) = p.words.iter().rev().find(|w| w.end <= e && w.start > s) {
        if w.end != e || !is_generic(&p.slice(w.start, w.end)) || w.end - w.start < 3 {
            break;
        }
        e = p.words.iter().rev().find(|n| n.end <= w.start).map_or(s, |n| n.end.max(s));
    }
    (s, e)
}

pub fn has_company_suffix(s: &str) -> bool {
    SUFFIXED.is_match(s)
}

fn aba_valid(d: &str) -> bool {
    let n: Vec<u32> = d.chars().filter_map(|c| c.to_digit(10)).collect();
    n.len() == 9 && n.iter().zip([3, 7, 1].iter().cycle()).map(|(a, b)| a * b).sum::<u32>() % 10 == 0
}

fn luhn(d: &str) -> bool {
    let n: Vec<u32> = d.chars().filter_map(|c| c.to_digit(10)).collect();
    let s: u32 = n.iter().rev().enumerate().map(|(i, v)| if i % 2 == 1 { let x = v * 2; x / 10 + x % 10 } else { *v }).sum();
    (n.len() == 9 || n.len() >= 13) && s % 10 == 0
}

fn looks_like_year(s: &str) -> bool {
    s.len() == 4 && (s.starts_with("19") || s.starts_with("20"))
}

/// Trial balance, ledger, etc: account codes and amounts fill the page.
pub fn is_ledger(p: &Page) -> bool {
    ACCOUNT_ROW.find_iter(&p.hay).take(4).count() >= 4
        || p.lines.iter().take(12).any(|(s, e)| STATEMENT.is_match(p.slice(*s, *e).trim()))
}

pub fn is_amount(s: &str) -> bool {
    AMOUNT.is_match(s.trim().trim_end_matches(['.', ',', ';']))
}

/// Number ranges that belong to account-code columns or amounts.
pub fn protected(p: &Page) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = p.words.iter().filter(|w| is_amount(&p.slice(w.start, w.end))).map(|w| (w.start, w.end)).collect();
    out.extend(OMB.find_iter(&p.hay).map(|m| (p.char_at(m.start()), p.char_at(m.end()))));
    if is_ledger(p) {
        for m in ACCOUNT_ROW.find_iter(&p.hay) {
            let s = p.char_at(m.start());
            let first = p.words.iter().find(|w| w.start >= s);
            out.extend(first.map(|w| (w.start, w.end)));
        }
    }
    out
}

pub fn find(p: &Page) -> Vec<Span> {
    use Category::*;
    let hay = p.hay.as_str();
    let mut out = vec![];
    let whole = |re: &Regex, cat, out: &mut Vec<Span>| {
        for m in re.find_iter(hay) {
            out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), cat, Source::Pattern));
        }
    };
    let group = |re: &Regex, cat, out: &mut Vec<Span>, ok: &dyn Fn(&str) -> bool| {
        for c in re.captures_iter(hay) {
            let m = c.get(1).unwrap();
            if ok(m.as_str()) {
                out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), cat, Source::Pattern));
            }
        }
    };
    let any = |_: &str| true;

    for m in SIN.find_iter(hay).filter(|m| luhn(m.as_str()) && !m.as_str().starts_with('0')) {
        out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Sin, Source::Pattern));
    }
    group(&SIN_CONTEXT, Sin, &mut out, &any);
    whole(&SIN_MASKED, Sin, &mut out);
    whole(&BN, Bn, &mut out);
    group(&BN_CONTEXT, Bn, &mut out, &any);
    whole(&POSTAL, Address, &mut out);
    whole(&CITY_POSTAL, Address, &mut out);
    // "12b Ch. 3 status code" on Form 1042-S is not "12b chemin 3".
    for m in RUE.find_iter(hay).filter(|m| !m.as_str().contains("status")) {
        out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Address, Source::Pattern));
    }
    whole(&RURAL, Address, &mut out);
    group(&TRANSIT, Account, &mut out, &any);
    whole(&SSN, Ssn, &mut out);
    whole(&SSN_MASKED, Ssn, &mut out);
    whole(&EIN, Ein, &mut out);
    group(&COMB, if CANADIAN.is_match(hay) { Sin } else { Ssn }, &mut out, &any);
    for c in TIN_CONTEXT.captures_iter(hay) {
        let m = c.get(1).unwrap();
        let lead = c.get(0).unwrap().as_str().to_lowercase();
        let cat = if lead.contains("ein") || lead.contains("employer") { Ein } else { Ssn };
        out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), cat, Source::Pattern));
    }
    for c in LAST4_CONTEXT.captures_iter(hay) {
        let (all, m) = (c.get(0).unwrap().as_str().to_lowercase(), c.get(1).unwrap());
        // "PAYER'S TIN   OMB No. 1545-..." is a label beside a label.
        if !looks_like_year(m.as_str()) && !all.contains("omb") && !all.contains("form") {
            out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Ssn, Source::Pattern));
        }
    }
    whole(&PTIN, Id, &mut out);
    whole(&TRUST_ACCOUNT, Id, &mut out);
    whole(&EMAIL, Email, &mut out);
    for m in PHONE.find_iter(hay).filter(|m| !PUBLIC_PHONE.is_match(m.as_str())) {
        out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Phone, Source::Pattern));
    }
    whole(&STREET, Address, &mut out);
    whole(&PO_BOX, Address, &mut out);
    whole(&CITY_ZIP, Address, &mut out);
    group(&CITY_COLUMNS, Address, &mut out, &|s| !is_generic(s));
    group(&ROUTING, Account, &mut out, &any);
    group(&BANK_ACCOUNT, Account, &mut out, &any);
    group(&ENDING_IN, Account, &mut out, &|s| !looks_like_year(s));
    for c in BANK_LAST4.captures_iter(hay) {
        let m = c.get(1).unwrap();
        let next = hay[m.end()..].chars().next().unwrap_or(' ');
        let digits = m.as_str().trim_matches(|c: char| !c.is_ascii_digit());
        if !matches!(next, ',' | '.' | '/' | '%') && !looks_like_year(digits) {
            out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Account, Source::Pattern));
        }
    }
    whole(&MASKED_NUMBER, Account, &mut out);
    for m in CARD.find_iter(hay).filter(|m| luhn(m.as_str())) {
        out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Account, Source::Pattern));
    }
    for w in &p.words {
        let s = p.slice(w.start, w.end);
        // An unlabelled nine-digit number that passes the ABA check, in a
        // plausible Federal Reserve district.
        if s.len() == 9 && s.bytes().all(|b| b.is_ascii_digit()) && aba_valid(&s) && matches!(s[..2].parse::<u32>(), Ok(1..=12 | 21..=32)) {
            out.push(Span::new(w.start, w.end, Account, Source::Pattern));
        }
    }
    group(&DOB, Birthdate, &mut out, &any);
    group(&LICENSE, Id, &mut out, &any);

    for c in SUFFIXED.captures_iter(hay) {
        let m = c.get(1).unwrap();
        // Lead-in words ("Due to", "Loan from") are not part of the name.
        let mut s = m.as_str();
        let mut from = m.start();
        while let Some((w, rest)) = s.split_once(' ') {
            let k = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            if (GENERIC.contains(&k.as_str()) && !rest.is_empty() && !is_generic(rest)) || w.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b'-') {
                from += w.len() + 1;
                s = rest;
            } else {
                break;
            }
        }
        if !is_generic(s) && !PUBLIC.is_match(s) {
            out.push(Span::new(p.char_at(from), p.char_at(m.end()), Company, Source::Pattern));
        }
    }
    if is_ledger(p) {
        for re in [&*INITIAL_NAME, &*LEDGER_NAME] {
            for c in re.captures_iter(hay) {
                let m = c.get(1).unwrap();
                let any_generic = m.as_str().split_whitespace().any(|w| w.len() > 2 && is_generic(w));
                if !any_generic && !has_company_suffix(m.as_str()) {
                    out.push(Span::new(p.char_at(m.start()), p.char_at(m.end()), Person, Source::Pattern));
                }
            }
        }
    }
    out.extend(report_header(p));
    out
}

/// "Harbor Point Dental / Trial Balance / As of December 31, 2024": the line
/// next to the report title is the client, whether or not it has a suffix.
fn report_header(p: &Page) -> Vec<Span> {
    let line = |i: usize| p.lines.get(i).map(|(s, e)| (*s, *e, p.slice(*s, *e)));
    let usable = |t: &str| {
        let t = t.trim();
        t.chars().filter(|c| c.is_alphabetic()).count() >= 3
            && t.chars().count() <= 70
            && !t.contains("   ")
            && !STATEMENT.is_match(t)
            && !NOT_A_COMPANY_LINE.is_match(t)
            && !is_generic(t)
    };
    for i in 0..p.lines.len().min(8) {
        let Some((s, e, t)) = line(i) else { break };
        let t = t.trim_start();
        if !STATEMENT.is_match(t) {
            continue;
        }
        // "Trial Balance - Harbor Point Dental"
        if let Some(k) = t.find(" - ").or_else(|| t.find(": ")) {
            let tail = &t[k + 2..];
            if usable(tail.trim()) {
                let n = tail.trim_start().chars().count();
                return vec![Span::new(e - n, e, Category::Company, Source::Form)];
            }
        }
        let _ = s;
        let order = (0..i).rev().take(3).chain(i + 1..i + 3);
        for j in order {
            if let Some((s, e, t)) = line(j) {
                if usable(&t) {
                    return vec![Span::new(s, e, Category::Company, Source::Form)];
                }
            }
        }
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(text: &str) -> Vec<(Category, String)> {
        let p = Page::from_text(text);
        find(&p).iter().map(|s| (s.cat, p.slice(s.start, s.end))).collect()
    }
    fn has(text: &str, cat: Category, want: &str) {
        let h = hits(text);
        assert!(h.iter().any(|(c, s)| *c == cat && s.split_whitespace().eq(want.split_whitespace())), "{want:?} not in {h:?}");
    }

    #[test]
    fn numbers() {
        has("SSN 412-55-9081", Category::Ssn, "412-55-9081");
        has("SSN: 412559081", Category::Ssn, "412559081");
        has("XXX-XX-9081", Category::Ssn, "XXX-XX-9081");
        has("EIN 47-1234567", Category::Ein, "47-1234567");
        has("Employer ID number 471234567", Category::Ein, "471234567");
        has("routing 021000021", Category::Account, "021000021");
        has("call (512) 555-0199 now", Category::Phone, "(512) 555-0199");
        has("SSN ending 9081", Category::Ssn, "9081");
        has("Ref \u{2013} 412\u{2013}55\u{2013}9081", Category::Ssn, "412\u{2013}55\u{2013}9081");
    }

    #[test]
    fn bank_suffix_but_not_years_or_amounts() {
        has("1010 Chase Checking 4821 45,210.33", Category::Account, "4821");
        has("2300 Amex x1009 500.00", Category::Account, "x1009");
        for t in ["1010 Checking 2024 balance", "1010 Checking 45,210.33", "6100 Bank charges 1200.50"] {
            assert!(hits(t).is_empty(), "{t}: {:?}", hits(t));
        }
    }

    #[test]
    fn addresses() {
        has("6200 Rent - 18 Dock Street", Category::Address, "18 Dock Street");
        has("42 Maple Ave Apt 3B", Category::Address, "42 Maple Ave Apt 3B");
        has("Austin, TX 78701", Category::Address, "Austin, TX 78701");
        has("Sunnyside      wa      98944", Category::Address, "Sunnyside");
    }

    #[test]
    fn companies() {
        has("Harbor Point Dental\nTrial Balance\nAs of December 31, 2024", Category::Company, "Harbor Point Dental");
        has("Trial Balance\nHarbor Point Dental\nAs of December 31, 2024", Category::Company, "Harbor Point Dental");
        has("Due to Blue Heron Holdings LLC", Category::Company, "Blue Heron Holdings LLC");
        for t in ["U.S. Income Tax Return for an S Corporation", "Limited partner or other LLC", "General Partnership", "Bank charges"] {
            assert!(hits(t).is_empty(), "{t}: {:?}", hits(t));
        }
    }

    #[test]
    fn names_inside_account_descriptions() {
        let tb = |l: &str| format!("Trial Balance\n{l}");
        has(&tb("Loan to Okafor 15,000.00"), Category::Person, "Okafor");
        has(&tb("Shareholder Distributions:D. Okafor 1.00"), Category::Person, "D. Okafor");
        has(&tb("Capital - Mary Smith 1.00"), Category::Person, "Mary Smith");
        for t in ["Due to Shareholder", "Loans from Officers", "Capital - Common Stock", "Notes Payable - Equipment", "Due from Related Party"] {
            assert!(hits(&tb(t)).is_empty(), "{t}: {:?}", hits(&tb(t)));
        }
    }

    #[test]
    fn canada() {
        has("SIN 046 454 286", Category::Sin, "046 454 286");
        has("client 130 692 544 here", Category::Sin, "130 692 544");
        has("BN 12345 6782 RC 0001", Category::Bn, "12345 6782 RC 0001");
        has("GST/HST No. 123456782RT0001", Category::Bn, "123456782RT0001");
        has("Halifax, NS  B3H 4R2", Category::Address, "Halifax, NS B3H 4R2");
        has("Halifax NS B3H4R2", Category::Address, "Halifax NS B3H4R2");
        has("1420, rue Sainte-Catherine, app. 5", Category::Address, "1420, rue Sainte-Catherine, app. 5");
        has("55 Elgin Crescent", Category::Address, "55 Elgin Crescent");
        has("Northern Pine Forestry Ltd.", Category::Company, "Northern Pine Forestry Ltd.");
        // Three-digit groups that fail the SIN check digit are left alone.
        assert!(hits("units 100 200 300").is_empty());
    }

    #[test]
    fn account_codes_are_protected() {
        let p = Page::from_text("Trial Balance\n1010 Cash 45,210.33\n2150 Loans 1,000.00");
        let got: Vec<_> = protected(&p).iter().map(|(s, e)| p.slice(*s, *e)).collect();
        assert!(got.contains(&"1010".into()) && got.contains(&"45,210.33".into()), "{got:?}");
    }
}
