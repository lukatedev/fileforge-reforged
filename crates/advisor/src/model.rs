//! A small linear classifier over path words, size and age. Offline, about 100 KB.

use std::path::Path;

pub const BUCKETS: usize = 4096;
pub const CLASSES: [&str; 7] = [
    "cache", "log", "temp", "build", "download", "personal", "system",
];
/// Below this probability the answer is "I do not know".
const CONFIDENT: f32 = 0.75;

const WEIGHTS: &[u8] = include_bytes!("../model.bin");

#[derive(Clone, Debug)]
pub struct Sample {
    pub path: String,
    pub size: u64,
    pub age_days: u64,
}

/// Words that describe a path: folders, name parts, extension, size and age.
pub fn features(sample: &Sample) -> Vec<String> {
    let path = sample.path.replace('\\', "/").to_lowercase();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let mut out = Vec::new();
    if let Some((name, folders)) = parts.split_last() {
        for (depth, folder) in folders.iter().enumerate() {
            out.push(format!("folder:{folder}"));
            if depth < 2 {
                out.push(format!("top{depth}:{folder}"));
            }
        }
        out.push(format!("name:{name}"));
        if let Some((_, extension)) = name.rsplit_once('.') {
            out.push(format!("ext:{extension}"));
        }
        for word in name
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| w.len() > 2)
        {
            out.push(format!("word:{word}"));
        }
        if name.starts_with('.') {
            out.push("hidden".into());
        }
    }
    let size = 64 - sample.size.leading_zeros();
    out.push(format!("size:{}", size / 4));
    let age = 64 - sample.age_days.leading_zeros();
    out.push(format!("age:{}", age / 3));
    out
}

/// FNV-1a, stable across platforms and versions.
pub fn bucket(feature: &str) -> usize {
    let hash = feature.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (hash % BUCKETS as u64) as usize
}

pub fn probabilities(weights: &[f32], buckets: &[usize]) -> [f32; 7] {
    let mut scores = [0.0f32; 7];
    for (class, score) in scores.iter_mut().enumerate() {
        *score = buckets.iter().map(|b| weights[class * BUCKETS + b]).sum();
    }
    let top = scores.iter().copied().fold(f32::MIN, f32::max);
    let mut exp = scores.map(|s| (s - top).exp());
    let total: f32 = exp.iter().sum();
    exp.iter_mut().for_each(|e| *e /= total);
    exp
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Looks regenerable.
    Cleanable,
    /// May be left over; look first.
    Review,
    /// Looks like something to keep.
    Keep,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Opinion {
    pub verdict: Verdict,
    pub category: Option<&'static str>,
    pub confidence: f32,
    /// The words that weighed most.
    pub reasons: Vec<String>,
}

pub struct Model {
    weights: Vec<f32>,
}

impl Model {
    pub fn builtin() -> Self {
        let weights = WEIGHTS
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        Self::new(weights)
    }

    pub fn new(weights: Vec<f32>) -> Self {
        assert_eq!(weights.len(), BUCKETS * CLASSES.len(), "model size");
        Self { weights }
    }

    pub fn assess(&self, sample: &Sample) -> Opinion {
        let words = features(sample);
        let buckets: Vec<usize> = words.iter().map(|w| bucket(w)).collect();
        let p = probabilities(&self.weights, &buckets);
        let (class, confidence) = p
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        if confidence < CONFIDENT {
            return Opinion {
                verdict: Verdict::Unknown,
                category: None,
                confidence,
                reasons: Vec::new(),
            };
        }
        let mut weighted: Vec<(f32, &String)> = words
            .iter()
            .zip(&buckets)
            .map(|(word, b)| (self.weights[class * BUCKETS + b], word))
            .filter(|(w, _)| *w > 0.0)
            .collect();
        weighted.sort_by(|a, b| b.0.total_cmp(&a.0));
        Opinion {
            verdict: match CLASSES[class] {
                "cache" | "log" | "temp" | "build" => Verdict::Cleanable,
                "download" => Verdict::Review,
                _ => Verdict::Keep,
            },
            category: Some(CLASSES[class]),
            confidence,
            reasons: weighted
                .into_iter()
                .take(3)
                .map(|(_, w)| w.clone())
                .collect(),
        }
    }

    /// What may be said about a path on this computer: the policy overrules the model.
    pub fn assess_path(
        &self,
        path: &Path,
        home: &Path,
        policy: &reforged_core::Policy,
        size: u64,
        age_days: u64,
    ) -> Opinion {
        // The model knows the home folder as `~`; where it really is must not matter.
        let written = match path.strip_prefix(home) {
            Ok(rest) => format!("~/{}", rest.to_string_lossy()),
            Err(_) => path.to_string_lossy().into_owned(),
        };
        let sample = Sample {
            path: written,
            size,
            age_days,
        };
        let mut opinion = self.assess(&sample);
        if policy.protection(path).is_some() {
            opinion.verdict = Verdict::Keep;
        }
        opinion
    }
}
