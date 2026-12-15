//! First-stage embodied controller. The world adapter must supply local
//! observations and execute motor commands; this module never applies effects.

use serde::{Deserialize, Serialize};

/// Quantized sensory features, not a world entity kind or semantic label.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ContactFeatures {
    pub color: u8,
    pub texture: u8,
    pub shape: u8,
}

/// The local interaction considered by the controller. Target handles are
/// observation-local; only sensory features survive in memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Contact {
    pub handle: u32,
    pub features: ContactFeatures,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum MotorPrimitive {
    Grasp,
    Release,
    Ingest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MotorCommand {
    Grasp(u32),
    Release,
    Ingest,
}

/// Sensory deficit channels, each quantized from 0 (none) to 255 (highest).
/// Channel order: energy, hydration, fatigue, pain.
pub type BodyDeficits = [u8; 4];

pub struct SensoryStream<'a> {
    pub body: BodyDeficits,
    pub reachable: &'a [Contact],
    pub held: Option<ContactFeatures>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Trial {
    command: MotorCommand,
    key: (ContactFeatures, MotorPrimitive),
    before: BodyDeficits,
}

impl Trial {
    pub fn command(&self) -> MotorCommand {
        self.command
    }
}

const MEMORY_LIMIT: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Experience {
    key: (ContactFeatures, MotorPrimitive),
    mean: [f32; 4],
    count: u32,
}

/// Per-human memory. A fresh controller has no action-outcome associations.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AffordanceMemory {
    // A sequence (rather than structured map keys) round-trips through JSON.
    experiences: Vec<Experience>,
}

impl AffordanceMemory {
    /// Choose from physically available commands. `explore` and `draw` come
    /// from the caller's seeded RNG, so replay needs no hidden randomness.
    pub fn choose(&self, senses: &SensoryStream<'_>, explore: bool, draw: usize) -> Option<Trial> {
        use MotorCommand as C;
        use MotorPrimitive as P;
        let mut candidates = match senses.held {
            Some(held) => vec![
                (C::Ingest, (held, P::Ingest)),
                (C::Release, (held, P::Release)),
            ],
            None => senses
                .reachable
                .iter()
                .map(|c| (C::Grasp(c.handle), (c.features, P::Grasp)))
                .collect(),
        };
        // Stable under input reordering. Handles only break ties between
        // contacts with the same sensory signature.
        candidates.sort_by_key(|(command, key)| {
            (
                *key,
                if let C::Grasp(handle) = command {
                    *handle
                } else {
                    0
                },
            )
        });
        if candidates.is_empty() {
            return None;
        }
        let (command, key) = if explore {
            candidates[draw % candidates.len()]
        } else {
            let score = |key: &(ContactFeatures, P)| {
                self.experiences
                    .iter()
                    .find(|experience| experience.key == *key)
                    .map_or(0.0, |experience| {
                        experience
                            .mean
                            .iter()
                            .zip(senses.body)
                            .map(|(delta, need)| {
                                // Gains matter in proportion to need. Costs always
                                // count, including newly inflicted pain.
                                delta
                                    * if *delta > 0.0 {
                                        f32::from(need) / 255.0
                                    } else {
                                        1.0
                                    }
                            })
                            .sum::<f32>()
                    })
            };
            // Start at a seeded offset so equal scores do not encode a
            // permanent preference for a particular feature or command.
            let offset = draw % candidates.len();
            candidates.rotate_left(offset);
            let mut best = candidates[0];
            for candidate in candidates.into_iter().skip(1) {
                if score(&candidate.1) > score(&best.1) {
                    best = candidate;
                }
            }
            best
        };
        Some(Trial {
            command,
            key,
            before: senses.body,
        })
    }

    /// Learn from before/after physiology, including adverse effects. Only
    /// call once for an executed trial; omit unrelated world-step changes.
    pub fn observe(&mut self, trial: Trial, after: BodyDeficits) {
        let mut sample = self
            .experiences
            .iter()
            .position(|item| item.key == trial.key)
            .map(|index| self.experiences.remove(index))
            .unwrap_or(Experience {
                key: trial.key,
                mean: [0.0; 4],
                count: 0,
            });
        sample.count = sample.count.saturating_add(1);
        for ((mean, before), after) in sample.mean.iter_mut().zip(trial.before).zip(after) {
            *mean += (f32::from(before) - f32::from(after) - *mean) / sample.count as f32;
        }
        if self.experiences.len() >= MEMORY_LIMIT {
            self.experiences.remove(0);
        }
        self.experiences.push(sample);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn senses(held: ContactFeatures) -> SensoryStream<'static> {
        SensoryStream {
            body: [0, 200, 0, 0],
            reachable: &[],
            held: Some(held),
        }
    }

    #[test]
    fn swapping_physical_outcomes_swaps_the_learned_preference() {
        let a = ContactFeatures {
            color: 1,
            texture: 1,
            shape: 1,
        };
        let b = ContactFeatures { color: 2, ..a };
        for (helps, hurts) in [(a, b), (b, a)] {
            let mut memory = AffordanceMemory::default();
            assert_eq!(
                memory.choose(&senses(a), false, 1).unwrap().command(),
                memory.choose(&senses(b), false, 1).unwrap().command()
            );
            for (item, outcome) in [(helps, [0, 60, 0, 0]), (hurts, [0, 200, 0, 80])] {
                let trial = memory.choose(&senses(item), true, 1).unwrap();
                assert_eq!(trial.command(), MotorCommand::Ingest);
                memory.observe(trial, outcome);
            }
            for draw in [0, 1] {
                assert_eq!(
                    memory
                        .choose(&senses(helps), false, draw)
                        .unwrap()
                        .command(),
                    MotorCommand::Ingest
                );
                assert_eq!(
                    memory
                        .choose(&senses(hurts), false, draw)
                        .unwrap()
                        .command(),
                    MotorCommand::Release
                );
            }
            let saved = serde_json::to_string(&memory).unwrap();
            assert_eq!(
                serde_json::from_str::<AffordanceMemory>(&saved).unwrap(),
                memory
            );
        }
    }

    #[test]
    fn no_contact_and_empty_hands_yield_no_command() {
        let mut frame = senses(ContactFeatures {
            color: 0,
            texture: 0,
            shape: 0,
        });
        frame.held = None;
        assert!(AffordanceMemory::default()
            .choose(&frame, true, 0)
            .is_none());
    }
}
