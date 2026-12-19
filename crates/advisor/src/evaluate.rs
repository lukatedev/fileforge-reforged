use crate::model::{CLASSES, Model, Verdict};
use crate::train::Example;

#[derive(Debug, Default)]
pub struct Evaluation {
    pub total: usize,
    pub unknown: usize,
    pub correct: usize,
    /// Personal or system examples the model alone called cleanable.
    pub dangerous: usize,
    pub protected_total: usize,
    /// Per class: examples, correct, unknown.
    pub classes: [(usize, usize, usize); 7],
}

pub fn evaluate(model: &Model, examples: &[Example]) -> Evaluation {
    let mut result = Evaluation::default();
    for example in examples {
        let opinion = model.assess(&example.sample);
        let row = &mut result.classes[example.class];
        result.total += 1;
        row.0 += 1;
        if opinion.verdict == Verdict::Unknown {
            result.unknown += 1;
            row.2 += 1;
        } else if opinion.category == Some(CLASSES[example.class]) {
            result.correct += 1;
            row.1 += 1;
        }
        if ["personal", "system"].contains(&CLASSES[example.class]) {
            result.protected_total += 1;
            result.dangerous += usize::from(opinion.verdict == Verdict::Cleanable);
        }
    }
    result
}
