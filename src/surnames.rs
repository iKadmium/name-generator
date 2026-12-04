//! The surname dataset and random sampling over it.
//!
//! Unlike first names, surnames come with real counts: the number of babies
//! registered with each surname in England and Wales, summed over 1996-2025.
//! Weighting uses those counts directly.

use std::collections::HashSet;
use std::fmt;

use rand::Rng;

use crate::data::{Entry, uniform_choice, weighted_choice};

/// Generated from the ONS workbook by `scripts/convert_surnames_xlsx.py`.
const SURNAMES_CSV: &str = include_str!("../data/surnames.csv");

#[derive(Debug)]
pub struct Surnames {
    entries: Vec<Entry>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SurnameError {
    /// Every surname has been forbidden or already picked, after `picked`
    /// were drawn.
    NoNamesLeft { picked: usize },
}

impl fmt::Display for SurnameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoNamesLeft { picked } => write!(
                f,
                "only {picked} surnames left after excluding forbidden names"
            ),
        }
    }
}

impl Surnames {
    /// Load the dataset embedded in the binary.
    pub fn embedded() -> Self {
        Self::from_csv(SURNAMES_CSV).expect("embedded surnames.csv is valid")
    }

    /// Parse `name,count` CSV (with a header row).
    pub fn from_csv(csv: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        for (i, line) in csv.lines().enumerate().skip(1) {
            if line.trim().is_empty() {
                continue;
            }
            let err = |what: &str| format!("line {}: {what}: {line:?}", i + 1);
            let Some((name, count)) = line.split_once(',') else {
                return Err(err("expected 2 fields"));
            };
            let count: u32 = count.parse().map_err(|_| err("bad count"))?;
            if count == 0 || name.is_empty() {
                return Err(err("count must be >= 1 and name non-empty"));
            }
            entries.push(Entry {
                name: name.to_owned(),
                weight: f64::from(count),
            });
        }
        if entries.is_empty() {
            return Err("no surnames".into());
        }
        Ok(Self { entries })
    }

    /// Number of surnames in the dataset.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Pick `count` distinct surnames: uniformly at random, or weighted by how
    /// common they are if `weighted` is set. Names in `forbidden`
    /// (case-insensitive) are excluded.
    pub fn pick<R: Rng + ?Sized>(
        &self,
        count: usize,
        forbidden: &[String],
        weighted: bool,
        rng: &mut R,
    ) -> Result<Vec<String>, SurnameError> {
        let forbidden: HashSet<String> = forbidden.iter().map(|n| n.to_lowercase()).collect();
        let mut candidates: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| !forbidden.contains(&e.name.to_lowercase()))
            .collect();
        let mut picked = Vec::with_capacity(count);
        for index in 0..count {
            let choice = if weighted {
                weighted_choice(&candidates, rng)
            } else {
                uniform_choice(&candidates, rng)
            };
            let entry = choice.ok_or(SurnameError::NoNamesLeft { picked: index })?;
            candidates.retain(|e| !std::ptr::eq(*e, entry));
            picked.push(entry.name.clone());
        }
        Ok(picked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn rng() -> StdRng {
        StdRng::seed_from_u64(42)
    }

    #[test]
    fn embedded_dataset_loads() {
        let s = Surnames::embedded();
        assert_eq!(s.len(), 5000);
        assert_eq!(s.entries[0].name, "Smith");
        let names: HashSet<_> = s.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names.len(), 5000, "names are unique");
        for n in ["McDonald", "O'Brien", "Jones", "Patel"] {
            assert!(names.contains(n), "{n}");
        }
    }

    #[test]
    fn picks_are_distinct_and_respect_forbidden() {
        let s = Surnames::embedded();
        let picked = s
            .pick(100, &["SMITH".into(), "jones".into()], true, &mut rng())
            .unwrap();
        assert_eq!(picked.len(), 100);
        assert_eq!(picked.iter().collect::<HashSet<_>>().len(), 100);
        assert!(!picked.iter().any(|n| n == "Smith" || n == "Jones"));
    }

    #[test]
    fn errors_when_names_run_out() {
        let s = Surnames::from_csv("name,count\nSmith,10\nJones,5\nTaylor,1\n").unwrap();
        assert_eq!(
            s.pick(3, &["taylor".into()], false, &mut rng()),
            Err(SurnameError::NoNamesLeft { picked: 2 })
        );
        let mut all = s.pick(3, &[], false, &mut rng()).unwrap();
        all.sort();
        assert_eq!(all, ["Jones", "Smith", "Taylor"]);
    }

    /// How often Smith (most common) and the least common name come up.
    fn top_and_bottom_counts(weighted: bool) -> (u32, u32) {
        let s = Surnames::embedded();
        let last = &s.entries.last().unwrap().name;
        let mut rng = rng();
        let (mut top, mut bottom) = (0, 0);
        for _ in 0..20_000 {
            let n = &s.pick(1, &[], weighted, &mut rng).unwrap()[0];
            if n == "Smith" {
                top += 1;
            } else if n == last {
                bottom += 1;
            }
        }
        (top, bottom)
    }

    #[test]
    fn weighted_follows_counts() {
        let (top, bottom) = top_and_bottom_counts(true);
        // Smith is ~1.5% of the weight, so ~290 of 20,000; the last name is
        // ~400 times rarer.
        assert!((220..370).contains(&top), "top={top} bottom={bottom}");
        assert!(bottom < 10, "top={top} bottom={bottom}");
    }

    #[test]
    fn unweighted_is_uniform() {
        let (top, bottom) = top_and_bottom_counts(false);
        // Each is expected 4 times (1 in 5,000).
        for n in [top, bottom] {
            assert!(n < 20, "top={top} bottom={bottom}");
        }
    }
}
