//! Values, atoms, and rules of the pilot, with naive nested-loop rule evaluation.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub(super) enum Value {
    Occurrence(usize),
    Text(String),
    Missing,
    Flag(bool),
}

impl Value {
    pub(super) fn optional(value: Option<&String>) -> Self {
        value.map_or(Self::Missing, |text| Self::Text(text.clone()))
    }

    pub(super) fn text_bytes(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Occurrence(_) | Self::Missing | Self::Flag(_) => 0,
        }
    }
}

pub(super) type Tuple = Vec<Value>;
pub(super) type Binding = Vec<Option<Value>>;
pub(super) type Database = alloc::collections::BTreeMap<&'static str, alloc::collections::BTreeSet<Tuple>>;

#[derive(Debug, Clone)]
#[octet::sealed_enum]
pub(super) enum Term {
    Var(usize),
    Const(Value),
    Any,
}

#[derive(Debug, Clone)]
pub(super) struct Atom {
    pub(super) relation: &'static str,
    pub(super) terms: Vec<Term>,
}

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
pub(super) enum Constraint {
    NotEqual(usize, usize),
    Greater(usize, usize),
}

#[derive(Debug, Clone)]
pub(super) struct Rule {
    pub(super) head: Atom,
    pub(super) body: Vec<Atom>,
    pub(super) negated: Vec<Atom>,
    pub(super) constraints: Vec<Constraint>,
    pub(super) variables: usize,
}

pub(super) fn insert(database: &mut Database, relation: &'static str, tuple: Tuple) {
    database.entry(relation).or_default().insert(tuple);
}

pub(super) fn var(index: usize) -> Term {
    Term::Var(index)
}

pub(super) fn atom(relation: &'static str, terms: Vec<Term>) -> Atom {
    Atom { relation, terms }
}

pub(super) fn rule(
    head: Atom,
    body: Vec<Atom>,
    negated: Vec<Atom>,
    constraints: Vec<Constraint>,
    variables: usize,
) -> Rule {
    Rule {
        head,
        body,
        negated,
        constraints,
        variables,
    }
}

pub(super) fn evaluate_rule(database: &Database, rule: &Rule, steps: &mut usize) -> Vec<Tuple> {
    let mut bindings: Vec<Binding> = vec![vec![None; rule.variables]];
    for body in &rule.body {
        let mut next = Vec::with_capacity(bindings.len());
        for binding in &bindings {
            for tuple in database.get(body.relation).into_iter().flatten() {
                *steps += 1;
                if let Some(extended) = unify(body, tuple, binding) {
                    next.push(extended);
                }
            }
        }
        bindings = next;
    }
    let mut heads = Vec::with_capacity(bindings.len());
    for binding in bindings {
        if !rule.constraints.iter().all(|constraint| holds(*constraint, &binding)) {
            continue;
        }
        if rule.negated.iter().any(|negated| matches_any(database, negated, &binding, steps)) {
            continue;
        }
        if let Some(head) = instantiate(&rule.head, &binding) {
            heads.push(head);
        }
    }
    debug_assert!(heads.iter().all(|head| head.len() == rule.head.terms.len()));
    debug_assert!(rule.body.is_empty() || *steps > 0 || heads.is_empty());
    heads
}

fn unify(atom: &Atom, tuple: &Tuple, binding: &Binding) -> Option<Binding> {
    if atom.terms.len() != tuple.len() {
        return None;
    }
    debug_assert_eq!(atom.terms.len(), tuple.len());
    let mut extended = binding.clone();
    for (term, value) in atom.terms.iter().zip(tuple) {
        match term {
            Term::Any => {}
            Term::Const(constant) if constant == value => {}
            Term::Const(_) => return None,
            Term::Var(index) => {
                if extended[*index].as_ref().is_some_and(|bound| bound != value) {
                    return None;
                }
                extended[*index].get_or_insert_with(|| value.clone());
            }
        }
    }
    debug_assert_eq!(extended.len(), binding.len());
    Some(extended)
}

fn holds(constraint: Constraint, binding: &Binding) -> bool {
    match constraint {
        Constraint::NotEqual(left, right) => binding[left] != binding[right],
        Constraint::Greater(left, right) => binding[left] > binding[right],
    }
}

fn matches_any(database: &Database, atom: &Atom, binding: &Binding, steps: &mut usize) -> bool {
    for tuple in database.get(atom.relation).into_iter().flatten() {
        *steps += 1;
        if unify(atom, tuple, binding).is_some() {
            return true;
        }
    }
    false
}

fn instantiate(head: &Atom, binding: &Binding) -> Option<Tuple> {
    head.terms
        .iter()
        .map(|term| match term {
            Term::Var(index) => binding[*index].clone(),
            Term::Const(value) => Some(value.clone()),
            Term::Any => None,
        })
        .collect()
}
