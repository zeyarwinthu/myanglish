use std::collections::{HashMap, HashSet};

use crate::dict::{Dictionary, Entry};
use crate::learning::{NewWord, UserModel};
use crate::myanmar::is_closed_syllable;
use crate::pairs::Pairs;
use crate::rules::{SyllableAlt, Variants};
use crate::spec::{Aliases, EnglishKeys, KeepLatin, Spec, SpokenKeys};
use crate::syllables::Syllables;

const CLOSED_SYLLABLE_TIE_BREAK: f64 = 1e-6;
const COMPLETIONS_PER_PREFIX: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub text: String,
    pub consumed: usize,
    pub words: Vec<String>,
    pub pairs: Vec<(String, String)>,
    pub last_word: Option<String>,
    pub(crate) learn: Vec<NewWord>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Word,
    Fallback,
    Pass,
    Raw,
}

#[derive(Clone, Copy, Debug)]
struct WordScore {
    id: u32,
    log_prob: f64,
    extra: f64,
}

#[derive(Clone, Debug)]
struct Edge {
    end: usize,
    text: String,
    score: f64,
    kind: Kind,
    word: Option<WordScore>,
    key: Option<String>,
}

impl Edge {
    fn context(&self) -> Option<u32> {
        self.word.map(|w| w.id)
    }
}

#[derive(Debug)]
struct SyllableEdge {
    end: usize,
    alts: Vec<SyllableAlt>,
}

type Link = Option<(usize, usize)>;

type Found<'a> = HashMap<(usize, u32), (WordScore, &'a str)>;

struct Completed<'a> {
    queries: HashMap<(usize, String), f64>,
    long: Option<HashMap<u32, (WordScore, &'a str)>>,
    long_queries: HashSet<String>,
}

#[derive(Debug)]
pub struct Converter {
    dict: Dictionary,
    pairs: Pairs,
    syllable_counts: Syllables,
    spec: Spec,
    variants: Variants,
    syllable_words: HashMap<String, Vec<(u32, u64)>>,
    aliases: Aliases,
    spoken: SpokenKeys,
    english: EnglishKeys,
    keep_latin: KeepLatin,
}

impl Converter {
    pub fn new(
        dict: Dictionary,
        pairs: Pairs,
        syllable_counts: Syllables,
        spec: Spec,
        variants: Variants,
    ) -> Converter {
        let syllable_words = syllable_words(&dict, &spec);
        Converter {
            dict,
            pairs,
            syllable_counts,
            spec,
            variants,
            syllable_words,
            aliases: Aliases::default(),
            spoken: SpokenKeys::default(),
            english: EnglishKeys::default(),
            keep_latin: KeepLatin::default(),
        }
    }

    /// Words whose alias key is the whole input come first (after a learned word).
    pub(crate) fn with_aliases(mut self, aliases: Aliases) -> Converter {
        self.aliases = aliases;
        self
    }

    /// Words can also be typed as their spoken keys, at a cost, but never come first when the
    /// whole input is one.
    pub(crate) fn with_spoken_keys(mut self, spoken: SpokenKeys) -> Converter {
        self.spoken = spoken;
        self
    }

    /// English keys work as aliases, and typed as the whole input they also offer the Latin as
    /// typed: second, or first for the keys in `keep_latin`.
    pub(crate) fn with_latin(mut self, english: EnglishKeys, keep_latin: KeepLatin) -> Converter {
        self.english = english;
        self.keep_latin = keep_latin;
        self
    }

    pub fn dictionary(&self) -> &Dictionary {
        &self.dict
    }

    pub fn pairs(&self) -> &Pairs {
        &self.pairs
    }

    pub fn syllable_counts(&self) -> &Syllables {
        &self.syllable_counts
    }

    pub fn candidates(
        &self,
        input: &str,
        user: &UserModel,
        previous: Option<&str>,
    ) -> Vec<Candidate> {
        let (letters, starts, breaks) = prepare(input);
        let mut out = self.convert(&letters, &breaks, user, previous);
        for candidate in &mut out {
            if let Some(&typed) = starts.get(candidate.consumed) {
                candidate.consumed = typed;
            }
        }
        self.add_latin(input, &letters, &breaks, &mut out);
        out
    }

    /// When the whole input is an English key, offers the Latin as typed (what `commit_raw`
    /// inserts, so a space at the end stays) second, or first for a keep-Latin key. A space
    /// between letters makes it a phrase, which gets no Latin.
    fn add_latin(&self, input: &str, letters: &str, breaks: &[bool], out: &mut Vec<Candidate>) {
        let key = letters.to_ascii_lowercase();
        if self.english.words(&key).is_empty() || crosses(breaks, 0, key.chars().count()) {
            return;
        }
        let text = input.to_string();
        out.retain(|c| c.text != text);
        let at = if self.keep_latin.contains(&key) {
            0
        } else {
            out.len().min(1)
        };
        let latin = Candidate {
            consumed: input.chars().count(),
            text,
            words: Vec::new(),
            pairs: Vec::new(),
            last_word: None,
            learn: Vec::new(),
        };
        out.insert(at, latin);
    }

    fn convert(
        &self,
        input: &str,
        breaks: &[bool],
        user: &UserModel,
        previous: Option<&str>,
    ) -> Vec<Candidate> {
        let original: Vec<char> = input.chars().collect();
        let lower: Vec<char> = original.iter().map(char::to_ascii_lowercase).collect();
        let n = lower.len();
        if n == 0 {
            return Vec::new();
        }
        let context = previous.and_then(|word| self.dict.id(word));
        let syllables = self.syllable_edges(&lower, breaks);
        let mut edges: Vec<Vec<Edge>> = (0..n).map(|_| Vec::new()).collect();
        let mut predictions = self.add_word_edges(&lower, breaks, &syllables, user, &mut edges);
        self.add_fallback_edges(&syllables, &mut edges);
        self.add_raw_edges(&original, &mut edges);

        let typed: String = lower.iter().collect();
        let mut out: Vec<Candidate> = user
            .learned(&typed)
            .into_iter()
            .map(|(text, _)| {
                let edge = Edge {
                    end: n,
                    text: text.to_string(),
                    score: 0.0,
                    kind: Kind::Word,
                    word: None,
                    key: Some(typed.clone()),
                };
                word_candidate(&edge, previous)
            })
            .collect();
        let aliased: Vec<&String> = self
            .aliases
            .words(&typed)
            .iter()
            .chain(self.english.words(&typed))
            .collect();
        if !aliased.is_empty() {
            let mut exact: Vec<&Edge> = edges
                .first()
                .into_iter()
                .flatten()
                .filter(|e| e.end == n && e.kind == Kind::Word && aliased.contains(&&e.text))
                .collect();
            exact.sort_by(|a, b| {
                self.edge_score(context, b, user)
                    .total_cmp(&self.edge_score(context, a, user))
            });
            for edge in exact {
                push_unique(&mut out, word_candidate(edge, previous));
            }
        }
        let forward = self.forward(&edges, context, user, |_| true);
        let path = best_path(&edges, &forward, n, |start, edge| {
            self.end_bonus(start, edge)
        });
        let margin = self.variants.scoring.own_key_margin;
        let own = self.dict.lookup(&typed);
        if margin > 0.0
            && !own.is_empty()
            && let Some(path) = path.as_ref()
            && !self.own_keys(&lower, path)
        {
            let best = self.path_score(context, path, user);
            let mut exact: Vec<&Edge> = edges
                .first()
                .into_iter()
                .flatten()
                .filter(|e| {
                    e.end == n
                        && e.kind == Kind::Word
                        && e.word.is_some_and(|w| own.iter().any(|o| o.id == w.id))
                        && self.edge_score(context, e, user) + margin >= best
                })
                .collect();
            exact.sort_by(|a, b| {
                self.edge_score(context, b, user)
                    .total_cmp(&self.edge_score(context, a, user))
            });
            for edge in exact {
                push_unique(&mut out, word_candidate(edge, previous));
            }
        }
        let full = path.map(|path| {
            (
                candidate_from_path(&path, n, previous),
                self.fallback_heavy(&path),
            )
        });
        let rest = self.completions(&edges, user, |e| e.kind != Kind::Raw);
        let mut firsts: Vec<(&Edge, f64)> = edges
            .first()
            .into_iter()
            .flatten()
            .zip(forward.first().into_iter().flatten())
            .filter(|(e, _)| e.kind == Kind::Word)
            .map(|(e, &(score, _))| (e, score + completion(&rest, e.end, e.context())))
            .filter(|(_, score)| score.is_finite())
            .collect();
        firsts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut firsts = firsts
            .into_iter()
            .map(|(edge, _)| word_candidate(edge, previous));
        if full.as_ref().is_some_and(|(_, heavy)| *heavy)
            && let Some(first) = firsts.next()
        {
            push_unique(&mut out, first);
        }
        if let Some((candidate, _)) = full {
            push_unique(&mut out, candidate);
        }
        for candidate in firsts {
            push_unique(&mut out, candidate);
        }
        predictions.sort_by(|a, b| {
            self.edge_score(context, b, user)
                .total_cmp(&self.edge_score(context, a, user))
                .then_with(|| a.text.cmp(&b.text))
        });
        for edge in predictions.iter().take(COMPLETIONS_PER_PREFIX) {
            push_unique(&mut out, word_candidate(edge, previous));
        }
        let forward = self.forward(&edges, None, user, |e| e.kind != Kind::Word);
        if let Some(path) = best_path(&edges, &forward, n, |_, _| 0.0) {
            let first = path.first().map(|e| (e.end, e.kind));
            push_unique(&mut out, candidate_from_path(&path, n, None));
            if let Some((end, Kind::Fallback)) = first {
                for (key, text) in self.first_syllable_spellings(&syllables, end) {
                    push_unique(
                        &mut out,
                        Candidate {
                            text: text.clone(),
                            consumed: end,
                            words: Vec::new(),
                            pairs: Vec::new(),
                            last_word: None,
                            learn: vec![NewWord { key, text }],
                        },
                    );
                }
            }
        }
        let spoken: Vec<&String> = self
            .spoken
            .words(&typed)
            .iter()
            .filter(|word| !own.iter().any(|entry| entry.word == word.as_str()))
            .collect();
        let only_spoken = |c: &Candidate| spoken.contains(&&c.text);
        if out.first().is_some_and(only_spoken)
            && let Some(own) = out.iter().position(|c| !only_spoken(c))
        {
            let candidate = out.remove(own);
            out.insert(0, candidate);
        }
        out
    }

    fn edge_score(&self, previous: Option<u32>, edge: &Edge, user: &UserModel) -> f64 {
        let piece = match edge.kind {
            Kind::Pass => 0.0,
            Kind::Word | Kind::Fallback | Kind::Raw => self.variants.scoring.piece_penalty,
        };
        let score = match (edge.word, previous) {
            (Some(word), Some(previous)) if !self.pairs.is_empty() => {
                let weight = self.variants.scoring.pair_weight;
                let pair = self.pairs.log_prob(previous, word.id).map_or(0.0, f64::exp);
                let mixed = weight * pair.min(1.0) + (1.0 - weight) * word.log_prob.exp();
                word.extra + mixed.ln()
            }
            _ => edge.score,
        } - piece;
        if !user.has_pairs() || edge.word.is_none() {
            return score;
        }
        match previous.and_then(|id| self.dict.word(id)) {
            Some(previous) => {
                score + self.variants.scoring.user_weight * user.pair_boost(previous, &edge.text)
            }
            None => score,
        }
    }

    /// Favors a last word that often ends a sentence (လား over လာ). Only after an earlier word:
    /// a word typed alone keeps its order.
    fn end_bonus(&self, start: usize, edge: &Edge) -> f64 {
        let weight = self.variants.scoring.end_weight;
        match edge.word {
            Some(word) if start > 0 && weight > 0.0 => {
                weight * self.pairs.end_log_ratio(word.id, &self.dict)
            }
            _ => 0.0,
        }
    }

    fn forward(
        &self,
        edges: &[Vec<Edge>],
        context: Option<u32>,
        user: &UserModel,
        allow: impl Fn(&Edge) -> bool,
    ) -> Vec<Vec<(f64, Link)>> {
        let mut sources: Vec<Vec<(Option<u32>, f64, Link)>> = vec![Vec::new(); edges.len() + 1];
        if let Some(first) = sources.first_mut() {
            first.push((context, 0.0, None));
        }
        let mut best = Vec::with_capacity(edges.len());
        for (start, list) in edges.iter().enumerate() {
            let here = sources
                .get_mut(start)
                .map(std::mem::take)
                .unwrap_or_default();
            let mut scored = Vec::with_capacity(list.len());
            for (index, edge) in list.iter().enumerate() {
                let mut top: (f64, Link) = (f64::NEG_INFINITY, None);
                if allow(edge) {
                    for &(previous, score, link) in &here {
                        let total = score + self.edge_score(previous, edge, user);
                        if total > top.0 {
                            top = (total, link);
                        }
                    }
                }
                if top.0.is_finite()
                    && edge.end > start
                    && let Some(slot) = sources.get_mut(edge.end)
                {
                    add_source(slot, edge.context(), top.0, Some((start, index)));
                }
                scored.push(top);
            }
            best.push(scored);
        }
        best
    }

    fn completions(
        &self,
        edges: &[Vec<Edge>],
        user: &UserModel,
        allow: impl Fn(&Edge) -> bool,
    ) -> Vec<Vec<(Option<u32>, f64)>> {
        let n = edges.len();
        let mut table: Vec<Vec<(Option<u32>, f64)>> = vec![Vec::new(); n + 1];
        for edge in edges.iter().flatten().filter(|e| allow(e)) {
            if let Some(slot) = table.get_mut(edge.end)
                && !slot.iter().any(|(c, _)| *c == edge.context())
            {
                slot.push((edge.context(), f64::NEG_INFINITY));
            }
        }
        if let Some(last) = table.last_mut() {
            for (_, value) in last.iter_mut() {
                *value = 0.0;
            }
        }
        for pos in (0..n).rev() {
            let mut slot = table.get_mut(pos).map(std::mem::take).unwrap_or_default();
            for (previous, value) in slot.iter_mut() {
                let mut top = f64::NEG_INFINITY;
                for edge in edges.get(pos).into_iter().flatten().filter(|e| allow(e)) {
                    let rest = completion(&table, edge.end, edge.context());
                    if rest.is_finite() {
                        top = top.max(self.edge_score(*previous, edge, user) + rest);
                    }
                }
                *value = top;
            }
            if let Some(target) = table.get_mut(pos) {
                *target = slot;
            }
        }
        table
    }

    fn syllable_edges(&self, chars: &[char], breaks: &[bool]) -> Vec<Vec<SyllableEdge>> {
        let max_onset = self.variants.max_onset_len();
        let max_rime = self.variants.max_rime_len();
        let max_syllable = self.variants.max_syllable_len();
        let mut out = Vec::with_capacity(chars.len());
        for start in 0..chars.len() {
            let mut by_end: Vec<(usize, Vec<SyllableAlt>)> = Vec::new();
            for onset_len in 0..=max_onset {
                let Some(onset) = letters(chars, start, start + onset_len) else {
                    break;
                };
                if crosses(breaks, start, start + onset_len) {
                    break;
                }
                let onset_alts = self.variants.onset(&onset);
                if onset_alts.is_empty() {
                    continue;
                }
                let rime_start = start + onset_len;
                for rime_len in 1..=max_rime {
                    let Some(rime) = letters(chars, rime_start, rime_start + rime_len) else {
                        break;
                    };
                    if crosses(breaks, start, rime_start + rime_len) {
                        break;
                    }
                    for o in onset_alts {
                        for r in self.variants.rime(&rime) {
                            let alt = SyllableAlt {
                                onset: o.key.clone(),
                                rime: r.key.clone(),
                                penalty: o.penalty + r.penalty,
                            };
                            add_syllable(&mut by_end, rime_start + rime_len, alt);
                        }
                    }
                }
            }
            for len in 1..=max_syllable {
                let Some(typed) = letters(chars, start, start + len) else {
                    break;
                };
                for alt in self.variants.syllable(&typed) {
                    add_syllable(&mut by_end, start + len, alt.clone());
                }
            }
            out.push(
                by_end
                    .into_iter()
                    .map(|(end, alts)| SyllableEdge { end, alts })
                    .collect(),
            );
        }
        out
    }

    fn add_word_edges(
        &self,
        chars: &[char],
        breaks: &[bool],
        syllables: &[Vec<SyllableEdge>],
        user: &UserModel,
        edges: &mut [Vec<Edge>],
    ) -> Vec<Edge> {
        let n = chars.len();
        let scoring = self.variants.scoring;
        let learning = user.has_learned();
        let mut predictions = Vec::new();
        for (start, list) in edges.iter_mut().enumerate() {
            let mut found: Found = HashMap::new();
            let mut learned: HashMap<(usize, String), (f64, String)> = HashMap::new();
            let mut seen: HashMap<(usize, String), f64> = HashMap::new();
            let mut completed = Completed {
                queries: HashMap::new(),
                long: (start == 0).then(HashMap::new),
                long_queries: HashSet::new(),
            };
            let mut stack: Vec<(usize, String, f64)> = vec![(start, String::new(), 0.0)];
            while let Some((pos, prefix, penalty)) = stack.pop() {
                for (entry, score) in
                    self.completions_at(chars, breaks, pos, &prefix, penalty, user, &mut completed)
                {
                    record(&mut found, chars.len(), entry, score);
                }
                for edge in syllables.get(pos).into_iter().flatten() {
                    for alt in &edge.alts {
                        let key = format!("{prefix}{}{}", alt.onset, alt.rime);
                        let in_dict = self.dict.has_prefix(&key);
                        if !in_dict && !(learning && user.has_learned_prefix(&key)) {
                            continue;
                        }
                        let total = penalty + alt.penalty;
                        let state = (edge.end, key);
                        if seen.get(&state).is_some_and(|&old| old <= total) {
                            continue;
                        }
                        seen.insert(state.clone(), total);
                        let (end, key) = state;
                        if in_dict {
                            for entry in self.dict.lookup(&key) {
                                let score = self.word_score(&entry, user, total, 0.0);
                                record(&mut found, end, entry, score);
                            }
                        }
                        for (text, count) in user.learned(&key) {
                            let score = self.dict.min_log_prob()
                                + scoring.user_weight * f64::from(count).ln_1p()
                                - scoring.lambda * total;
                            let slot = learned
                                .entry((end, text.to_string()))
                                .or_insert((f64::NEG_INFINITY, String::new()));
                            if score > slot.0 {
                                *slot = (score, key.clone());
                            }
                        }
                        stack.push((end, key, total));
                    }
                }
            }
            self.add_typed_keys(
                chars,
                breaks,
                start,
                user,
                &mut found,
                completed.long.as_mut(),
            );
            self.add_spoken_keys(chars, breaks, start, user, &mut found);
            for (id, (score, word)) in completed.long.into_iter().flatten() {
                if !found.contains_key(&(n, id)) {
                    predictions.push(Edge {
                        end: n,
                        text: word.to_string(),
                        score: score.log_prob + score.extra,
                        kind: Kind::Word,
                        word: Some(score),
                        key: None,
                    });
                }
            }
            let mut found: Vec<_> = found.into_iter().collect();
            found.sort_by(|a, b| (a.0.0, a.1.1).cmp(&(b.0.0, b.1.1)));
            for ((end, _), (score, word)) in found {
                list.push(Edge {
                    end,
                    text: word.to_string(),
                    score: score.log_prob + score.extra,
                    kind: Kind::Word,
                    word: Some(score),
                    key: None,
                });
            }
            let mut learned: Vec<_> = learned.into_iter().collect();
            learned.sort_by(|a, b| a.0.cmp(&b.0));
            for ((end, text), (score, key)) in learned {
                list.push(Edge {
                    end,
                    text,
                    score,
                    kind: Kind::Word,
                    word: None,
                    key: Some(key),
                });
            }
        }
        predictions
    }

    fn add_typed_keys<'a>(
        &'a self,
        chars: &[char],
        breaks: &[bool],
        start: usize,
        user: &UserModel,
        found: &mut Found<'a>,
        long: Option<&mut HashMap<u32, (WordScore, &'a str)>>,
    ) {
        let mut key = String::new();
        for (index, &ch) in chars.iter().enumerate().skip(start) {
            if index > start && breaks.get(index) == Some(&true) {
                return;
            }
            key.push(ch);
            if !ch.is_ascii_lowercase() || !self.dict.has_prefix(&key) {
                return;
            }
            for entry in self.dict.lookup(&key) {
                let score = self.word_score(&entry, user, 0.0, 0.0);
                record(found, index + 1, entry, score);
            }
        }
        let Some(long) = long else {
            return;
        };
        let cost = self.variants.scoring.prefix_penalty;
        for entry in self.dict.complete(&key, COMPLETIONS_PER_PREFIX) {
            keep_best(long, entry, self.word_score(&entry, user, 0.0, cost));
        }
    }

    fn add_spoken_keys<'a>(
        &'a self,
        chars: &[char],
        breaks: &[bool],
        start: usize,
        user: &UserModel,
        found: &mut Found<'a>,
    ) {
        if self.spoken.is_empty() {
            return;
        }
        let penalty = self.variants.scoring.spoken_key_penalty;
        let mut key = String::new();
        for (index, &ch) in chars.iter().enumerate().skip(start) {
            if !ch.is_ascii_lowercase() || (index > start && breaks.get(index) == Some(&true)) {
                return;
            }
            key.push(ch);
            for text in self.spoken.words(&key) {
                let Some(id) = self.dict.id(text) else {
                    continue;
                };
                let Some(word) = self.dict.word(id) else {
                    continue;
                };
                let entry = Entry {
                    word,
                    freq: self.dict.word_freq(id),
                    id,
                };
                let score = self.word_score(&entry, user, penalty, 0.0);
                record(found, index + 1, entry, score);
            }
        }
    }

    fn word_score(&self, entry: &Entry, user: &UserModel, penalty: f64, cost: f64) -> WordScore {
        let scoring = self.variants.scoring;
        WordScore {
            id: entry.id,
            log_prob: self.dict.log_prob(entry.freq),
            extra: scoring.user_weight * user.boost(entry.word) - scoring.lambda * penalty - cost,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn completions_at<'a>(
        &'a self,
        chars: &[char],
        breaks: &[bool],
        pos: usize,
        prefix: &str,
        penalty: f64,
        user: &UserModel,
        completed: &mut Completed<'a>,
    ) -> Vec<(Entry<'a>, WordScore)> {
        let n = chars.len();
        let mut out = Vec::new();
        let max_onset = self.variants.max_onset_len();
        let mut queries: Vec<(String, f64)> = Vec::new();
        if pos == n {
            queries.push((String::new(), penalty));
        } else if n - pos <= max_onset + self.variants.max_rime_len()
            && !crosses(breaks, pos, n)
            && let Some(tail) = letters(chars, pos, n)
        {
            for onset_len in 0..=max_onset.min(tail.len()) {
                let (Some(typed), Some(rest)) = (tail.get(..onset_len), tail.get(onset_len..))
                else {
                    continue;
                };
                for alt in self.variants.onset(typed) {
                    queries.push((format!("{}{rest}", alt.key), penalty + alt.penalty));
                }
            }
        }
        let cost = self.variants.scoring.prefix_penalty;
        for (begun, total) in queries {
            let query = format!("{prefix}{begun}");
            let done = (prefix.len(), query);
            if done.1.is_empty()
                || !self.dict.has_prefix(&done.1)
                || completed
                    .queries
                    .get(&done)
                    .is_some_and(|&old| old <= total)
            {
                continue;
            }
            let query = &done.1;
            let mut finished: Vec<(Entry<'a>, WordScore)> = Vec::new();
            if !begun.is_empty() && self.spec.is_syllable_prefix(&begun) {
                for entry in self.finish_syllable(prefix, &begun) {
                    finished.push((entry, self.word_score(&entry, user, total, cost)));
                }
            }
            if let Some(long) = completed.long.as_mut()
                && completed.long_queries.insert(query.clone())
            {
                for entry in self.dict.complete(query, COMPLETIONS_PER_PREFIX) {
                    if !finished.iter().any(|(e, _)| e.id == entry.id) {
                        keep_best(long, entry, self.word_score(&entry, user, total, cost));
                    }
                }
            }
            finished.sort_by(|a, b| {
                total_score(&b.1)
                    .total_cmp(&total_score(&a.1))
                    .then_with(|| a.0.id.cmp(&b.0.id))
            });
            finished.truncate(COMPLETIONS_PER_PREFIX);
            out.extend(finished);
            completed.queries.insert(done, total);
        }
        out
    }

    fn finish_syllable(&self, prefix: &str, begun: &str) -> Vec<Entry<'_>> {
        if prefix.is_empty() {
            return self
                .syllable_words
                .get(begun)
                .into_iter()
                .flatten()
                .filter_map(|&(id, freq)| self.dict.word(id).map(|word| Entry { word, freq, id }))
                .collect();
        }
        let mut out = Vec::new();
        let mut stack = vec![format!("{prefix}{begun}")];
        while let Some(key) = stack.pop() {
            let Some(syllable) = key.get(prefix.len()..) else {
                continue;
            };
            if syllable.len() > begun.len() && self.spec.is_syllable(syllable) {
                out.extend(self.dict.lookup(&key));
            }
            for letter in self.spec.next_letters(syllable) {
                let mut next = key.clone();
                next.push(letter);
                if self.dict.has_prefix(&next) {
                    stack.push(next);
                }
            }
        }
        out
    }

    fn add_fallback_edges(&self, syllables: &[Vec<SyllableEdge>], edges: &mut [Vec<Edge>]) {
        let scoring = self.variants.scoring;
        let base = self.dict.min_log_prob() - scoring.fallback_penalty;
        for (start, (list, syllable_list)) in edges.iter_mut().zip(syllables).enumerate() {
            for edge in syllable_list {
                if let Some((text, alt)) = self.best_spelling(&edge.alts) {
                    let key = format!("{}{}", alt.onset, alt.rime);
                    let mut score = base - scoring.lambda * alt.penalty
                        + scoring.syllable_weight
                            * self.syllable_counts.log_share(&key, start == 0);
                    if is_closed_syllable(&text) {
                        score += CLOSED_SYLLABLE_TIE_BREAK;
                    }
                    if start > 0 && alt.onset.is_empty() {
                        score -= scoring.vowel_start_penalty;
                    }
                    list.push(Edge {
                        end: edge.end,
                        text,
                        score,
                        kind: Kind::Fallback,
                        word: None,
                        key: Some(key),
                    });
                }
            }
        }
    }

    fn add_raw_edges(&self, original: &[char], edges: &mut [Vec<Edge>]) {
        let letter_score = self.dict.min_log_prob() - self.variants.scoring.raw_letter_penalty;
        for (start, (list, c)) in edges.iter_mut().zip(original).enumerate() {
            let (score, kind) = if c.is_ascii_alphabetic() {
                (letter_score, Kind::Raw)
            } else {
                (0.0, Kind::Pass)
            };
            list.push(Edge {
                end: start + 1,
                text: c.to_string(),
                score,
                kind,
                word: None,
                key: None,
            });
        }
    }

    fn best_alt<'a>(&self, alts: &'a [SyllableAlt]) -> Option<(&'a SyllableAlt, Vec<String>)> {
        let mut best: Option<(&SyllableAlt, Vec<String>)> = None;
        for alt in alts {
            if best.as_ref().is_some_and(|(b, _)| b.penalty <= alt.penalty) {
                continue;
            }
            let spellings = self.spec.spellings(&alt.onset, &alt.rime);
            if !spellings.is_empty() {
                best = Some((alt, spellings));
            }
        }
        best
    }

    fn best_spelling<'a>(&self, alts: &'a [SyllableAlt]) -> Option<(String, &'a SyllableAlt)> {
        let (alt, spellings) = self.best_alt(alts)?;
        spellings.into_iter().next().map(|s| (s, alt))
    }

    fn path_score(&self, context: Option<u32>, path: &[&Edge], user: &UserModel) -> f64 {
        let mut previous = context;
        let mut total = 0.0;
        for edge in path {
            total += self.edge_score(previous, edge, user);
            previous = edge.context();
        }
        total
    }

    /// Whether every word on the path is typed as one of its own keys (not through a variant).
    fn own_keys(&self, chars: &[char], path: &[&Edge]) -> bool {
        let mut start = 0;
        path.iter().all(|edge| {
            let typed: String = chars
                .get(start..edge.end)
                .unwrap_or_default()
                .iter()
                .collect();
            start = edge.end;
            match (edge.kind, edge.word) {
                (Kind::Word, Some(word)) => {
                    self.dict.lookup(&typed).iter().any(|e| e.id == word.id)
                }
                (Kind::Fallback, _) => false,
                (Kind::Word | Kind::Raw | Kind::Pass, _) => true,
            }
        })
    }

    fn fallback_heavy(&self, path: &[&Edge]) -> bool {
        let limit = self.variants.scoring.fallback_share;
        if limit <= 0.0 {
            return false;
        }
        let (mut start, mut letters, mut pieces) = (0, 0, 0);
        for edge in path {
            let len = edge.end.saturating_sub(start);
            start = edge.end;
            match edge.kind {
                Kind::Pass => {}
                Kind::Word if len > 1 => letters += len,
                Kind::Word | Kind::Fallback | Kind::Raw => {
                    letters += len;
                    pieces += len;
                }
            }
        }
        letters > 0 && pieces as f64 >= limit * letters as f64
    }

    fn first_syllable_spellings(
        &self,
        syllables: &[Vec<SyllableEdge>],
        end: usize,
    ) -> Vec<(String, String)> {
        syllables
            .first()
            .into_iter()
            .flatten()
            .find(|e| e.end == end)
            .and_then(|e| self.best_alt(&e.alts))
            .map(|(alt, spellings)| {
                let key = format!("{}{}", alt.onset, alt.rime);
                spellings.into_iter().map(|s| (key.clone(), s)).collect()
            })
            .unwrap_or_default()
    }
}

fn syllable_words(dict: &Dictionary, spec: &Spec) -> HashMap<String, Vec<(u32, u64)>> {
    let mut table: HashMap<String, Vec<(u32, u64)>> = HashMap::new();
    let rimes: Vec<&str> = spec.rime_keys().collect();
    for onset in spec.onset_keys() {
        for rime in &rimes {
            let key = format!("{onset}{rime}");
            if !dict.has_prefix(&key) {
                continue;
            }
            for entry in dict.lookup(&key) {
                for end in 1..key.len() {
                    let Some(begun) = key.get(..end) else {
                        continue;
                    };
                    let top = table.entry(begun.to_string()).or_default();
                    if top.iter().any(|&(id, _)| id == entry.id) {
                        continue;
                    }
                    top.push((entry.id, entry.freq));
                    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                    top.truncate(COMPLETIONS_PER_PREFIX);
                }
            }
        }
    }
    table
}

fn letters(chars: &[char], start: usize, end: usize) -> Option<String> {
    let slice = chars.get(start..end)?;
    if slice.iter().all(char::is_ascii_lowercase) {
        Some(slice.iter().collect())
    } else {
        None
    }
}

fn add_syllable(by_end: &mut Vec<(usize, Vec<SyllableAlt>)>, end: usize, alt: SyllableAlt) {
    let alts = match by_end.iter_mut().position(|(e, _)| *e == end) {
        Some(i) => by_end.get_mut(i).map(|(_, alts)| alts),
        None => {
            by_end.push((end, Vec::new()));
            by_end.last_mut().map(|(_, alts)| alts)
        }
    };
    let Some(alts) = alts else {
        return;
    };
    if let Some(old) = alts
        .iter_mut()
        .find(|a| a.onset == alt.onset && a.rime == alt.rime)
    {
        old.penalty = old.penalty.min(alt.penalty);
    } else {
        alts.push(alt);
    }
}

fn total_score(score: &WordScore) -> f64 {
    score.log_prob + score.extra
}

fn keep_best<'a>(
    long: &mut HashMap<u32, (WordScore, &'a str)>,
    entry: Entry<'a>,
    score: WordScore,
) {
    match long.get(&entry.id) {
        Some((old, _)) if total_score(old) >= total_score(&score) => {}
        _ => {
            long.insert(entry.id, (score, entry.word));
        }
    }
}

fn word_candidate(edge: &Edge, previous: Option<&str>) -> Candidate {
    Candidate {
        text: edge.text.clone(),
        consumed: edge.end,
        words: vec![edge.text.clone()],
        pairs: previous
            .map(|p| (p.to_string(), edge.text.clone()))
            .into_iter()
            .collect(),
        last_word: Some(edge.text.clone()),
        learn: edge
            .key
            .iter()
            .map(|key| NewWord {
                key: key.clone(),
                text: edge.text.clone(),
            })
            .collect(),
    }
}

fn record<'a>(found: &mut Found<'a>, end: usize, entry: Entry<'a>, score: WordScore) {
    let slot = found.entry((end, entry.id)).or_insert((
        WordScore {
            extra: f64::NEG_INFINITY,
            ..score
        },
        entry.word,
    ));
    if score.log_prob + score.extra > slot.0.log_prob + slot.0.extra {
        slot.0 = score;
    }
}

fn add_source(
    slot: &mut Vec<(Option<u32>, f64, Link)>,
    context: Option<u32>,
    score: f64,
    link: Link,
) {
    match slot.iter_mut().find(|(c, _, _)| *c == context) {
        Some(source) => {
            if score > source.1 {
                *source = (context, score, link);
            }
        }
        None => slot.push((context, score, link)),
    }
}

fn completion(table: &[Vec<(Option<u32>, f64)>], end: usize, context: Option<u32>) -> f64 {
    table
        .get(end)
        .and_then(|slot| slot.iter().find(|(c, _)| *c == context))
        .map_or(f64::NEG_INFINITY, |&(_, value)| value)
}

fn best_path<'a>(
    edges: &'a [Vec<Edge>],
    forward: &[Vec<(f64, Link)>],
    n: usize,
    end: impl Fn(usize, &Edge) -> f64,
) -> Option<Vec<&'a Edge>> {
    let mut last: Option<(f64, (usize, usize))> = None;
    for (start, (list, scores)) in edges.iter().zip(forward).enumerate() {
        for (index, (edge, &(score, _))) in list.iter().zip(scores).enumerate() {
            if edge.end != n || !score.is_finite() {
                continue;
            }
            let score = score + end(start, edge);
            if last.is_none_or(|(best, _)| score > best) {
                last = Some((score, (start, index)));
            }
        }
    }
    let mut path = Vec::new();
    let mut link = last.map(|(_, at)| at);
    while let Some((start, index)) = link {
        path.push(edges.get(start)?.get(index)?);
        if path.len() > n {
            return None;
        }
        link = forward.get(start)?.get(index)?.1;
    }
    path.reverse();
    (!path.is_empty()).then_some(path)
}

fn candidate_from_path(path: &[&Edge], n: usize, previous: Option<&str>) -> Candidate {
    let mut pairs = Vec::new();
    let mut before = previous;
    for edge in path {
        if edge.kind == Kind::Word {
            if let Some(first) = before {
                pairs.push((first.to_string(), edge.text.clone()));
            }
            before = Some(edge.text.as_str());
        } else {
            before = None;
        }
    }
    Candidate {
        text: path.iter().map(|e| e.text.as_str()).collect(),
        consumed: n,
        words: path
            .iter()
            .filter(|e| e.kind == Kind::Word)
            .map(|e| e.text.clone())
            .collect(),
        pairs,
        last_word: path
            .last()
            .filter(|e| e.kind == Kind::Word)
            .map(|e| e.text.clone()),
        learn: new_words(path),
    }
}

fn new_words(path: &[&Edge]) -> Vec<NewWord> {
    let mut out: Vec<NewWord> = Vec::new();
    let mut run: Option<NewWord> = None;
    for edge in path {
        match (edge.kind, &edge.key) {
            (Kind::Fallback, Some(key)) => {
                let word = run.get_or_insert_with(|| NewWord {
                    key: String::new(),
                    text: String::new(),
                });
                word.key.push_str(key);
                word.text.push_str(&edge.text);
            }
            (kind, key) => {
                out.extend(run.take());
                if let (Kind::Word, Some(key)) = (kind, key) {
                    out.push(NewWord {
                        key: key.clone(),
                        text: edge.text.clone(),
                    });
                }
            }
        }
    }
    out.extend(run);
    out
}

fn push_unique(out: &mut Vec<Candidate>, candidate: Candidate) {
    if !out.iter().any(|c| c.text == candidate.text) {
        out.push(candidate);
    }
}

/// Drops whitespace, which only marks a syllable break, and collapses 3 or more of the same
/// letter to 2. Returns the letters, the typed position of each (plus the typed length) and
/// for each position whether a syllable break comes before it.
fn prepare(input: &str) -> (String, Vec<usize>, Vec<bool>) {
    let mut text = String::with_capacity(input.len());
    let mut starts = Vec::new();
    let mut breaks = vec![false];
    let mut last: Option<char> = None;
    let mut run = 0;
    let mut typed = 0;
    let mut pending_break = false;
    for (index, ch) in input.chars().enumerate() {
        typed = index + 1;
        if ch.is_whitespace() {
            pending_break = !text.is_empty();
            last = None;
            continue;
        }
        run = match last {
            Some(previous) if ch.is_ascii_alphabetic() && previous.eq_ignore_ascii_case(&ch) => {
                run + 1
            }
            _ => 1,
        };
        last = Some(ch);
        if run > 2 {
            text.pop();
            starts.pop();
            breaks.pop();
        }
        if let Some(slot) = breaks.last_mut() {
            *slot = *slot || pending_break;
        }
        pending_break = false;
        text.push(ch);
        starts.push(index);
        breaks.push(false);
    }
    starts.push(typed);
    if let Some(slot) = breaks.last_mut() {
        *slot = pending_break;
    }
    (text, starts, breaks)
}

fn crosses(breaks: &[bool], start: usize, end: usize) -> bool {
    breaks
        .get(start + 1..end)
        .is_some_and(|inside| inside.contains(&true))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const DICT: &str = "\
mingalarpar\tမင်္ဂလာပါ\t1200
kyayzu\tကျေးဇူး\t1500
tin\tတင်\t1000
par\tပါ\t9000
tal\tတယ်\t8000
chit\tချစ်\t1200
sar\tစား\t1800
sar\tစာ\t1300
lar\tလာ\t2500
";

    const PAIR_DICT: &str = "\
bal\tဘယ်\t1000
pal\tပဲ\t3000
hmar\tမှာ\t2000
di\tဒီ\t2000
nay\tနေ\t3000
nay\tနေ့\t1500
";

    fn converter_full(dict: &str, pairs: &str, syllables: &str) -> Converter {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec");
        let spec = Spec::load(&dir).unwrap();
        let variants = Variants::load(&dir, &spec).unwrap();
        let dict = Dictionary::parse(dict).unwrap();
        let pairs = Pairs::parse(pairs, &dict).unwrap();
        let syllables = Syllables::parse(syllables).unwrap();
        Converter::new(dict, pairs, syllables, spec, variants)
    }

    fn converter_with(dict: &str, pairs: &str) -> Converter {
        converter_full(dict, pairs, "")
    }

    fn converter_scored(dict: &str, piece_penalty: f64, fallback_share: f64) -> Converter {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec");
        let spec = Spec::load(&dir).unwrap();
        let rules = std::fs::read_to_string(dir.join("variant-rules.toml"))
            .unwrap()
            .replace(
                "piece_penalty = 0.0",
                &format!("piece_penalty = {piece_penalty:?}"),
            )
            .replace(
                "fallback_share = 0.5",
                &format!("fallback_share = {fallback_share:?}"),
            );
        let variants = Variants::parse(&rules, &spec).unwrap();
        assert_eq!(variants.scoring.piece_penalty, piece_penalty);
        assert_eq!(variants.scoring.fallback_share, fallback_share);
        let dict = Dictionary::parse(dict).unwrap();
        Converter::new(dict, Pairs::default(), Syllables::default(), spec, variants)
    }

    fn spelled(c: &Converter, syllables: &[(&str, &str)]) -> String {
        syllables
            .iter()
            .map(|(onset, rime)| c.spec.spellings(onset, rime).into_iter().next().unwrap())
            .collect()
    }

    #[test]
    fn fallback_prefers_closed_syllables_on_a_tie() {
        let c = converter_with("sar\tစား\t10\n", "");
        assert_eq!(
            texts(&c, "mingalarpar").first().map(String::as_str),
            Some("မင်းဂလာပါ")
        );
    }

    #[test]
    fn fallback_splits_by_syllable_counts() {
        let common = "lar\t0\t40\npar\t0\t40\n";
        let c = converter_full(
            "sar\tစား\t10\n",
            "",
            &format!("min\t50\t0\nga\t0\t50\nmi\t1\t0\nnga\t0\t1\n{common}"),
        );
        let expected = spelled(&c, &[("m", "in"), ("g", "a"), ("l", "ar"), ("p", "ar")]);
        assert_eq!(texts(&c, "mingalarpar").first(), Some(&expected));
        let c = converter_full(
            "sar\tစား\t10\n",
            "",
            &format!("min\t1\t0\nga\t0\t1\nmi\t50\t0\nnga\t0\t50\n{common}"),
        );
        let expected = spelled(&c, &[("m", "i"), ("ng", "a"), ("l", "ar"), ("p", "ar")]);
        assert_eq!(texts(&c, "mingalarpar").first(), Some(&expected));
    }

    #[test]
    fn a_common_vowel_syllable_does_not_take_the_consonant_before_it() {
        let counts = "a\t645\t120\nmin\t15\t18\nga\t10\t24\nmi\t37\t31\nnga\t5\t0\nlar\t9\t28\npar\t22\t32\naung\t12\t10\n";
        let c = converter_full("sar\tစား\t10\n", "", counts);
        assert_eq!(
            texts(&c, "mingalarpar").first().map(String::as_str),
            Some("မင်းဂလာပါ")
        );
        assert_eq!(
            texts(&c, "aungaung").first().map(String::as_str),
            Some("အောင်အောင်")
        );
    }

    fn converter() -> Converter {
        converter_with(DICT, "")
    }

    fn texts(c: &Converter, input: &str) -> Vec<String> {
        c.candidates(input, &UserModel::default(), None)
            .into_iter()
            .map(|c| c.text)
            .collect()
    }

    #[test]
    fn word_pairs_change_the_best_path() {
        let without = converter_with(PAIR_DICT, "");
        assert_eq!(
            texts(&without, "balhmar").first().map(String::as_str),
            Some("ပဲမှာ")
        );
        let with = converter_with(PAIR_DICT, "ဘယ်\tမှာ\t500\n");
        let cands = with.candidates("balhmar", &UserModel::default(), None);
        assert_eq!(cands.first().map(|c| c.text.as_str()), Some("ဘယ်မှာ"));
        assert_eq!(
            cands.first().and_then(|c| c.last_word.as_deref()),
            Some("မှာ")
        );
        assert_eq!(cands.get(1).map(|c| c.text.as_str()), Some("ဘယ်"));
    }

    #[test]
    fn the_previous_word_is_context() {
        let c = converter_with(PAIR_DICT, "ဒီ\tနေ့\t400\n");
        let top = |previous| {
            c.candidates("nay", &UserModel::default(), previous)
                .into_iter()
                .next()
                .map(|c| c.text)
        };
        assert_eq!(top(None).as_deref(), Some("နေ"));
        assert_eq!(top(Some("ဒီ")).as_deref(), Some("နေ့"));
        assert_eq!(top(Some("မရှိ")).as_deref(), Some("နေ"));
        assert_eq!(texts(&c, "dinay").first().map(String::as_str), Some("ဒီနေ့"));
    }

    #[test]
    fn user_pair_picks_follow_the_previous_word() {
        let c = converter_with(PAIR_DICT, "");
        let mut user = UserModel::default();
        let pair = [("ဒီ".to_string(), "နေ့".to_string())];
        user.record(&[], &pair);
        user.record(&[], &pair);
        let top = |previous| {
            c.candidates("nay", &user, previous)
                .into_iter()
                .next()
                .map(|c| c.text)
        };
        assert_eq!(top(None).as_deref(), Some("နေ"));
        assert_eq!(top(Some("ဒီ")).as_deref(), Some("နေ့"));
        assert_eq!(
            c.candidates("dinay", &user, None)
                .first()
                .map(|c| c.text.as_str()),
            Some("ဒီနေ့")
        );
    }

    #[test]
    fn candidates_list_their_adjacent_word_pairs() {
        let c = converter_with(PAIR_DICT, "");
        let pairs = |input, previous| {
            c.candidates(input, &UserModel::default(), previous)
                .into_iter()
                .next()
                .map(|c| c.pairs)
                .unwrap_or_default()
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(pairs("palhmar", None), [pair("ပဲ", "မှာ")]);
        assert_eq!(
            pairs("palhmar", Some("ဒီ")),
            [pair("ဒီ", "ပဲ"), pair("ပဲ", "မှာ")]
        );
        assert_eq!(pairs("palqhmar", None), []);
    }

    #[test]
    fn a_space_is_a_syllable_break_inside_a_word() {
        let c = converter();
        let top = |input| texts(&c, input).first().cloned();
        assert_eq!(top("min ga lar par").as_deref(), Some("မင်္ဂလာပါ"));
        assert_eq!(top("kyay zu tin par tal").as_deref(), Some("ကျေးဇူးတင်ပါတယ်"));
        assert_eq!(top("kyayzu  tin "), top("kyayzutin"));
        assert_eq!(top(" lar"), top("lar"));
        assert!(!texts(&c, "t al").iter().any(|t| t == "တယ်"));
        assert!(!texts(&c, "ta l").iter().any(|t| t == "တယ်"));
        assert!(texts(&c, "kyay zu tin").iter().all(|t| !t.contains(' ')));
    }

    #[test]
    fn a_part_word_takes_the_space_after_it() {
        let c = converter();
        let input = "kyay zu tin";
        let found = c.candidates(input, &UserModel::default(), None);
        let part = found.iter().find(|x| x.text == "ကျေးဇူး").unwrap();
        assert_eq!(part.consumed, "kyay zu ".len());
        assert!(found.iter().all(|x| x.consumed <= input.len()));
        let (text, starts, breaks) = prepare("oo  ooo xx");
        assert_eq!(text, "ooooxx");
        assert_eq!(starts, [0, 1, 4, 6, 8, 9, 10]);
        assert_eq!(breaks, [false, false, true, false, true, false, false]);
    }

    #[test]
    fn a_word_that_often_ends_a_sentence_wins_at_the_end_of_a_phrase() {
        let dict = "shi\tရှိ\t900\nlar\tလာ\t610\nlar\tလား\t580\ntal\tတယ်\t800\n";
        let first = |c: &Converter, input: &str| texts(c, input).into_iter().next().unwrap();
        let mut c = converter_with(dict, "ရှိ\tလာ\t13\nရှိ\tလား\t10\n");
        assert_eq!(first(&c, "shi lar"), "ရှိလာ");
        let pairs = std::mem::take(&mut c.pairs);
        c.pairs = pairs.with_ends("လား\t130\nလာ\t2\n", &c.dict).unwrap();
        assert_eq!(first(&c, "shi lar"), "ရှိလား");
        assert_eq!(first(&c, "lar"), "လာ");
        assert_eq!(first(&c, "shi lar tal"), "ရှိလာတယ်");
    }

    #[test]
    fn a_word_typed_as_its_own_key_beats_a_variant() {
        let dict = "kyi\tကြီး\t90000\ngyi\tဂျီ\t2000\nnay\tနေ\t3000\npar\tပါ\t9000\n\
                    naypar\tနေပါ\t1\n";
        let c = converter_with(dict, "");
        let top = |input| texts(&c, input).first().cloned();
        assert_eq!(top("gyi").as_deref(), Some("ဂျီ"));
        assert!(texts(&c, "gyi").iter().any(|t| t == "ကြီး"));
        assert_eq!(top("kyi").as_deref(), Some("ကြီး"));
        let found = c.candidates("naypar", &UserModel::default(), None);
        assert_eq!(found.first().map(|x| x.words.len()), Some(2));
        let rare = converter_with(&dict.replace("ဂျီ\t2000", "ဂျီ\t10"), "");
        assert_eq!(texts(&rare, "gyi").first().map(String::as_str), Some("ကြီး"));
    }

    #[test]
    fn a_spoken_key_reaches_its_word_but_never_first_alone() {
        let dict = "tal\tတယ်\t8000\nthi\tသည်\t9000\nkyaw\tကျော်\t500\nthu\tသူ\t3000\n";
        let pairs = "သူ\tသည်\t5000\n";
        let spoken = SpokenKeys::parse("သည်\ttal thi\n").unwrap();
        let plain = converter_with(dict, pairs);
        let with = converter_with(dict, pairs).with_spoken_keys(spoken);
        assert!(!texts(&plain, "tal").iter().any(|t| t == "သည်"));
        let found = texts(&with, "tal");
        assert_eq!(found.first().map(String::as_str), Some("တယ်"));
        assert!(found.iter().any(|t| t == "သည်"));
        assert_eq!(texts(&with, "thi").first().map(String::as_str), Some("သည်"));
        let after = with.candidates("tal", &UserModel::default(), Some("သူ"));
        assert_eq!(after.first().map(|c| c.text.as_str()), Some("တယ်"));
    }

    #[test]
    fn an_exact_alias_key_puts_its_word_first() {
        let dict = "par\tပါ\t9000\npyi\tပြီ\t1200\np\tပြီ\t1200\nbar\tဘာ\t1500\nbr\tဘာ\t1500\n\
                    lal\tလဲ\t1000\nll\tလဲ\t1000\nlal\tလည်း\t5000\n";
        let aliases = Aliases::parse("ပြီ\tpyi p\nဘာ\tbar br\nလဲ\tlal ll\n").unwrap();
        let plain = converter_with(dict, "");
        let with = converter_with(dict, "").with_aliases(aliases);
        let top = |c: &Converter, input| texts(c, input).first().cloned();
        for (input, word) in [("p", "ပြီ"), ("br", "ဘာ"), ("ll", "လဲ")] {
            assert_eq!(top(&with, input).as_deref(), Some(word), "{input}");
            assert_eq!(texts(&with, input).iter().filter(|t| *t == word).count(), 1);
        }
        for input in ["pa", "par", "lal", "pp", "pyi"] {
            assert_eq!(top(&with, input), top(&plain, input), "{input}");
        }
        assert_eq!(top(&with, "LL").as_deref(), Some("လဲ"));
    }

    #[test]
    fn alias_keys_are_the_keys_after_the_first() {
        let aliases =
            Aliases::parse("# comment\nပြီ\tpyi p\nလား\tlar lr lrr\nမားစ်\tmars\n").unwrap();
        assert_eq!(aliases.words("p"), ["ပြီ"]);
        assert_eq!(aliases.words("lrr"), ["လား"]);
        assert!(aliases.words("pyi").is_empty());
        assert!(aliases.words("mars").is_empty());
        for (text, line) in [("ပြီ pyi\n", 1), ("#\nပြီ\tPyi\n", 2), ("ပြီ\t\n", 1)]
        {
            assert_eq!(
                Aliases::parse(text).err().map(|e| e.0),
                Some(line),
                "{text:?}"
            );
        }
    }

    fn latin_converter(keep: &str) -> Converter {
        let dict = "konepani\tကုမ္ပဏီ\t3253\ncompany\tကုမ္ပဏီ\t3253\ntibwi\tတီဗွီ\t167\n\
                    tv\tတီဗွီ\t167\nkat\tကဒ်\t900\ncard\tကဒ်\t900\nkat\tကတ်\t700\n\
                    card\tကတ်\t700\nkaung\tကောင်း\t5000\n";
        let english = EnglishKeys::parse("ကုမ္ပဏီ\tcompany\nတီဗွီ\ttv\nကဒ်\tcard\nကတ်\tcard\n").unwrap();
        let keep = KeepLatin::parse(keep, &english);
        converter_with(dict, "").with_latin(english, keep)
    }

    #[test]
    fn an_english_key_offers_the_latin_as_typed_second() {
        let c = latin_converter("tv\n");
        assert_eq!(texts(&c, "company")[..2], ["ကုမ္ပဏီ", "company"]);
        assert_eq!(texts(&c, "Company")[..2], ["ကုမ္ပဏီ", "Company"]);
        assert_eq!(texts(&c, "card")[..3], ["ကဒ်", "card", "ကတ်"]);
        let after = c.candidates("company", &UserModel::default(), Some("ကောင်း"));
        let latin = &after[1];
        assert_eq!((latin.text.as_str(), latin.consumed), ("company", 7));
        assert!(latin.words.is_empty() && latin.pairs.is_empty() && latin.learn.is_empty());
        assert_eq!(latin.last_word, None);
    }

    #[test]
    fn a_keep_latin_key_offers_the_latin_first() {
        let c = latin_converter("tv\n");
        assert_eq!(texts(&c, "tv")[..2], ["tv", "တီဗွီ"]);
        assert_eq!(texts(&c, "TV")[..2], ["TV", "တီဗွီ"]);
        let plain = latin_converter("");
        assert_eq!(texts(&plain, "tv")[..2], ["တီဗွီ", "tv"]);
    }

    #[test]
    fn a_space_at_the_end_still_offers_the_latin_but_a_phrase_does_not() {
        let c = latin_converter("tv\n");
        let list = c.candidates("tv ", &UserModel::default(), None);
        assert_eq!((list[0].text.as_str(), list[0].consumed), ("tv ", 3));
        assert_eq!(texts(&c, "company ")[..2], ["ကုမ္ပဏီ", "company "]);
        for input in [
            "company kaung",
            "comp any",
            "company tv",
            "kaung",
            "companyy",
        ] {
            let list = texts(&c, input);
            assert!(
                !list
                    .iter()
                    .any(|t| t == input || t == "company" || t == "tv"),
                "{input}: {list:?}"
            );
        }
    }

    #[test]
    fn english_alias_keys_are_typed_as_they_are() {
        let dict = "challsi\tချယ်လ်ဆီး\t50\nchelsea\tချယ်လ်ဆီး\t50\nbayl\tဘေလ်\t60\n\
                    bill\tဘေလ်\t60\npar\tပါ\t900\nbi\tဘိ\t30\n";
        let c = converter_with(dict, "");
        let top = |input| texts(&c, input).first().cloned();
        assert_eq!(top("chelsea").as_deref(), Some("ချယ်လ်ဆီး"));
        assert_eq!(top("challsi").as_deref(), Some("ချယ်လ်ဆီး"));
        assert_eq!(top("bill").as_deref(), Some("ဘေလ်"));
        assert_eq!(top("billpar").as_deref(), Some("ဘေလ်ပါ"));
        assert!(texts(&c, "chels").iter().any(|t| t == "ချယ်လ်ဆီး"));
        assert_eq!(
            texts(&c, "chelsea")
                .iter()
                .filter(|t| *t == "ချယ်လ်ဆီး")
                .count(),
            1
        );
    }

    #[test]
    fn reviewed_keys_and_their_variants() {
        let dict = "althi\tဧည့်သည်\t500\ndyathtu\tဒြပ်ထု\t160\nsaw\tစဝ်\t400\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("althi", "ဧည့်သည်"),
            ("aethi", "ဧည့်သည်"),
            ("ehthi", "ဧည့်သည်"),
            ("ethi", "ဧည့်သည်"),
            ("dyathtu", "ဒြပ်ထု"),
            ("drathtu", "ဒြပ်ထု"),
            ("jathtu", "ဒြပ်ထု"),
            ("saw", "စဝ်"),
            ("sao", "စဝ်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn auk_is_also_typed_out_ouk_aut_and_owk() {
        let dict = "lauk\tလောက်\t500\nlote\tလုပ်\t400\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("lout", "လောက်"),
            ("louk", "လောက်"),
            ("laut", "လောက်"),
            ("lowk", "လောက်"),
            ("lauk", "လောက်"),
            ("lote", "လုပ်"),
            ("lok", "လုပ်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn ha_hto_onsets_are_typed_in_either_order() {
        let dict = "hmar\tမှာ\t900\nhnin\tနှင်း\t300\nhla\tလှ\t400\nhngar\tငှား\t200\n\
                    hnyi\tညှိ\t200\nhwet\tဝှက်\t200\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("mhar", "မှာ"),
            ("hmar", "မှာ"),
            ("nhin", "နှင်း"),
            ("hnin", "နှင်း"),
            ("lha", "လှ"),
            ("hla", "လှ"),
            ("nghar", "ငှား"),
            ("hngar", "ငှား"),
            ("nyhi", "ညှိ"),
            ("hnyi", "ညှိ"),
            ("whet", "ဝှက်"),
            ("hwet", "ဝှက်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn chat_spellings_of_rimes() {
        let dict = "kar\tကား\t500\nnay\tနေ\t500\nmin\tမင်း\t500\nnaw\tနော်\t500\n\
                    tal\tတယ်\t500\nkaung\tကောင်း\t500\nphone\tဖုန်း\t500\nhtote\tထုတ်\t500\n\
                    seik\tစိတ်\t500\nkyun\tကျွန်း\t500\nlut\tလွတ်\t500\nein\tအိမ်\t500\n\
                    kan\tကမ်း\t500\nku\tကူ\t500\ndi\tဒီ\t500\nkauk\tကောက်\t500\n\
                    naing\tနိုင်\t500\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("karr", "ကား"),
            ("naye", "နေ"),
            ("ney", "နေ"),
            ("minn", "မင်း"),
            ("myn", "မင်း"),
            ("mynn", "မင်း"),
            ("now", "နော်"),
            ("naww", "နော်"),
            ("nort", "နော်"),
            ("tell", "တယ်"),
            ("koung", "ကောင်း"),
            ("kong", "ကောင်း"),
            ("kaungg", "ကောင်း"),
            ("phohn", "ဖုန်း"),
            ("phome", "ဖုန်း"),
            ("htoat", "ထုတ်"),
            ("sake", "စိတ်"),
            ("sape", "စိတ်"),
            ("kyoon", "ကျွန်း"),
            ("loot", "လွတ်"),
            ("look", "လွတ်"),
            ("einn", "အိမ်"),
            ("ainn", "အိမ်"),
            ("kann", "ကမ်း"),
            ("kue", "ကူ"),
            ("kuu", "ကူ"),
            ("dii", "ဒီ"),
            ("kaunt", "ကောက်"),
            ("nime", "နိုင်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn rimes_measured_on_typed_text() {
        let dict = "lite\tလိုက်\t500\nein\tအိမ်\t500\nku\tကု\t500\nlal\tလဲ\t500\n\
                    ti\tတီ\t500\npet\tပက်\t500\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("laite", "လိုက်"),
            ("eim", "အိမ်"),
            ("kou", "ကု"),
            ("lair", "လဲ"),
            ("te", "တီ"),
            ("pat", "ပက်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn chat_spellings_of_onsets() {
        let dict = "phyit\tဖြစ်\t500\nkyayzu\tကျေးဇူး\t500\nchit\tချစ်\t500\n\
                    gyapan\tဂျပန်\t500\nthwar\tသွား\t500\npyan\tပြန်\t500\n\
                    myan\tမြန်\t500\nkyan\tကြမ်း\t500\nchin\tခြင်း\t500\nphyu\tဖြူ\t500\n\
                    byuhar\tဗျူဟာ\t500\ngyo\tဂြိုဟ်\t500\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("phit", "ဖြစ်"),
            ("jayzu", "ကျေးဇူး"),
            ("jit", "ချစ်"),
            ("japan", "ဂျပန်"),
            ("twar", "သွား"),
            ("pran", "ပြန်"),
            ("mran", "မြန်"),
            ("kran", "ကြမ်း"),
            ("khrin", "ခြင်း"),
            ("phru", "ဖြူ"),
            ("bruhar", "ဗျူဟာ"),
            ("gro", "ဂြိုဟ်"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn onsets_measured_on_typed_text() {
        let dict = "shaw\tလျှော်\t500\nchit\tချစ်\t500\ndi\tဒီ\t500\nywar\tရွာ\t500\n";
        let c = converter_with(dict, "");
        for (input, expected) in [
            ("lyaw", "လျှော်"),
            ("chyit", "ချစ်"),
            ("dhi", "ဒီ"),
            ("yar", "ရွာ"),
        ] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some(expected),
                "{input}"
            );
        }
    }

    #[test]
    fn three_or_more_repeated_letters_count_as_two() {
        let dict = "kaung\tကောင်း\t500\nkg\tကောင်း\t500\nlar\tလား\t500\nlrr\tလား\t500\n\
                    kalloyi\tကယ်လ်လိုရီ\t50\n";
        let c = converter_with(dict, "");
        let cands = c.candidates("kglrrrr", &UserModel::default(), None);
        let full = cands.first();
        assert_eq!(full.map(|c| c.text.as_str()), Some("ကောင်းလား"));
        assert_eq!(full.map(|c| c.consumed), Some(7));
        let first = cands.iter().find(|c| c.text == "ကောင်း");
        assert_eq!(first.map(|c| c.consumed), Some(2));
        assert_eq!(
            texts(&c, "kallloyi").first().map(String::as_str),
            Some("ကယ်လ်လိုရီ")
        );
        let collapse = |input| {
            let (text, starts, _) = prepare(input);
            (text, starts)
        };
        assert_eq!(collapse("lrrr"), ("lrr".to_string(), vec![0, 1, 3, 4]));
        assert_eq!(
            collapse("Rrr''''"),
            ("Rr''''".to_string(), vec![0, 2, 3, 4, 5, 6, 7])
        );
    }

    #[test]
    fn a_finished_syllable_is_not_extended() {
        let dict = "ko\tကို\t5000\naung\tအောင်\t3000\nkyaw\tကျော်\t1500\n\
                    kyawnaing\tကျော်နိုင်\t50000\naungkyawnaing\tအောင်ကျော်နိုင်\t40000\n";
        let c = converter_with(dict, "");
        let kyaw = texts(&c, "kyaw");
        assert_eq!(kyaw.first().map(String::as_str), Some("ကျော်"));
        let longer = kyaw.iter().position(|t| t == "ကျော်နိုင်");
        assert!(longer.is_some_and(|i| i > 0), "{kyaw:?}");
        let phrase = texts(&c, "koaungkyaw");
        assert_eq!(phrase.first().map(String::as_str), Some("ကိုအောင်ကျော်"));
        assert!(!phrase.iter().any(|t| t.contains("ကျော်နိုင်")), "{phrase:?}");
        let name = texts(&c, "aungkyaw");
        assert_eq!(name.first().map(String::as_str), Some("အောင်ကျော်"));
        assert!(name.contains(&"အောင်ကျော်နိုင်".to_string()), "{name:?}");
    }

    #[test]
    fn a_spelling_that_matches_nothing_does_not_end_in_a_long_word() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec");
        let spec = Spec::load(&dir).unwrap();
        let rules = std::fs::read_to_string(dir.join("variant-rules.toml")).unwrap();
        let without_auk: Vec<&str> = rules
            .split("[[rule]]")
            .filter(|block| !block.contains("canonical = \"auk\""))
            .collect();
        let variants = Variants::parse(&without_auk.join("[[rule]]"), &spec).unwrap();
        let dict = Dictionary::parse(
            "lo\tလို့\t5000\nu\tဦး\t3000\nuhtinkyaw\tဦးထင်ကျော်\t40000\ntal\tတယ်\t8000\n\
             htin\tထင်\t900\n",
        )
        .unwrap();
        let c = Converter::new(dict, Pairs::default(), Syllables::default(), spec, variants);
        let lout = texts(&c, "lout");
        assert!(!lout.iter().any(|t| t.contains("ဦးထင်ကျော်")), "{lout:?}");
    }

    #[test]
    fn piece_penalty_prefers_fewer_pieces() {
        let dict = "sar\tစာ\t100\ntin\tတင်\t100\nsartin\tစာတင်း\t10\n";
        let top = |piece| {
            texts(&converter_scored(dict, piece, 0.5), "sartin")
                .first()
                .cloned()
        };
        assert_eq!(top(0.0).as_deref(), Some("စာတင်"));
        assert_eq!(top(2.0).as_deref(), Some("စာတင်း"));
    }

    fn new_word(key: &str, text: &str) -> NewWord {
        NewWord {
            key: key.to_string(),
            text: text.to_string(),
        }
    }

    #[test]
    fn a_run_of_fallback_syllables_is_one_new_word() {
        let c = converter_with(PAIR_DICT, "");
        let cands = c.candidates("dikyawzin", &UserModel::default(), None);
        let full = cands.iter().find(|c| c.text == "ဒီကျော်ဇင်").unwrap();
        assert_eq!(full.learn, [new_word("kyawzin", "ကျော်ဇင်")]);
        let first = cands.iter().find(|c| c.text == "ဒီ").unwrap();
        assert!(first.learn.is_empty());
        let cands = c.candidates("kyawzin", &UserModel::default(), None);
        let other = cands.iter().find(|c| c.text == "ကျော").unwrap();
        assert_eq!(other.consumed, 4);
        assert_eq!(other.learn, [new_word("kyaw", "ကျော")]);
    }

    #[test]
    fn a_learned_word_comes_first_only_for_its_own_spelling() {
        let c = converter_with(PAIR_DICT, "");
        let mut user = UserModel::default();
        user.learn(&[new_word("hmar", "မှား")]);
        let list = |input: &str| -> Vec<String> {
            c.candidates(input, &user, None)
                .into_iter()
                .map(|c| c.text)
                .collect()
        };
        assert_eq!(texts(&c, "hmar").first().map(String::as_str), Some("မှာ"));
        assert_eq!(list("hmar").first().map(String::as_str), Some("မှား"));
        let variant = list("mhar");
        assert_eq!(variant.first().map(String::as_str), Some("မှာ"));
        assert!(variant.iter().any(|t| t == "မှား"));
        let learned = c.candidates("hmar", &user, None);
        assert_eq!(
            learned.first().map(|c| c.learn.clone()),
            Some(vec![new_word("hmar", "မှား")])
        );
    }

    #[test]
    fn a_learned_word_is_used_inside_a_phrase() {
        let c = converter_with(PAIR_DICT, "");
        let mut user = UserModel::default();
        user.learn(&[new_word("kyaw", "ကျော")]);
        let cands = c.candidates("dikyawzin", &user, None);
        let top = cands.first().unwrap();
        assert_eq!(top.text, "ဒီကျောဇင်");
        assert_eq!(top.learn, [new_word("kyaw", "ကျော"), new_word("zin", "ဇင်")]);
        assert_eq!(
            c.candidates("kyaw", &user, None)
                .first()
                .map(|c| c.text.as_str()),
            Some("ကျော")
        );
        user.forget("ကျော");
        assert_eq!(
            c.candidates("dikyawzin", &user, None)
                .iter()
                .find(|c| c.text.starts_with("ဒီကျော"))
                .map(|c| c.text.as_str()),
            Some("ဒီကျော်ဇင်")
        );
    }

    #[test]
    fn a_phrase_of_one_letter_pieces_comes_after_its_first_word() {
        let dict = "lo\tလို့\t5000\nu\tဦး\t3000\npar\tပါ\t9000\n";
        let on = texts(&converter_scored(dict, 0.0, 0.5), "loup");
        assert_eq!(on.first().map(String::as_str), Some("လို့"), "{on:?}");
        assert_eq!(on.get(1).map(String::as_str), Some("လို့ဦးပါ"), "{on:?}");
        let off = texts(&converter_scored(dict, 0.0, 0.0), "loup");
        assert_eq!(off.first().map(String::as_str), Some("လို့ဦးပါ"), "{off:?}");
        let phrase = texts(&converter_scored(DICT, 0.0, 0.5), "kyayzutinp");
        assert_eq!(phrase.first().map(String::as_str), Some("ကျေးဇူးတင်ပါ"));
    }

    #[test]
    fn finds_a_multi_syllable_word_with_kinzi() {
        let c = converter();
        assert_eq!(
            texts(&c, "mingalarpar").first().map(String::as_str),
            Some("မင်္ဂလာပါ")
        );
    }

    #[test]
    fn segments_a_phrase() {
        let c = converter();
        let cands = c.candidates("kyayzutinpartal", &UserModel::default(), None);
        assert_eq!(cands.first().map(|c| c.text.as_str()), Some("ကျေးဇူးတင်ပါတယ်"));
        assert_eq!(cands.first().map(|c| c.words.len()), Some(4));
        let first_word = cands.iter().find(|c| c.text == "ကျေးဇူး").unwrap();
        assert_eq!(first_word.consumed, 6);
    }

    #[test]
    fn applies_variant_rules() {
        let c = converter();
        assert_eq!(
            texts(&c, "mingalaba").first().map(String::as_str),
            Some("မင်္ဂလာပါ")
        );
        assert_eq!(
            texts(&c, "chitde").first().map(String::as_str),
            Some("ချစ်တယ်")
        );
        assert_eq!(
            texts(&c, "jayzu").first().map(String::as_str),
            Some("ကျေးဇူး")
        );
    }

    #[test]
    fn ranks_by_frequency() {
        let c = converter();
        let t = texts(&c, "sar");
        assert_eq!(t.first().map(String::as_str), Some("စား"));
        assert!(t.contains(&"စာ".to_string()));
    }

    #[test]
    fn no_duplicates_or_words_that_strand_letters() {
        let c = converter();
        assert_eq!(texts(&c, "sar"), vec!["စား", "စာ", "ဆာ"]);
        let t = texts(&c, "mingalarpar");
        assert_eq!(t.iter().filter(|s| *s == "မင်္ဂလာပါ").count(), 1);
    }

    #[test]
    fn user_picks_raise_a_word() {
        let c = converter();
        let mut user = UserModel::default();
        user.record(&["စာ".to_string(), "စာ".to_string()], &[]);
        let top = c
            .candidates("sar", &user, None)
            .into_iter()
            .next()
            .map(|c| c.text);
        assert_eq!(top.as_deref(), Some("စာ"));
    }

    #[test]
    fn offers_words_while_the_last_syllable_is_typed() {
        let c = converter();
        for input in ["mingalarp", "mingalarpa", "mingalarb"] {
            assert_eq!(
                texts(&c, input).first().map(String::as_str),
                Some("မင်္ဂလာပါ"),
                "{input}"
            );
        }
        let longer = texts(&c, "mingal");
        assert_ne!(longer.first().map(String::as_str), Some("မင်္ဂလာပါ"));
        assert!(longer.contains(&"မင်္ဂလာပါ".to_string()));
        assert_eq!(
            texts(&c, "kyayzutinp").first().map(String::as_str),
            Some("ကျေးဇူးတင်ပါ")
        );
        let cands = c.candidates("kyay", &UserModel::default(), None);
        let thanks = cands.iter().find(|c| c.text == "ကျေးဇူး").unwrap();
        assert_eq!(thanks.consumed, 4);
        assert_eq!(texts(&c, "sar"), vec!["စား", "စာ", "ဆာ"]);
    }

    #[test]
    fn falls_back_to_syllables() {
        let c = converter();
        let t = texts(&c, "kyaw");
        assert_eq!(t.first().map(String::as_str), Some("ကျော်"));
        assert!(t.contains(&"ကျော".to_string()));
        assert_eq!(
            texts(&c, "kyawtal").first().map(String::as_str),
            Some("ကျော်တယ်")
        );
    }

    #[test]
    fn passes_digits_and_punctuation_through() {
        let c = converter();
        assert_eq!(texts(&c, "lar2!").first().map(String::as_str), Some("လာ2!"));
        assert_eq!(texts(&c, "Lar").first().map(String::as_str), Some("လာ"));
    }

    #[test]
    fn odd_input_does_not_panic() {
        let c = converter();
        let long_a = "a".repeat(60);
        let long_ng = "ng".repeat(30);
        for input in [
            "",
            "q",
            "xxxxxxxx",
            "ß🙂",
            "a b",
            long_a.as_str(),
            long_ng.as_str(),
        ] {
            let _ = c.candidates(input, &UserModel::default(), None);
        }
        assert!(texts(&c, "").is_empty());
    }
}
