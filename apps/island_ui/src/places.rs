//! What people have built out on the island, as map symbols (Phase 5 Task 3
//! Step 2d): a house for each of the town's homes, and a derrick at each
//! oil and gas field. Wildfires are marked the same way, where they burn.
//!
//! Like the forest's marks they are drawn far larger than life. A house at
//! the regional scale would be a thousandth of a pixel. The town's houses
//! stand in rings around its own cell; the island does not say where each
//! home is within it.

use mk_island_api::{Fire, OilField, Terrain, Town};

use crate::scene::{regional_of, Point};

/// How wide a symbol is, in ground cells. A drawing choice.
pub const SYMBOL_CELLS: f64 = 1.5;

/// Houses in the first ring; each ring after it holds that many more.
const FIRST_RING: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A home somebody lives in.
    Home,
    /// A home whose household was put out or has died.
    EmptyHome,
    /// A field that still has oil or gas in it.
    Derrick,
    /// One that has been worked out.
    SpentDerrick,
    /// A wildfire's front.
    Fire,
}

/// One symbol, placed in the regional frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Symbol {
    pub kind: Kind,
    pub base: Point,
    /// Its width in regional units.
    pub width: f32,
}

/// Where a symbol stands `off` (east, north, in cells) from the middle of
/// `cell`, or None where that is off the map.
fn stand(terrain: &Terrain, cell: (usize, usize), off: (f64, f64)) -> Option<Point> {
    let size_m = f64::from(terrain.cell_size_m);
    let (row, col) = (cell.0 as f64 + 0.5 + off.1, cell.1 as f64 + 0.5 + off.0);
    if row < 0.0 || col < 0.0 {
        return None;
    }
    let ground = f64::from(terrain.elevation_at(row as usize, col as usize)?);
    // A house beside the water stands on it, not under it.
    Some(regional_of(
        terrain,
        col * size_m,
        row * size_m,
        ground.max(0.0),
    ))
}

/// Everything to draw for `town`, `fields` and `fires`.
pub fn symbols(
    terrain: &Terrain,
    town: Option<&Town>,
    fields: &[OilField],
    fires: &[Fire],
) -> Vec<Symbol> {
    let width = {
        let a = regional_of(terrain, 0.0, 0.0, 0.0);
        let b = regional_of(
            terrain,
            f64::from(terrain.cell_size_m) * SYMBOL_CELLS,
            0.0,
            0.0,
        );
        b.x - a.x
    };
    let mut out = Vec::new();
    if let Some((town, cell)) = town.and_then(|t| Some((t, t.cell?))) {
        // How far round its own cell's rings the next home goes.
        let mut next = std::collections::BTreeMap::new();
        for home in &town.homes {
            let cell = home.cell.unwrap_or(cell);
            let (ring, in_ring) = next.entry(cell).or_insert((1, 0));
            let holds = FIRST_RING * *ring;
            let turn = std::f64::consts::TAU * *in_ring as f64 / holds as f64;
            let reach = 2.0 * SYMBOL_CELLS * *ring as f64;
            if let Some(base) = stand(terrain, cell, (reach * turn.cos(), reach * turn.sin())) {
                out.push(Symbol {
                    kind: if home.evicted || home.people == 0 {
                        Kind::EmptyHome
                    } else {
                        Kind::Home
                    },
                    base,
                    width,
                });
            }
            *in_ring += 1;
            if *in_ring == holds {
                (*ring, *in_ring) = (*ring + 1, 0);
            }
        }
    }
    for field in fields {
        if let Some(base) = stand(terrain, field.cell, (0.0, 0.0)) {
            let left = field.remaining_oil_m3 > 0.0 || field.remaining_gas_gj > 0.0;
            out.push(Symbol {
                kind: if left {
                    Kind::Derrick
                } else {
                    Kind::SpentDerrick
                },
                base,
                width,
            });
        }
    }
    for fire in fires {
        if let Some(base) = stand(terrain, fire.cell, (0.0, 0.0)) {
            out.push(Symbol {
                kind: Kind::Fire,
                base,
                width,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mk_island_api::TownHome;

    fn terrain() -> Terrain {
        Terrain {
            rows: 40,
            cols: 40,
            cell_size_m: 100.0,
            elevation_m: vec![10.0; 1_600],
            land: vec![true; 1_600],
        }
    }

    fn town(homes: usize) -> Town {
        Town {
            cell: Some((20, 20)),
            homes: vec![
                TownHome {
                    label: "Town House".into(),
                    people: 2,
                    evicted: false,
                    cell: None,
                };
                homes
            ],
        }
    }

    #[test]
    fn every_home_is_drawn_once_and_none_on_top_of_another() {
        let drawn = symbols(&terrain(), Some(&town(20)), &[], &[]);
        assert_eq!(drawn.len(), 20);
        for (i, a) in drawn.iter().enumerate() {
            for b in &drawn[i + 1..] {
                assert!(a.base.distance(&b.base) > a.width, "{a:?} on {b:?}");
            }
        }
    }

    #[test]
    fn the_estate_staff_s_cottages_are_drawn_on_the_estate() {
        let mut t = town(3);
        t.homes[1].cell = Some((5, 5));
        let drawn = symbols(&terrain(), Some(&t), &[], &[]);
        let near = |i: usize, cell| {
            let at = stand(&terrain(), cell, (0.0, 0.0)).unwrap();
            drawn[i].base.distance(&at) < 5.0 * drawn[i].width
        };
        assert!(near(0, (20, 20)) && near(1, (5, 5)) && near(2, (20, 20)));
        assert!(!near(1, (20, 20)));
    }

    #[test]
    fn an_empty_home_and_a_spent_field_look_it() {
        let mut t = town(3);
        t.homes[1].evicted = true;
        t.homes[2].people = 0;
        let field = |oil: f64| OilField {
            cell: (5, 5),
            remaining_oil_m3: oil,
            remaining_gas_gj: 0.0,
        };
        let kinds: Vec<Kind> = symbols(&terrain(), Some(&t), &[field(1.0), field(0.0)], &[])
            .iter()
            .map(|s| s.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                Kind::Home,
                Kind::EmptyHome,
                Kind::EmptyHome,
                Kind::Derrick,
                Kind::SpentDerrick
            ]
        );
    }

    #[test]
    fn nothing_is_drawn_for_a_town_that_was_never_founded_or_off_the_map() {
        let unfounded = Town {
            cell: None,
            ..town(3)
        };
        assert!(symbols(&terrain(), Some(&unfounded), &[], &[]).is_empty());
        let off = OilField {
            cell: (90, 90),
            remaining_oil_m3: 1.0,
            remaining_gas_gj: 0.0,
        };
        assert!(symbols(&terrain(), None, &[off], &[]).is_empty());
    }

    #[test]
    fn a_wildfire_is_marked_where_it_burns() {
        let fire = |cell| Fire {
            cell,
            burnt_km2: 0.5,
            lit_at_s: 0,
            lit_by_lightning: true,
        };
        let drawn = symbols(&terrain(), None, &[], &[fire((5, 7)), fire((90, 90))]);
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].kind, Kind::Fire);
        assert_eq!(drawn[0].base, regional_of(&terrain(), 750.0, 550.0, 10.0));
    }
}
