//! Deterministic training from the synthetic dataset.

use serde::Deserialize;

use crate::model::{BUCKETS, CLASSES, Sample, bucket, features, probabilities};

const DATASET: &str = include_str!("../dataset.toml");
const PER_TEMPLATE: usize = 40;
const EPOCHS: usize = 12;

#[derive(Deserialize)]
struct Dataset {
    train_apps: Vec<String>,
    test_apps: Vec<String>,
    class: Vec<Class>,
}

#[derive(Deserialize)]
struct Class {
    name: String,
    paths: Vec<String>,
    holdout: Vec<String>,
}

#[derive(Clone)]
pub struct Example {
    pub class: usize,
    pub sample: Sample,
}

/// A tiny linear congruential generator, so every run sees the same data.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((self.0 >> 33) % limit as u64) as usize
    }
}

const DOCS: [&str; 16] = [
    "report", "invoice", "thesis", "holiday", "budget", "recipe", "contract", "wedding", "diary",
    "taxes", "resume", "letter", "project", "family", "meeting", "song",
];

fn fill(template: &str, app: &str, random: &mut Random) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        let (slot, tail) = after.split_once('}').unwrap_or((after, ""));
        out += before;
        out += &match slot {
            "app" => app.to_string(),
            "hex" => format!("{:08x}", random.below(u32::MAX as usize)),
            "n" => random.below(9).to_string(),
            "date" => format!("202{}-0{}", random.below(7), 1 + random.below(9)),
            "doc" => DOCS[random.below(DOCS.len())].to_string(),
            other => format!("{{{other}}}"),
        };
        rest = tail;
    }
    out + rest
}

/// Training examples and evaluation examples, from disjoint applications.
pub fn examples() -> (Vec<Example>, Vec<Example>, Vec<Example>) {
    let data: Dataset = toml::from_str(DATASET).expect("built-in dataset is valid");
    let make = |apps: &[String], seed: u64, unseen: bool| {
        let mut random = Random(seed);
        let mut out = Vec::new();
        for class in &data.class {
            let index = CLASSES
                .iter()
                .position(|c| *c == class.name)
                .expect("known class");
            for template in if unseen { &class.holdout } else { &class.paths } {
                for _ in 0..PER_TEMPLATE {
                    let app = &apps[random.below(apps.len())];
                    let sample = Sample {
                        path: fill(template, app, &mut random),
                        size: 1 << random.below(32),
                        age_days: random.below(900) as u64,
                    };
                    out.push(Example {
                        class: index,
                        sample,
                    });
                }
            }
        }
        out
    };
    (
        make(&data.train_apps, 1, false),
        make(&data.test_apps, 2, false),
        make(&data.test_apps, 4, true),
    )
}

/// Softmax regression by stochastic gradient descent.
pub fn train(examples: &[Example]) -> Vec<f32> {
    let mut weights = vec![0.0f32; BUCKETS * CLASSES.len()];
    let encoded: Vec<(usize, Vec<usize>)> = examples
        .iter()
        .map(|e| {
            (
                e.class,
                features(&e.sample).iter().map(|w| bucket(w)).collect(),
            )
        })
        .collect();
    // Classes have different numbers of templates; weigh them evenly.
    let mut counts = [0usize; CLASSES.len()];
    encoded.iter().for_each(|(class, _)| counts[*class] += 1);
    let mut order: Vec<usize> = (0..encoded.len()).collect();
    let mut random = Random(3);
    for epoch in 0..EPOCHS {
        for i in (1..order.len()).rev() {
            order.swap(i, random.below(i + 1));
        }
        let rate = 0.2 / (1.0 + epoch as f32);
        for &i in &order {
            let (class, buckets) = &encoded[i];
            let p = probabilities(&weights, buckets);
            let weight = encoded.len() as f32 / (CLASSES.len() * counts[*class]) as f32;
            for (c, p) in p.iter().enumerate() {
                let error = p - f32::from(u8::from(c == *class));
                for &b in buckets {
                    let w = &mut weights[c * BUCKETS + b];
                    *w -= rate * (weight * error + 1e-4 * *w);
                }
            }
        }
    }
    weights
}
