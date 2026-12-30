//! Hair and eye colour carried by the genes (realism R13, D66).
//!
//! Thirteen published alleles at twelve genes ride on the chromosomes of
//! [`super::genome`], so a child takes each from whichever copy its parent
//! passed on. Hair follows Branicki et al.'s (2011) fitted model of those
//! alleles; eyes follow Sturm et al.'s (2008) counts of eye colour by the
//! two genes that decide it, which are also two of the hair model's
//! (`fixtures/reference/humans/looks.json`).
//!
//! Someone whose looks are already set (a founder, or anyone in an older
//! save) keeps them, and is given genes drawn from those that could have
//! made them: genes are drawn as the population, or their parents, would
//! give them, and kept as often as they make those looks.

use super::genome::Stream;
use crate::validation::{ReferenceDomain, ReferenceLibrary};

/// Hair colours of the model, in its order; black is its reference.
const HAIRS: [&str; 7] = [
    "blond",
    "dark_blond",
    "brown",
    "auburn",
    "blond_red",
    "red",
    "black",
];

/// The gene that carries either of the two red-hair alleles.
const MC1R: &str = "MC1R";
/// The two genes that decide eye colour.
const HERC2: &str = "rs12913832";
const OCA2: &str = "rs1800407";

/// Draws after which looks no genes here make are given the likeliest found.
const MOST_DRAWS: u32 = 20_000;

/// One gene, and the alleles of it the models count (1, then 2).
#[derive(Clone, Debug, PartialEq)]
struct Gene {
    name: String,
    /// Index of the chromosome, and base pairs along it.
    chromosome: usize,
    bp: u64,
    /// Each allele's share of the population's copies, and its log odds of
    /// each hair colour against black.
    alleles: Vec<(f64, [f64; 6])>,
}

/// The cited genes and models.
#[derive(Clone, Debug, PartialEq)]
pub struct PigmentModel {
    genes: Vec<Gene>,
    hair_constant: [f64; 6],
    /// Share with blue, green or hazel, and brown eyes, by copies of the
    /// brown allele of HERC2 (rows of three) and of Q at OCA2.
    eyes: [[f64; 3]; 9],
}

/// The two copies of the genes of colour: which allele each gene carries,
/// 0 for none counted.
pub type Pair = (Vec<u8>, Vec<u8>);

/// The colours a person shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colours {
    pub hair: String,
    pub eyes: String,
}

impl PigmentModel {
    pub fn from_reference(library: &ReferenceLibrary) -> Result<Self, String> {
        let table = |key: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.table())
                .ok_or_else(|| format!("humans reference item {key} missing or not a table"))
        };
        let (loci, hair, eyes) = (
            table("pigment_loci")?,
            table("hair_colour_model")?,
            table("eye_colour_by_genes")?,
        );
        let odds = |allele: &str| -> Result<[f64; 6], String> {
            let mut row = [0.0; 6];
            for (k, colour) in HAIRS[..6].iter().enumerate() {
                row[k] = hair
                    .get(allele, colour)
                    .ok_or_else(|| format!("hair_colour_model: {allele} {colour}"))?;
            }
            Ok(row)
        };
        let mut genes: Vec<Gene> = Vec::new();
        for row in &loci.rows {
            let need = |column: &str| {
                loci.get(&row.label, column)
                    .ok_or_else(|| format!("pigment_loci: {} {column}", row.label))
            };
            let name = row.label.split('_').next().unwrap_or(&row.label);
            let allele = (need("share")?, odds(&row.label)?);
            if let Some(gene) = genes.iter_mut().find(|g| g.name == name) {
                gene.alleles.push(allele);
                continue;
            }
            genes.push(Gene {
                name: name.to_string(),
                chromosome: (need("chromosome")? as usize)
                    .checked_sub(1)
                    .ok_or("pigment_loci: chromosomes count from 1")?,
                bp: need("bp")? as u64,
                alleles: vec![allele],
            });
        }
        for name in [MC1R, HERC2, OCA2] {
            if !genes.iter().any(|g| g.name == name) {
                return Err(format!("pigment_loci: {name} missing"));
            }
        }
        let mut shares = [[0.0; 3]; 9];
        for (i, share) in shares.iter_mut().enumerate() {
            let label = format!(
                "{}_{}",
                ["CC", "CT", "TT"][i / 3],
                ["RR", "RQ", "QQ"][i % 3]
            );
            for (k, colour) in ["blue", "green_or_hazel", "brown"].iter().enumerate() {
                share[k] = eyes
                    .get(&label, colour)
                    .ok_or_else(|| format!("eye_colour_by_genes: {label} {colour}"))?;
            }
            let people: f64 = share.iter().sum();
            if people <= 0.0 {
                return Err(format!("eye_colour_by_genes: nobody with {label}"));
            }
            share.iter_mut().for_each(|s| *s /= people);
        }
        Ok(Self {
            genes,
            hair_constant: odds("constant")?,
            eyes: shares,
        })
    }

    /// The genes on chromosome `c`: index and base pairs along it.
    pub fn on_chromosome(&self, c: usize) -> impl Iterator<Item = (usize, u64)> + '_ {
        self.genes
            .iter()
            .enumerate()
            .filter(move |(_, g)| g.chromosome == c)
            .map(|(i, g)| (i, g.bp))
    }

    /// How many genes a copy carries.
    pub fn genes(&self) -> usize {
        self.genes.len()
    }

    /// A copy as one of the population would carry it.
    pub fn founding_copy(&self, s: &mut Stream) -> Vec<u8> {
        self.genes
            .iter()
            .map(|gene| {
                let mut roll = s.uniform();
                for (i, (share, _)) in gene.alleles.iter().enumerate() {
                    if roll < *share {
                        return i as u8 + 1;
                    }
                    roll -= share;
                }
                0
            })
            .collect()
    }

    /// A copy a parent could have passed on, when which crossovers made it
    /// is not known: each chromosome whole, from either of their copies.
    fn passed_by(&self, parent: (&[u8], &[u8]), s: &mut Stream) -> Vec<u8> {
        let first: Vec<bool> = (0..23).map(|_| s.uniform() < 0.5).collect();
        self.genes
            .iter()
            .enumerate()
            .map(|(i, g)| {
                if first[g.chromosome] {
                    parent.0[i]
                } else {
                    parent.1[i]
                }
            })
            .collect()
    }

    /// The chance of each hair colour for these genes.
    fn hair(&self, (a, b): (&[u8], &[u8])) -> [f64; 7] {
        let mut odds = self.hair_constant;
        for copy in [a, b] {
            for (gene, &allele) in self.genes.iter().zip(copy) {
                if allele > 0 {
                    let (_, weights) = &gene.alleles[usize::from(allele) - 1];
                    odds.iter_mut().zip(weights).for_each(|(o, w)| *o += w);
                }
            }
        }
        let mut chance = [1.0; 7];
        for (c, o) in chance.iter_mut().zip(odds) {
            *c = o.exp();
        }
        let all: f64 = chance.iter().sum();
        chance.map(|c| c / all)
    }

    /// The chance of blue, of green or hazel, and of brown eyes.
    fn eye(&self, (a, b): (&[u8], &[u8])) -> [f64; 3] {
        let copies = |name: &str| {
            self.genes
                .iter()
                .position(|g| g.name == name)
                .map_or(0, |i| usize::from(a[i] > 0) + usize::from(b[i] > 0))
        };
        self.eyes[3 * copies(HERC2) + copies(OCA2)]
    }

    /// How likely these genes are to make `looks`; a colour the models do
    /// not know (grey hair, say) tells nothing.
    fn chance_of(&self, genes: (&[u8], &[u8]), looks: &Colours) -> f64 {
        let hair = self.hair(genes);
        let eyes = self.eye(genes);
        hair_classes(&looks.hair).map_or(1.0, |c| c.iter().map(|&i| hair[i]).sum())
            * eye_class(&looks.eyes).map_or(1.0, |i| eyes[i])
    }

    /// Genes for someone whose looks are already set, passed on by their
    /// `mother` and `father` where those are known.
    pub fn genes_behind(
        &self,
        looks: &Colours,
        mother: Option<(&[u8], &[u8])>,
        father: Option<(&[u8], &[u8])>,
        s: &mut Stream,
    ) -> Pair {
        let mut likeliest: Option<(f64, Pair)> = None;
        for _ in 0..MOST_DRAWS {
            let mut copy = |parent: Option<(&[u8], &[u8])>| match parent {
                Some(p) => self.passed_by(p, s),
                None => self.founding_copy(s),
            };
            let pair = (copy(mother), copy(father));
            let chance = self.chance_of((&pair.0, &pair.1), looks);
            if s.uniform() < chance {
                return pair;
            }
            if likeliest.as_ref().is_none_or(|(best, _)| chance > *best) {
                likeliest = Some((chance, pair));
            }
        }
        likeliest.map(|(_, pair)| pair).unwrap_or_default()
    }

    /// The colours a child of these genes has. Green or hazel, which the
    /// counts do not part, is whichever a parent has, or either.
    pub fn show(&self, genes: (&[u8], &[u8]), parents_eyes: &[&str], s: &mut Stream) -> Colours {
        let hair = match HAIRS[pick(&self.hair(genes), s)] {
            "blond" | "dark_blond" => "blonde",
            "blond_red" => "red",
            other => other,
        };
        let eyes = match pick(&self.eye(genes), s) {
            0 => "blue",
            2 => "brown",
            _ => {
                let roll = s.uniform();
                let of_parents: Vec<&str> = parents_eyes
                    .iter()
                    .copied()
                    .filter(|e| matches!(*e, "green" | "hazel"))
                    .collect();
                let choices = if of_parents.is_empty() {
                    vec!["green", "hazel"]
                } else {
                    of_parents
                };
                choices[(roll * choices.len() as f64) as usize % choices.len()]
            }
        };
        Colours {
            hair: hair.to_string(),
            eyes: eyes.to_string(),
        }
    }
}

fn pick(chances: &[f64], s: &mut Stream) -> usize {
    let mut roll = s.uniform();
    for (i, chance) in chances.iter().enumerate() {
        if roll < *chance {
            return i;
        }
        roll -= chance;
    }
    chances.len() - 1
}

/// The model's colours a named hair colour could be.
fn hair_classes(name: &str) -> Option<&'static [usize]> {
    match name.trim().to_lowercase().replace('_', " ").as_str() {
        "blonde" | "blond" => Some(&[0, 1]),
        "light blonde" | "light blond" => Some(&[0]),
        "dark blonde" | "dark blond" => Some(&[1]),
        "brown" | "light brown" | "dark brown" => Some(&[2]),
        "auburn" => Some(&[3]),
        "red" => Some(&[4, 5]),
        "black" => Some(&[6]),
        _ => None,
    }
}

/// The counted class of a named eye colour: Sturm et al. counted grey with
/// blue; amber, which they do not name, is taken as brown (D66).
fn eye_class(name: &str) -> Option<usize> {
    match name.trim().to_lowercase().as_str() {
        "blue" | "gray" | "grey" => Some(0),
        "green" | "hazel" => Some(1),
        "brown" | "dark brown" | "dark_brown" | "amber" => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> ReferenceLibrary {
        ReferenceLibrary::load(&crate::validation::default_reference_dir()).unwrap()
    }

    fn colours(hair: &str, eyes: &str) -> Colours {
        Colours {
            hair: hair.into(),
            eyes: eyes.into(),
        }
    }

    #[test]
    fn the_population_has_the_colours_the_studies_counted() {
        let library = library();
        let m = PigmentModel::from_reference(&library).unwrap();
        let mut s = Stream::new(&[1; 32], "looks");
        let n = 20_000;
        let (mut hair, mut eyes) = ([0.0; 7], [0.0; 3]);
        for _ in 0..n {
            let (a, b) = (m.founding_copy(&mut s), m.founding_copy(&mut s));
            for (sum, c) in hair.iter_mut().zip(m.hair((&a, &b))) {
                *sum += c / f64::from(n);
            }
            for (sum, c) in eyes.iter_mut().zip(m.eye((&a, &b))) {
                *sum += c / f64::from(n);
            }
        }
        let counted = |key: &str, colour: &str| {
            library
                .item(ReferenceDomain::Humans, key)
                .and_then(|i| i.table())
                .and_then(|t| t.get(colour, "share"))
                .unwrap()
        };
        for (i, colour) in HAIRS.iter().enumerate() {
            let want = counted("hair_colour_counted", colour);
            assert!(
                (hair[i] - want).abs() < 0.03,
                "{colour}: {} {want}",
                hair[i]
            );
        }
        for (i, colour) in ["blue", "green_or_hazel", "brown"].iter().enumerate() {
            let want = counted("eye_colour_counted", colour);
            assert!(
                (eyes[i] - want).abs() < 0.02,
                "{colour}: {} {want}",
                eyes[i]
            );
        }
    }

    /// Children of `n` couples with these looks: the share with each.
    fn children(mother: &Colours, father: &Colours, n: u32) -> Vec<Colours> {
        let m = PigmentModel::from_reference(&library()).unwrap();
        let mut s = Stream::new(&[2; 32], "families");
        (0..n)
            .map(|_| {
                let mum = m.genes_behind(mother, None, None, &mut s);
                let dad = m.genes_behind(father, None, None, &mut s);
                let egg = m.passed_by((&mum.0, &mum.1), &mut s);
                let sperm = m.passed_by((&dad.0, &dad.1), &mut s);
                m.show((&egg, &sperm), &[&mother.eyes, &father.eyes], &mut s)
            })
            .collect()
    }

    fn share(children: &[Colours], is: impl Fn(&Colours) -> bool) -> f64 {
        children.iter().filter(|c| is(c)).count() as f64 / children.len() as f64
    }

    #[test]
    fn children_look_like_their_parents() {
        let blue = children(&colours("blonde", "blue"), &colours("blonde", "blue"), 400);
        let brown = children(&colours("black", "brown"), &colours("black", "brown"), 400);
        let red = children(&colours("red", "green"), &colours("red", "green"), 400);
        let brown_eyed = |c: &Colours| c.eyes == "brown";
        assert!(share(&blue, brown_eyed) < 0.05, "two blue-eyed parents");
        assert!(share(&brown, brown_eyed) > 0.5, "two brown-eyed parents");
        // Brown-eyed people can carry the blue allele.
        assert!(share(&brown, |c| c.eyes == "blue") > 0.0);
        let red_haired = |c: &Colours| c.hair == "red";
        assert!(share(&red, red_haired) > 0.5);
        assert!(share(&brown, red_haired) < share(&red, red_haired) / 2.0);
        assert!(share(&blue, |c| c.hair == "blonde") > share(&brown, |c| c.hair == "blonde"));
    }

    #[test]
    fn genes_behind_set_looks_can_make_them_and_come_from_the_parents() {
        let m = PigmentModel::from_reference(&library()).unwrap();
        let mut s = Stream::new(&[3; 32], "one");
        let looks = colours("Dark_Brown", "Blue");
        let (a, b) = m.genes_behind(&looks, None, None, &mut s);
        assert_eq!((a.len(), b.len()), (m.genes(), m.genes()));
        assert!(m.chance_of((&a, &b), &looks) > 0.0);
        let child = m.genes_behind(
            &colours("violet", "silver"),
            Some((&a, &a)),
            Some((&b, &b)),
            &mut s,
        );
        assert_eq!(child, (a, b), "each copy from its own parent");
        // Looks these genes cannot make still get genes, not a hang.
        let green = colours("brown", "green");
        let blue_only = vec![0; m.genes()];
        let mut always_blue = blue_only.clone();
        always_blue[m.genes.iter().position(|g| g.name == OCA2).unwrap()] = 1;
        let only = Some((&always_blue[..], &always_blue[..]));
        let kept = m.genes_behind(&green, only, only, &mut s);
        assert_eq!(kept.0, always_blue);
    }
}
