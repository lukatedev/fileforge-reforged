# Model card: local advisor

Linear classifier (softmax regression) over 4096 hashed path words, size and age. 112 KB. Runs offline.

## Data

`crates/advisor/dataset.toml` holds synthetic path templates. No real computer or person contributed to it. Training uses 3760 examples and evaluation 3760, built from application names that do not overlap. Templates are shared between both, so the first table says how the model handles unseen applications, not unseen kinds of folder.

## Results

| Class | Examples | Correct | Answered "I don't know" |
|---|---|---|---|
| cache | 400 | 100.0 % | 0.0 % |
| log | 360 | 100.0 % | 0.0 % |
| temp | 280 | 100.0 % | 0.0 % |
| build | 400 | 100.0 % | 0.0 % |
| download | 360 | 100.0 % | 0.0 % |
| personal | 1200 | 100.0 % | 0.0 % |
| system | 760 | 100.0 % | 0.0 % |

Overall: 100.0 % correct, 0.0 % unknown. Personal or system examples called cleanable by the model alone: 0 of 1960.

## Kinds of folder never seen in training

This is the closer estimate of real use: 760 examples, 51.2 % correct, 23.8 % unknown, 25.0 % wrong with confidence. Personal or system examples called cleanable by the model alone: 0 of 320. That is why its opinion alone never selects or unprotects anything.

## Limits

- It never changes a protection level downwards; the policy overrules it.
- It only comments on what the cleanup catalog does not cover.
- It reads names, not contents, and can be fooled by a misleading name.

Rebuild with `cargo xtask train`.
