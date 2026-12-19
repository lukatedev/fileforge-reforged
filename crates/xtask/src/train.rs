use reforged_advisor::evaluate::evaluate;
use reforged_advisor::model::{CLASSES, Model};
use reforged_advisor::train::{examples, train};

use crate::root;

/// Rebuilds the weights and the model card from the dataset in the repository.
pub fn run() -> Result<(), String> {
    let (training, testing, unseen) = examples();
    let weights = train(&training);
    let bytes: Vec<u8> = weights.iter().flat_map(|w| w.to_le_bytes()).collect();
    std::fs::write(root().join("crates/advisor/model.bin"), &bytes).map_err(|e| e.to_string())?;
    let model = Model::new(weights);
    let result = evaluate(&model, &testing);
    let hard = evaluate(&model, &unseen);
    let percent = |n: usize, of: usize| 100.0 * n as f64 / of.max(1) as f64;
    let rows: String = CLASSES
        .iter()
        .zip(result.classes)
        .map(|(name, (total, correct, unknown))| {
            format!(
                "| {name} | {total} | {:.1} % | {:.1} % |\n",
                percent(correct, total),
                percent(unknown, total)
            )
        })
        .collect();
    let card = format!(
        "# Model card: local advisor\n\n\
Linear classifier (softmax regression) over {} hashed path words, size and age. {} KB. Runs offline.\n\n\
## Data\n\n\
`crates/advisor/dataset.toml` holds synthetic path templates. No real computer or person contributed to it. \
Training uses {} examples and evaluation {}, built from application names that do not overlap. \
Templates are shared between both, so the first table says how the model handles unseen applications, not unseen kinds of folder.\n\n\
## Results\n\n\
| Class | Examples | Correct | Answered \"I don't know\" |\n|---|---|---|---|\n{rows}\n\
Overall: {:.1} % correct, {:.1} % unknown. Personal or system examples called cleanable by the model alone: {} of {}.\n\n\
## Kinds of folder never seen in training\n\n\
This is the closer estimate of real use: {} examples, {:.1} % correct, {:.1} % unknown, {:.1} % wrong with confidence. \
Personal or system examples called cleanable by the model alone: {} of {}. That is why its opinion alone never selects or unprotects anything.\n\n\
## Limits\n\n\
- It never changes a protection level downwards; the policy overrules it.\n\
- It only comments on what the cleanup catalog does not cover.\n\
- It reads names, not contents, and can be fooled by a misleading name.\n\n\
Rebuild with `cargo xtask train`.\n",
        reforged_advisor::model::BUCKETS,
        bytes.len() / 1024,
        training.len(),
        testing.len(),
        percent(result.correct, result.total),
        percent(result.unknown, result.total),
        result.dangerous,
        result.protected_total,
        hard.total,
        percent(hard.correct, hard.total),
        percent(hard.unknown, hard.total),
        percent(hard.total - hard.correct - hard.unknown, hard.total),
        hard.dangerous,
        hard.protected_total,
    );
    println!("{card}");
    std::fs::write(root().join("docs/MODEL_CARD.md"), card).map_err(|e| e.to_string())
}
